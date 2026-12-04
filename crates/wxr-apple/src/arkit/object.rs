//! Objects: the scanned things ARKit recognises, where they are, and which reference they match.
//!
//! The image tracker finds a picture it was shown; this finds a *thing* it was shown a scan of. The two are
//! the same shape of provider - references loaded before the session runs, anchors pulled once a frame - but
//! an object is three-dimensional, so there is no estimated scale the way an image has one: the scanner
//! baked the object's size into the reference, and ARKit answers with the anchor's place, identity, and the
//! size of the box it was scanned in. The box is axis-aligned in the anchor's own frame, which is why it is
//! reported as a centre and an extent rather than eight corners: a caller that draws a model composes the
//! anchor's pose with the centre, and one that sizes it uses the extent.
//!
//! **Reference objects load asynchronously, so the provider is made on the frame that can name them.** A
//! bundle load answers on ARKit's queue, and an object tracking configuration names its references at
//! creation - so a provider built before the loads finished would track nothing. The callbacks collect what
//! arrived in a leaked mailbox, the first query after the last load builds the configuration and the
//! provider, adds it to the collection the session holds, and runs the session again with it. That is the
//! same ordering accessory tracking uses, and for the same reason.
//!
//! **The reference names are the app's.** There is no default object to look for, so the names are given to
//! the backend before the session is made ([`AppleBackend::with_reference_objects`](crate::AppleBackend::with_reference_objects))
//! and a name that does not load is simply not tracked. The load callback reports which name failed, and
//! this module logs it rather than failing the session: one missing scan is not a reason to lose the room.
//!
//! **A pull, like images.** `ar_object_tracking_provider_copy_all_object_anchors` answers with every object
//! ARKit is tracking, so there is no update handler and no mailbox for anchors - only the mailbox the loads
//! need, which is finished before the provider exists.

use std::ffi::{CStr, CString, c_void};
use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::Duration;

use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_data_providers_t, ar_error_t, ar_object_anchor_t, ar_object_anchors_t,
    ar_object_tracking_configuration_t, ar_object_tracking_provider_t,
    ar_reference_object_configuration_t, ar_reference_object_t, ar_reference_objects_t,
    ar_session_t,
};
use objc2_core_foundation::CFBundle;
use wxr::glam::{Mat4, Vec3};

use super::as_data_provider;
use crate::sys;

/// One reference object ARKit has recognised.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackedObject {
    /// ARKit's identifier for the anchor, the same sixteen bytes for as long as the object is tracked.
    pub identifier: [u8; 16],
    /// The name the reference object was loaded under, or `None` when ARKit has no name for it.
    pub name: Option<String>,
    /// Where the object is in ARKit's world, which is the core's [`wxr::SpaceKind::Local`].
    pub pose: wxr::Pose,
    /// The centre of the object's bounding box, in the anchor's own frame and in metres.
    ///
    /// The anchor's origin is the reference's centre, so this is usually near zero - but not always, because
    /// what was scanned is the object and not necessarily the box around it.
    pub center: Vec3,
    /// How far the bounding box reaches along each of the anchor's axes, in metres.
    pub extent: Vec3,
    /// Whether ARKit is tracking it this frame, as opposed to remembering where it last saw it.
    pub tracked: bool,
    /// When ARKit last changed the anchor, on the session's clock.
    pub last_changed: Duration,
}

/// Object tracking: the references that loaded, and the provider made once they have.
pub(super) struct Objects {
    /// `None` until the loads have finished: a configuration names its references at creation.
    provider: Option<Retained<ar_object_tracking_provider_t>>,
    /// The references that did load, collected for the configuration above.
    references: Retained<ar_reference_objects_t>,
    /// The names as C strings, kept because ARKit is given their addresses and does not promise to copy a
    /// name before the asynchronous load has read it.
    _names: Vec<CString>,
    /// Whether ARKit accepted the display-rate request for these references - its answer, read back from the
    /// configuration, and false on a system that has no such option.
    high_frame_rate: bool,
    /// What the load callbacks have said, leaked because a callback may outlive the session that started it.
    loaded: &'static Mutex<Loaded>,
}

