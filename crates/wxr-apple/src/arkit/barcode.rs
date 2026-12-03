//! Barcodes: what a label says, where it is, and how big it is.
//!
//! ARKit's fourth tracker of the room, and the one that reads something a person printed rather than a
//! surface: the plane and scene-reconstruction providers describe the shape of the room, and this one
//! answers with the barcodes in it - a symbology, the payload, and the anchor a renderer draws over.
//! Image tracking is the other half of the same idea, and it is in `image`: a reference image can be made
//! from a pixel buffer or a `CGImage`, but it does not have to be - a resource group of images the app already
//! ships is loaded by name, which is the path that module takes - while a barcode configuration is a bitmask
//! and nothing else.
//!
//! **The set of symbologies is every one the binding knows.** A configuration is read when the provider is
//! made, before the session runs, and the core has no word for asking an app which symbologies it wants - so
//! the honest default is all of them. It is `Symbologies::all()`, the union of the bits the generated crate
//! declares, rather than a list written out here: a symbology Apple adds is picked up by regenerating the
//! binding and not by editing this file.
//!
//! **The anchors arrive on a queue of this backend's own**, for the reason the light provider gives: `NULL`
//! means the main queue, which is where an app waits for the compositor, and a barcode read behind a frame
//! is one that arrives after it was drawn. The queue is serial so two updates of one barcode are applied in
//! the order ARKit sent them.
//!
//! Unlike planes and meshes there is no "all anchors" call to read on demand - barcode detection is push
//! only - so the update handler is the whole of the state: it keeps what was added and updated and drops
//! what was removed, and [`Barcodes::all`] copies that set out for a frame.

use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::sync::Mutex;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_barcode_anchor_t, ar_barcode_anchors_t, ar_barcode_detection_configuration_t,
    ar_barcode_detection_provider_t, ar_data_providers_t, ar_data_t,
};
use wxr::glam::{Mat4, Vec3};

use super::{as_data_provider, is_tracked};
use crate::sys;

/// The symbologies a barcode can be, as ARKit's own bitflags.
///
/// Re-exported rather than re-spelled: the constants are named
/// `ar_barcode_detection_symbology_qr`, `..._ean_13` and so on, and a second enum here would be a table to
/// keep in step with Apple's for no gain. A configuration asks for several by or-ing them; a [`Barcode`]
/// reports exactly one, because one label is one symbology.
pub use objc2_ar_kit::ar_barcode_detection_symbology_t as Symbologies;

/// One barcode ARKit can see.
#[derive(Clone, Debug, PartialEq)]
pub struct Barcode {
    /// Which symbology it is, with exactly one bit set.
    pub symbology: Symbologies,
    /// The payload as text, or `None` for a barcode whose payload is not a string.
    ///
    /// The header allows the answer to be null and says a binary payload is the reason, so this and
    /// [`payload_data`](Barcode::payload_data) are the two ways the same bytes can be read.
    pub payload: Option<String>,
    /// The payload as bytes, or `None` when ARKit has none for it.
    pub payload_data: Option<Vec<u8>>,
    /// ARKit's identifier for the anchor, the same sixteen bytes as long as the barcode is tracked.
    ///
    /// The UUID rather than the anchor's address: ARKit may hand the same barcode back as a new object
    /// after it loses and reacquires it, and an id a caller keys a model by has to survive that.
    pub identifier: [u8; 16],
    /// Where the barcode is in ARKit's world, which is the core's [`wxr::SpaceKind::Local`].
    pub pose: wxr::Pose,
    /// Its physical size in metres: width, height, and the depth of the surface it is printed on.
    pub extent: Vec3,
    /// Whether ARKit is tracking it this frame, as opposed to remembering where it last saw it.
    pub tracked: bool,
    /// When ARKit last changed the anchor, on the session's clock.
    pub last_changed: Duration,
}

/// The anchors the update handler has been told about, by identifier.
type Tracked = HashMap<[u8; 16], Retained<ar_barcode_anchor_t>>;

