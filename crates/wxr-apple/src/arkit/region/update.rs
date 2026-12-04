//! What one region is inside this backend, and the handlers ARKit fills it from.
//!
//! The provider and the app's side are [`super`]'s; this is the other side of the boundary: the slot the
//! update handler writes, the `+1` picture it holds as an address until a read takes it, and the two
//! completions that say whether the add and the removal were accepted. It is a file of its own because the
//! provider's documentation is long enough without this - not because it is a layer.

use std::ffi::c_void;
use std::sync::Mutex;

use objc2_ar_kit::{ar_camera_region_anchor_t, ar_error_t};
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use wxr::glam::{Mat4, Vec2};

use super::{CameraEnhancement, CameraRegionError, CameraRegionImage, Slot};
use crate::sys;

/// One picture with its `+1` pixel buffer as an address rather than a pointer that claims `Send`.
pub(super) struct RawImage {
    /// The address of a `+1` `CVPixelBuffer`, released by `Drop` unless it is taken out by a read.
    buffer: usize,
    width: usize,
    height: usize,
    pixel_format: u32,
}

impl RawImage {
    /// Read the anchor's picture, or `None` when it has none yet.
    ///
    /// # Safety
    ///
    /// `anchor` must be live.
    pub(super) unsafe fn of(anchor: &ar_camera_region_anchor_t) -> Option<Self> {
        // SAFETY: the anchor is live, and the binding retains the buffer it answers with.
        let buffer = unsafe { ar_camera_region_anchor_t::pixel_buffer(anchor) }?;
        let width = buffer.width();
        let height = buffer.height();
        let pixel_format = buffer.pixel_format_type();
        Some(Self {
            buffer: CFRetained::into_raw(buffer).as_ptr() as usize,
            width,
            height,
            pixel_format,
        })
    }

    /// Turn the stored address back into an owned picture.
    ///
    /// The `ManuallyDrop` is what stops `Drop` from releasing a buffer this function is taking ownership
    /// of.
    pub(super) fn into_owned(self) -> CameraRegionImage {
        let this = std::mem::ManuallyDrop::new(self);
        // SAFETY: the address is a `+1` buffer this value owns, and the `ManuallyDrop` gives that
        // ownership to the returned `CFRetained` instead of releasing it.
        let buffer = unsafe {
            CFRetained::from_raw(
                std::ptr::NonNull::new(this.buffer as *mut CVPixelBuffer)
                    .expect("a region picture always carries a pixel buffer"),
            )
        };
        CameraRegionImage {
            buffer,
            width: this.width,
            height: this.height,
            pixel_format: this.pixel_format,
        }
    }
}

impl Drop for RawImage {
    /// Release a picture that was replaced before the app read it.
    fn drop(&mut self) {
        let Some(pointer) = std::ptr::NonNull::new(self.buffer as *mut CVPixelBuffer) else {
            return;
        };
        // SAFETY: the address is a `+1` buffer this value owns, and this is the one release it owes.
        drop(unsafe { CFRetained::from_raw(pointer) });
    }
}

/// ARKit's update handler: one region appeared, moved, or went away.
///
/// The block is handed one of the three anchors and null for the other two.
pub(super) fn anchor_changed(
    context: usize,
    added: *mut ar_camera_region_anchor_t,
    updated: *mut ar_camera_region_anchor_t,
    removed: *mut ar_camera_region_anchor_t,
) {
    // SAFETY: the context is the address `add` leaked, which lives as long as the process does.
    let slot = unsafe { &*(context as *const Mutex<Slot>) };
    if !removed.is_null() {
        if let Ok(mut state) = slot.lock() {
            state.gone = true;
            state.image = None;
        }
        return;
    }
    // An update is the newest picture, so it wins over the add that may come with the same callback.
    let anchor = if !updated.is_null() {
        updated
    } else if !added.is_null() {
        added
    } else {
        return;
    };
    // SAFETY: ARKit handed over a live anchor.
    unsafe { read(slot, &*anchor) };
}

/// Copy one anchor's answer into its slot.
///
/// # Safety
///
/// `anchor` must be live.
unsafe fn read(slot: &Mutex<Slot>, anchor: &ar_camera_region_anchor_t) {
    // SAFETY: the anchor is live, and every getter below reads only it. The generic anchor call is the
    // transform a camera region anchor answers with, because a region anchor is an anchor.
    unsafe {
        let transform = sys::ar_anchor_get_origin_from_anchor_transform(
            std::ptr::from_ref(anchor).cast::<c_void>(),
        );
        let (_, orientation, position) =
            Mat4::from_cols_array(&transform.0).to_scale_rotation_translation();
        let extent = Vec2::new(
            ar_camera_region_anchor_t::width(anchor),
            ar_camera_region_anchor_t::height(anchor),
        );
        let enhancement =
            CameraEnhancement::of(ar_camera_region_anchor_t::camera_enhancement(anchor));
        let timestamp = ar_camera_region_anchor_t::timestamp(anchor);
        let image = RawImage::of(anchor);
        let Ok(mut state) = slot.lock() else {
            return;
        };
        if state.gone {
            return;
        }
        state.pose = wxr::Pose {
            position,
            orientation,
        };
        state.extent = extent;
        state.enhancement = enhancement;
        state.timestamp = timestamp;
        if let Some(image) = image {
            // The assignment drops the picture that was here, releasing a buffer no one read.
            state.image = Some(image);
        }
    }
}

/// The add's completion: ARKit either accepted the region or said why not.
///
/// # Safety
///
/// Called by ARKit with the context `add` passed, which is the address of a slot that is never freed.
pub(super) unsafe extern "C-unwind" fn add_finished(
    context: *mut c_void,
    _anchor: &ar_camera_region_anchor_t,
    successful: bool,
    error: Option<&ar_error_t>,
) {
    if successful {
        return;
    }
    // SAFETY: the context is the slot `add` leaked, and the error is live for the call.
    let slot = unsafe { &*context.cast::<Mutex<Slot>>() };
    let code = error.map_or(-1, |error| unsafe { ar_error_t::error_code(error) });
    if let Ok(mut state) = slot.lock() {
        state.failure = Some(CameraRegionError::of(code));
    }
}

/// The removal's completion: a refusal is logged, because the app has already stopped reading the region.
///
/// # Safety
///
/// Called by ARKit with the context `remove` passed, which is the address of a slot that is never freed.
pub(super) unsafe extern "C-unwind" fn remove_finished(
    _context: *mut c_void,
    _identifier: &mut [u8; 16],
    successful: bool,
    error: Option<&ar_error_t>,
) {
    if successful {
        return;
    }
    // SAFETY: the error is live for the call.
    let code = error.map_or(-1, |error| unsafe { ar_error_t::error_code(error) });
    log::warn!(
        "wxr-apple: ARKit refused to remove a camera region: {:?}",
        CameraRegionError::of(code)
    );
}