/// What the load callbacks have collected: the references that succeeded, and how many answers are still
/// outstanding.
#[derive(Default)]
struct Loaded {
    /// Each a `+1` reference object, waiting for the provider to own it.
    references: Vec<usize>,
    /// Loads that have not answered yet. A provider is only made when this reaches zero, because the
    /// configuration cannot be given more references afterwards.
    pending: usize,
}

impl Objects {
    /// Ask ARKit to load the named reference objects, or `None` on a device without object tracking.
    ///
    /// Each name is a file the app ships, looked up in the main bundle the way images are looked up in a
    /// resource group. A name that does not load is left out of the set; the provider is still made from the
    /// rest, and an empty set is no provider at all.
    ///
    /// # Safety
    ///
    /// The generated load call must be given a valid name pointer and a context that outlives every
    /// completion, which is what the leaked mailbox is for.
    pub(super) unsafe fn start(names: &[String], high_frame_rate: bool) -> Option<Self> {
        if names.is_empty() {
            return None;
        }
        let names = c_names(names)?;
        // The per-reference configuration is visionOS 27, and asking a 26 system for it is asking for a symbol
        // that is not there. `applied` is what ARKit says after it was asked, rather than what was requested.
        let configure = high_frame_rate && objc2::available!(visionos = 27.0);
        // SAFETY: the load calls are given live strings and a leaked context, and support is asked first so
        // that a device without the provider never starts a load it cannot answer.
        unsafe {
            if !ar_object_tracking_provider_t::is_supported() {
                return None;
            }
            let references = ar_reference_objects_t::new();
            let loaded = Box::leak(Box::new(Mutex::new(Loaded {
                pending: names.len(),
                ..Loaded::default()
            })));
            let mut applied = false;
            // One configuration for every reference: the choice is the app's per session, and ARKit's
            // configuration is per reference, so the same answer is given to each load.
            let configuration = configure.then(|| {
                let configuration = ar_reference_object_configuration_t::new();
                ar_reference_object_configuration_t::enable_high_frame_rate_tracking(
                    &configuration,
                    true,
                );
                applied = ar_reference_object_configuration_t::is_high_frame_rate_tracking_enabled(
                    &configuration,
                );
                configuration
            });
            for name in &names {
                let name = NonNull::new(name.as_ptr().cast_mut())?;
                // SAFETY: `name` is a live NUL-terminated string, the context is the leaked mailbox, and
                // the callback matches the function pointer type the header declares. A configuration is
                // only given to a system that has the visionOS 27 load as well as the configuration.
                match &configuration {
                    Some(configuration) => {
                        ar_reference_object_t::load_with_name_and_configuration_f(
                            name,
                            None,
                            configuration,
                            loaded as *const Mutex<Loaded> as *mut c_void,
                            on_loaded,
                        );
                    }
                    None => {
                        ar_reference_object_t::load_with_name_f(
                            name,
                            None,
                            loaded as *const Mutex<Loaded> as *mut c_void,
                            on_loaded,
                        );
                    }
                }
            }
            Some(Self {
                provider: None,
                references,
                _names: names,
                high_frame_rate: applied,
                loaded,
            })
        }
    }

    /// Whether the provider has been made, which is what `features` asks.
    pub(super) fn is_running(&self) -> bool {
        self.provider.is_some()
    }

    /// Whether ARKit accepted the display-rate request for these references.
    pub(super) fn high_frame_rate(&self) -> bool {
        self.high_frame_rate
    }