/// Barcode detection: the provider, the queue it answers on, and the set it has reported.
pub(super) struct Barcodes {
    /// Held for the lifetime of the session: dropping it is not how a provider is removed from a running
    /// session, and there is nothing here that would want to.
    _provider: Retained<ar_barcode_detection_provider_t>,
    /// Held for the same reason, and because the handler's queue must outlive the handler.
    _queue: DispatchRetained<DispatchQueue>,
    /// Leaked, like every handler context here: ARKit may call the handler after this session is dropped,
    /// and there is no point at which it says it is finished with one.
    anchors: &'static Mutex<Tracked>,
}

impl Barcodes {
    /// Start barcode detection, or `None` on a device that does not support it.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(providers: &ar_data_providers_t) -> Option<Self> {
        // SAFETY: the calls build ARKit objects and hand the provider to the collection the session
        // retains; support is asked first, because a provider on a device that has none answers nothing.
        unsafe {
            if !ar_barcode_detection_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_barcode_detection_configuration_t::new();
            ar_barcode_detection_configuration_t::set_detection_symbology(
                &configuration,
                Symbologies::all(),
            );
            let provider = ar_barcode_detection_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            // A queue of this backend's own, and not `NULL`, for the reason the module comment gives.
            let queue = DispatchQueue::new(Some(c"wxr.barcode"), None);
            let anchors: &'static Mutex<Tracked> = Box::leak(Box::new(Mutex::new(Tracked::new())));
            ar_barcode_detection_provider_t::set_update_handler_f(
                &provider,
                Some(&queue),
                anchors as *const _ as *mut c_void,
                Some(updated),
            );
            Some(Self {
                _provider: provider,
                _queue: queue,
                anchors,
            })
        }
    }

    /// The barcodes ARKit reported and has not withdrawn, copied out for a frame.
    pub(super) fn all(&self) -> Vec<Barcode> {
        let anchors = self
            .anchors
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        anchors.values().map(|anchor| read(anchor)).collect()
    }
}

/// ARKit's handler: which barcodes appeared, moved, and went away.
///
/// # Safety
///
/// Called by ARKit with the context [`Barcodes::start`] passed, which is the address of a slot that is never
/// freed, and with three live collections of anchors.
unsafe extern "C-unwind" fn updated(
    context: *mut c_void,
    added: &ar_barcode_anchors_t,
    updated: &ar_barcode_anchors_t,
    removed: &ar_barcode_anchors_t,
) {
    // SAFETY: the context is the leaked map the caller passed, which outlives every callback.
    let anchors = unsafe { &*context.cast::<Mutex<Tracked>>() };
    let mut anchors = anchors
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for collection in [added, updated] {
        let mut fresh: Vec<Retained<ar_barcode_anchor_t>> = Vec::new();
        // SAFETY: the collection is live for the call, and the enumerator only reads its anchors.
        unsafe {
            ar_barcode_anchors_t::enumerate_anchors_f(
                collection,
                std::ptr::from_mut(&mut fresh).cast::<c_void>(),
                keep,
            );
        }
        for anchor in fresh {
            anchors.insert(identifier(&anchor), anchor);
        }
    }
    let mut gone: Vec<[u8; 16]> = Vec::new();
    // SAFETY: as above, and the enumerator reads the identifier before anything is removed.
    unsafe {
        ar_barcode_anchors_t::enumerate_anchors_f(
            removed,
            std::ptr::from_mut(&mut gone).cast::<c_void>(),
            forget,
        );
    }
    for id in gone {
        anchors.remove(&id);
    }
}

