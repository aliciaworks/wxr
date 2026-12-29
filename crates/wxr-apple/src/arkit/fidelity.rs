//! ARKit's visual fidelity provider: how the headset fits, and whether the promised field of view was seen.
//!
//! The provider monitors two things. One is device fit - where the wearer's eyes are relative to the range
//! the display is made for - which is a fact about the moment a session can use without having promised
//! anything. The other is a field of view the app configured before the provider was made, which is checked
//! against what the optics actually delivered and reported with a boundary polygon for each eye.
//! [`crate::arkit::fov`] is that half: the promise, and the anchor that says what was seen.
//!
//! **Coaching alerts stay off.** The configuration can ask the system to draw its own notifications when a
//! check fails, and that is the display drawing over a session that only wanted a measurement - not this
//! crate's decision to make. It is set explicitly rather than left to a default, so the choice is written
//! where a reader can see it.
//!
//! **The provider arrived in visionOS 27**, and ARKit's older systems have neither the symbol nor the
//! question. [`objc2::available!`] answers that before anything is called, so a session on a system without
//! it is a session whose [`wxr::Features::DEVICE_FIT`] is simply absent - the same shape as a provider this
//! device does not support.
//!
//! **Push becomes pull** the way it does for the room's light: ARKit calls the handlers on a queue of this
//! backend's own, the handlers keep the answers, and a frame reads them with a lock and a copy. The slots are
//! leaked for the reason every handler context here is - ARKit holds the pointers for as long as it likes,
//! and there is no point at which they can be shown to be finished with.

use std::ffi::c_void;
use std::sync::Mutex;

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_data_providers_t, ar_device_fit_status_t, ar_field_of_view_anchor_t,
    ar_visual_fidelity_configuration_t, ar_visual_fidelity_data_t, ar_visual_fidelity_provider_t,
};

use super::as_data_provider;
use super::fov::{FieldOfView, FieldOfViewAnchor};

/// What the last measurement said.
#[derive(Clone, Copy)]
struct Measurement {
    fit: wxr::DeviceFit,
    /// Whether the configured field of view was seen in full. `None` when no field of view was configured;
    /// ARKit's `false` for a promise that is partly outside the optics is kept as the answer it is.
    field_of_view: Option<bool>,
}

/// Device fit and field of view: the provider and the two answers it has.
pub(super) struct Fidelity {
    /// Kept for its lifetime: releasing the provider is how the session stops being told anything.
    _provider: Retained<ar_visual_fidelity_provider_t>,
    /// Kept because ARKit only holds a queue for as long as it is calling on it.
    _queue: DispatchRetained<DispatchQueue>,
    /// What the last measurement said, and `Unknown` until the first one arrives.
    measured: &'static Mutex<Measurement>,
    /// The last field-of-view anchor, as the address of a `+1`. It crosses threads as an address for the
    /// reason the world-anchor listing does - an ARKit object is not `Send`, and this queue is ARKit's.
    anchor: &'static Mutex<Option<usize>>,
}

impl Fidelity {
    /// Whether this system has the visual fidelity provider at all.
    ///
    /// The symbol is visionOS 27 and later, so the availability guard comes before the question: a system
    /// that predates the provider has neither the answer nor a function to call for one.
    pub(super) fn is_supported() -> bool {
        if !objc2::available!(visionos = 27.0) {
            return false;
        }
        // SAFETY: the question takes no arguments and has no preconditions.
        unsafe { ar_visual_fidelity_provider_t::is_supported() }
    }

    /// The fit ARKit measured most recently.
    ///
    /// A copy, like every other read here. A poisoned slot means a writer panicked, and the only writer is a
    /// handler that cannot - so this is unreachable, and a frame is the wrong place to find that out.
    pub(super) fn fit(&self) -> wxr::DeviceFit {
        self.measured
            .lock()
            .expect("the fit slot is only ever written by a handler that cannot panic")
            .fit
    }

    /// Whether the configured field of view was seen in full, or `None` when none was configured.
    pub(super) fn field_of_view_valid(&self) -> Option<bool> {
        self.measured
            .lock()
            .expect("the fit slot is only ever written by a handler that cannot panic")
            .field_of_view
    }

    /// The boundary ARKit last reported, or `None` before it has an answer.
    ///
    /// The anchor is borrowed from the slot rather than taken: it is the same boundary until ARKit updates
    /// it, and a frame that asked twice should not make the second ask empty.
    pub(super) fn field_of_view_anchor(&self) -> Option<FieldOfViewAnchor> {
        let address = *self
            .anchor
            .lock()
            .expect("the boundary slot is only ever written by a handler that cannot panic");
        // SAFETY: the address is a `+1` this slot owns and no one else releases; retaining it gives this
        // read its own reference, which is dropped when the copy is made.
        let anchor = unsafe { Retained::from_raw(address? as *mut ar_field_of_view_anchor_t) }?;
        // SAFETY: the retained anchor is live for this call.
        Some(unsafe { FieldOfViewAnchor::of(&anchor) })
    }