    /// The provider, made from everything that has loaded once every load has answered.
    ///
    /// `session` and `providers` are the live pair the rest of the session runs with: ARKit takes a new
    /// provider into a running session by being run again with the collection that now names it.
    pub(super) fn provider(
        &mut self,
        session: &ar_session_t,
        providers: &ar_data_providers_t,
    ) -> Option<&ar_object_tracking_provider_t> {
        self.take_loaded();
        if self.provider.is_none() {
            // Nothing is made while a load is outstanding: the configuration cannot name a reference that
            // arrives after it was created.
            if self.loaded.lock().map_or(0, |slot| slot.pending) > 0 {
                return None;
            }
            // A set with nothing in it is a provider that tracks nothing, which is not a capability: leave
            // it un-made so that `features` does not claim an object tracker with no references.
            // SAFETY: the collection is live for the whole session.
            if unsafe { ar_reference_objects_t::count(&self.references) } == 0 {
                return None;
            }
            // SAFETY: the calls build ARKit objects and hand the provider to the collection the session
            // retains, then run the session with that collection.
            let provider = unsafe {
                let configuration = ar_object_tracking_configuration_t::new();
                ar_object_tracking_configuration_t::add_reference_objects(
                    &configuration,
                    &self.references,
                );
                let provider = ar_object_tracking_provider_t::new(&configuration);
                ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
                ar_session_t::run(session, providers);
                provider
            };
            self.provider = Some(provider);
        }
        self.provider.as_deref()
    }

    /// Move the references whose loads answered into the collection the configuration will name.
    ///
    /// A failed load has already decremented `pending`; it contributes no object and no error beyond the log
    /// in the callback, because one missing scan is not a session-level failure.
    fn take_loaded(&mut self) {
        let Ok(mut slot) = self.loaded.lock() else {
            return;
        };
        for address in slot.references.drain(..) {
            // SAFETY: each address is a `+1` the callback retained and stored, and this takes ownership of
            // it; the collection retains it in turn, so dropping the local value at the end of the loop is
            // the release this session owed.
            let Some(object) =
                (unsafe { Retained::from_raw(address as *mut ar_reference_object_t) })
            else {
                continue;
            };
            // SAFETY: both objects are live for the call.
            unsafe { ar_reference_objects_t::add_object(&self.references, &object) };
        }
    }

    /// Every object anchor the provider is tracking, copied out for a frame.
    pub(super) fn all(provider: &ar_object_tracking_provider_t) -> Vec<TrackedObject> {
        // SAFETY: the provider is live for as long as this session holds it, and the collection it answers
        // with is `+1` and owned by `anchors` until this function returns.
        unsafe {
            let anchors = ar_object_tracking_provider_t::all_object_anchors(provider);
            let mut out = Vec::with_capacity(ar_object_anchors_t::count(&anchors));
            ar_object_anchors_t::enumerate_anchors_f(
                &anchors,
                std::ptr::from_mut(&mut out).cast::<c_void>(),
                collect,
            );
            out
        }
    }
}

/// ARKit's enumerator: copy one anchor's answer into the vector the call made.
///
/// # Safety
///
/// Called by ARKit with the context of the `Vec` the enumeration is filling, and a live anchor.
unsafe extern "C-unwind" fn collect(context: *mut c_void, anchor: &ar_object_anchor_t) -> bool {
    // SAFETY: the context is the vector the enumeration was given for this call.
    let out = unsafe { &mut *context.cast::<Vec<TrackedObject>>() };
    // SAFETY: the anchor is live for the call, and `read` copies everything out of it.
    out.push(unsafe { read(anchor) });
    true
}