/// ARKit's enumerator: take a `+1` on the anchor and give it to the vector the handler made.
///
/// # Safety
///
/// Called by ARKit with the context of the `Vec` the handler is filling, and a live anchor.
unsafe extern "C-unwind" fn keep(context: *mut c_void, anchor: &ar_barcode_anchor_t) -> bool {
    // SAFETY: the context is the vector the handler made for this enumeration.
    let out = unsafe { &mut *context.cast::<Vec<Retained<ar_barcode_anchor_t>>>() };
    // SAFETY: the anchor is live for the call, and the `+1` this takes is owned by the vector.
    if let Some(held) = unsafe { Retained::retain(std::ptr::from_ref(anchor).cast_mut()) } {
        out.push(held);
    }
    true
}

/// ARKit's enumerator for the withdrawn anchors: keep the identifier, because the anchor is going away.
///
/// # Safety
///
/// Called by ARKit with the context of the `Vec` the handler is filling, and a live anchor.
unsafe extern "C-unwind" fn forget(context: *mut c_void, anchor: &ar_barcode_anchor_t) -> bool {
    // SAFETY: the context is the vector the handler made for this enumeration.
    let out = unsafe { &mut *context.cast::<Vec<[u8; 16]>>() };
    out.push(identifier(anchor));
    true
}

/// An anchor's identifier, which is the UUID the header writes into sixteen bytes.
fn identifier(anchor: &ar_barcode_anchor_t) -> [u8; 16] {
    let mut out = [0u8; 16];
    // SAFETY: the anchor is live and `out` is the sixteen bytes the call writes.
    unsafe { ar_barcode_anchor_t::identifier(anchor, &mut out) };
    out
}

/// Everything one anchor says, copied out of it.
fn read(anchor: &ar_barcode_anchor_t) -> Barcode {
    // SAFETY: the anchor is live - the map retains it - and every getter below reads only it.
    unsafe {
        let transform = sys::ar_anchor_get_origin_from_anchor_transform(
            std::ptr::from_ref(anchor).cast::<c_void>(),
        );
        let (_, orientation, position) =
            Mat4::from_cols_array(&transform.0).to_scale_rotation_translation();
        Barcode {
            symbology: ar_barcode_anchor_t::symbology(anchor),
            payload: payload_string(anchor),
            payload_data: payload_bytes(anchor),
            identifier: identifier(anchor),
            pose: wxr::Pose {
                position,
                orientation,
            },
            extent: Vec3::from_array(sys::ar_barcode_anchor_get_extent(
                std::ptr::from_ref(anchor).cast::<c_void>(),
            )),
            tracked: is_tracked(anchor),
            // The runtime's clock, in seconds - the same number and the same meaning as a plane's, because
            // ARKit timestamps the anchor and not what it says.
            last_changed: Duration::from_secs_f64(ar_barcode_anchor_t::timestamp(anchor).max(0.0)),
        }
    }
}

/// The payload as text, or `None` for the binary payload the header says answers with null.
///
/// # Safety
///
/// `anchor` must be live.
unsafe fn payload_string(anchor: &ar_barcode_anchor_t) -> Option<String> {
    // SAFETY: the anchor is live, and a non-null answer is a NUL-terminated string that lives as long as it.
    let text = unsafe { ar_barcode_anchor_t::payload_string_value(anchor) };
    if text.is_null() {
        return None;
    }
    // SAFETY: as above, and the string is copied before the anchor can go away.
    Some(
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// The payload as bytes, which is the copy ARKit makes of what the label encodes.
///
/// # Safety
///
/// `anchor` must be live.
unsafe fn payload_bytes(anchor: &ar_barcode_anchor_t) -> Option<Vec<u8>> {
    // SAFETY: the anchor is live, and the copy is `+1` owned by `data` until this function returns.
    let data = unsafe { ar_barcode_anchor_t::payload_data(anchor) };
    // SAFETY: the data is live and `length` is how many bytes it holds.
    let length = unsafe { ar_data_t::length(&data) };
    let bytes = unsafe { ar_data_t::bytes(&data) };
    // SAFETY: `bytes` points at `length` readable bytes for as long as `data` lives, which is this scope.
    Some(unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast::<u8>(), length) }.to_vec())
}