    /// Start the provider and the queue its handlers run on, or `None` on a system that has neither.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(
        providers: &ar_data_providers_t,
        field_of_view: Option<&FieldOfView>,
    ) -> Option<Self> {
        // The order matters: the calls below are visionOS 27 symbols, and asking the OS first means neither
        // is ever called on a system that does not have them.
        if !Self::is_supported() {
            return None;
        }
        // SAFETY: as the other providers - the calls build ARKit objects, and the provider is added to the
        // collection the session retains.
        unsafe {
            let configuration = ar_visual_fidelity_configuration_t::new();
            // The measurement this session has a question for, and the system's own alerts it does not.
            ar_visual_fidelity_configuration_t::set_request_device_fit_updates(
                &configuration,
                true,
            );
            ar_visual_fidelity_configuration_t::set_present_coaching_alerts(&configuration, false);
            // Kept alive until the configuration has taken it; ARKit copies what it needs when the provider
            // is made, and a field of view it rejects is not a promise worth configuring.
            let watching = field_of_view.and_then(|fov| fov.object());
            if let Some(fov) = &watching {
                ar_visual_fidelity_configuration_t::set_field_of_view(&configuration, fov);
            }
            let provider = ar_visual_fidelity_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            // Serial, and not the main queue: a measurement landing behind a frame's worth of work is a
            // measurement the frame that wanted it never sees.
            let queue = DispatchQueue::new(Some(c"wxr.fidelity"), None);
            let measured: &'static Mutex<Measurement> =
                Box::leak(Box::new(Mutex::new(Measurement {
                    fit: wxr::DeviceFit::Unknown,
                    // A configured field of view is `Some(false)` until the first measurement says otherwise, so
                    // an app can tell "not seen yet" from "not asked about".
                    field_of_view: watching.as_ref().map(|_| false),
                })));
            ar_visual_fidelity_provider_t::set_update_handler_f(
                &provider,
                Some(&queue),
                measured as *const _ as *mut c_void,
                Some(measured_updated),
            );
            let anchor: &'static Mutex<Option<usize>> = Box::leak(Box::new(Mutex::new(None)));
            if watching.is_some() {
                ar_visual_fidelity_provider_t::set_anchor_update_handler_f(
                    &provider,
                    Some(&queue),
                    anchor as *const _ as *mut c_void,
                    Some(anchor_updated),
                );
            }
            Some(Self {
                _provider: provider,
                _queue: queue,
                measured,
                anchor,
            })
        }
    }
}

/// The core's word for one of ARKit's statuses.
fn fit_of(status: ar_device_fit_status_t) -> wxr::DeviceFit {
    match status {
        ar_device_fit_status_t::valid => wxr::DeviceFit::Valid,
        ar_device_fit_status_t::eyes_above => wxr::DeviceFit::EyesAbove,
        ar_device_fit_status_t::eyes_below => wxr::DeviceFit::EyesBelow,
        ar_device_fit_status_t::eyes_left => wxr::DeviceFit::EyesLeft,
        ar_device_fit_status_t::eyes_right => wxr::DeviceFit::EyesRight,
        ar_device_fit_status_t::eyes_forward => wxr::DeviceFit::EyesForward,
        ar_device_fit_status_t::eyes_backward => wxr::DeviceFit::EyesBackward,
        // `unknown`, and anything ARKit adds later that this build has no word for. Both are "not a place
        // the app can act on", which is what the core's `Unknown` says.
        _ => wxr::DeviceFit::Unknown,
    }
}

/// ARKit's data handler: a new measurement, which is a status and a field-of-view answer in two slots.
///
/// # Safety
///
/// Called by ARKit with the context [`Fidelity::start`] passed, which is the address of a slot that is
/// never freed, and with a live data object.
unsafe extern "C-unwind" fn measured_updated(
    context: *mut c_void,
    data: &ar_visual_fidelity_data_t,
) {
    // SAFETY: the context is the address `start` leaked, which lives as long as the process does.
    let slot = unsafe { &*context.cast::<Mutex<Measurement>>() };
    // SAFETY: the caller guarantees the data object.
    let (fit, field_of_view) = unsafe {
        (
            fit_of(ar_visual_fidelity_data_t::device_fit_status(data)),
            ar_visual_fidelity_data_t::is_field_of_view_valid(data),
        )
    };
    let mut measured = slot
        .lock()
        .expect("the fit slot is only ever written by a handler that cannot panic");
    measured.fit = fit;
    if measured.field_of_view.is_some() {
        measured.field_of_view = Some(field_of_view);
    }
}

/// ARKit's field-of-view handler: keep the boundary, and give back the one it replaces.
///
/// # Safety
///
/// Called by ARKit with the context [`Fidelity::start`] passed, which is the address of a slot that is
/// never freed, and with a live anchor.
unsafe extern "C-unwind" fn anchor_updated(
    context: *mut c_void,
    anchor: &ar_field_of_view_anchor_t,
) {
    // SAFETY: the context is the address `start` leaked, which lives as long as the process does.
    let slot = unsafe { &*context.cast::<Mutex<Option<usize>>>() };
    // SAFETY: the anchor is live for the call, and this `+1` is what lets it outlive the callback.
    let Some(retained) = (unsafe { Retained::retain(std::ptr::from_ref(anchor).cast_mut()) })
    else {
        return;
    };
    let address = Retained::into_raw(retained) as usize;
    let mut held = slot
        .lock()
        .expect("the boundary slot is only ever written by a handler that cannot panic");
    if let Some(old) = held.replace(address) {
        // The previous boundary is this slot's `+1`, and the slot is the only owner left.
        // SAFETY: the address was a `+1` this slot owned, and it has just been replaced.
        drop(unsafe { Retained::from_raw(old as *mut ar_field_of_view_anchor_t) });
    }
}