/// Everything one anchor says, copied out of it.
///
/// # Safety
///
/// `anchor` must be live.
unsafe fn read(anchor: &ar_object_anchor_t) -> TrackedObject {
    // SAFETY: the anchor is live, and every getter below reads only it or the reference object it owns.
    unsafe {
        let transform = sys::ar_anchor_get_origin_from_anchor_transform(
            std::ptr::from_ref(anchor).cast::<c_void>(),
        );
        let (_, orientation, position) =
            Mat4::from_cols_array(&transform.0).to_scale_rotation_translation();
        let reference = ar_object_anchor_t::reference_object(anchor);
        let bounds = ar_object_anchor_t::bounding_box(anchor);
        let bounds_ptr = Retained::as_ptr(&bounds).cast::<c_void>();
        let center = sys::ar_object_axis_aligned_bounding_box_get_center(bounds_ptr);
        let extent = sys::ar_object_axis_aligned_bounding_box_get_extent(bounds_ptr);
        TrackedObject {
            identifier: identifier(anchor),
            name: reference_name(&reference),
            pose: wxr::Pose {
                position,
                orientation,
            },
            center: Vec3::from_array(center),
            extent: Vec3::from_array(extent),
            tracked: ar_object_anchor_t::is_tracked(anchor),
            // The runtime's clock, in seconds - the same number and the same meaning as a plane's, because
            // ARKit timestamps the anchor and not what it says.
            last_changed: Duration::from_secs_f64(ar_object_anchor_t::timestamp(anchor).max(0.0)),
        }
    }
}

/// An anchor's identifier, which is the UUID the header writes into sixteen bytes.
fn identifier(anchor: &ar_object_anchor_t) -> [u8; 16] {
    let mut out = [0u8; 16];
    // SAFETY: the anchor is live and `out` is the sixteen bytes the call writes.
    unsafe { ar_object_anchor_t::identifier(anchor, &mut out) };
    out
}

/// The reference object's name, copied out while the reference is alive.
///
/// `None` when ARKit has no name for it, which its header allows: the generated getter was taught the
/// pointer is never null and would panic on a nameless reference, so the call goes through the shim - see
/// [`sys::ar_reference_object_get_name`].
fn reference_name(image: &ar_reference_object_t) -> Option<String> {
    // SAFETY: the reference is live for the call - it is borrowed from the anchor - and the wrapper copies
    // the string out before anything can drop it.
    unsafe { sys::ar_reference_object_get_name(std::ptr::from_ref(image).cast()) }
}

/// The reference names as C strings, or `None` for one with a NUL inside - which is not a name ARKit could
/// ever see, and would be a pointer into the middle of a Rust string rather than the name the app meant.
fn c_names(names: &[String]) -> Option<Vec<CString>> {
    names
        .iter()
        .map(|name| CString::new(name.as_str()).ok())
        .collect()
}

/// One load completed: keep the reference if it loaded, and count the answer either way.
///
/// # Safety
///
/// Called by ARKit with the context the load was started with, and a live reference when `successful` is
/// true.
unsafe extern "C-unwind" fn on_loaded(
    context: *mut c_void,
    name: NonNull<std::ffi::c_char>,
    _bundle: Option<&CFBundle>,
    successful: bool,
    _error: Option<&ar_error_t>,
    object: Option<&ar_reference_object_t>,
) {
    // SAFETY: the context is the address `start` leaked, which lives as long as the process does.
    let slot = unsafe { &*context.cast::<Mutex<Loaded>>() };
    let Ok(mut slot) = slot.lock() else {
        return;
    };
    slot.pending = slot.pending.saturating_sub(1);
    if !successful {
        // SAFETY: the name is the pointer the load was given, which ARKit keeps live for this call.
        let name = unsafe { CStr::from_ptr(name.as_ptr()) }.to_string_lossy();
        log::warn!("wxr-apple: the reference object {name:?} did not load");
        return;
    }
    let Some(object) = object else {
        return;
    };
    // SAFETY: the reference is live for the call, and this takes the `+1` that crosses to the session's
    // thread.
    let Some(object) = (unsafe {
        Retained::retain(object as *const ar_reference_object_t as *mut ar_reference_object_t)
    }) else {
        return;
    };
    slot.references.push(Retained::into_raw(object) as usize);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name is a C string, so a NUL in the middle is not one ARKit could load - and asking it to would
    /// hand ARKit a pointer into the middle of a Rust string rather than the name the app meant.
    #[test]
    fn a_name_with_a_nul_is_not_a_name() {
        assert!(c_names(&["drill".to_string()]).is_some());
        assert!(c_names(&["drill\0".to_string()]).is_none());
    }
}
