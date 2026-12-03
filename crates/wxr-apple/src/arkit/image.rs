//! Images: the printed pictures ARKit recognises, where they are, and how big they really are.
//!
//! Barcode detection reads what a label says; this reads *which* picture it is. The two are the same shape of
//! provider - a configuration made before the session runs, anchors pushed or pulled afterwards - but an image
//! is identified by a name the app chose and carries the physical size it was authored at, which is what lets
//! a renderer put a model on the poster rather than beside it.
//!
//! **The reference images are a resource group, not a pixel buffer.** The barcode module used to say image
//! tracking was absent because a reference image has to be made from a `CGImage` or a `CVPixelBuffer` first.
//! That is one of the two ways to make one. `ar_reference_images_load_reference_images_in_group` loads the
//! images an app already ships in a Reality Composer Pro resource group, by the group's name, and needs
//! neither Core Graphics nor Image I/O - so the dependency the old comment named is not the price of this
//! capability, it is the price of building an image at runtime instead of shipping one.
//!
//! **The group is the app's, so the provider is the app's choice.** There is no sensible default group name,
//! and a provider made with none tracks nothing. The app names the group on the backend
//! ([`AppleBackend::with_reference_images`](crate::AppleBackend::with_reference_images)), the session passes
//! it to ARKit before the session runs, and a session that was not given one has no image provider at all.
//!
//! **A pull, like planes and rooms.** `ar_image_tracking_provider_copy_all_image_anchors` answers with every
//! image ARKit is tracking, so there is no update handler and no mailbox: a frame asks and gets this frame's
//! answer. That is the difference between this file and `barcode`, whose provider has no such call.

use std::ffi::{CStr, CString, c_void};
use std::ptr::NonNull;
use std::time::Duration;

use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_data_providers_t, ar_image_anchor_t, ar_image_anchors_t, ar_image_tracking_configuration_t,
    ar_image_tracking_provider_t, ar_reference_image_t, ar_reference_images_t,
};
use wxr::glam::{Mat4, Vec2};

use super::as_data_provider;
use crate::sys;

/// One image ARKit has recognised.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackedImage {
    /// ARKit's identifier for the anchor, the same sixteen bytes for as long as the image is tracked.
    ///
    /// The UUID rather than the anchor's address: ARKit may hand the same poster back as a new object after
    /// it loses and reacquires it, and an id a caller keys a model by has to survive that.
    pub identifier: [u8; 16],
    /// The reference image's name, as the resource group set it, or `None` for one that has no name.
    pub name: Option<String>,
    /// Where the image is in ARKit's world, which is the core's [`wxr::SpaceKind::Local`].
    pub pose: wxr::Pose,
    /// The reference image's authored size in metres: width and height.
    ///
    /// The size the app gave the image, not the size ARKit sees - [`estimated_scale`](Self::estimated_scale)
    /// is the ratio between the two, so a poster printed smaller than its asset is a scale below one.
    pub physical_size: Vec2,
    /// The factor between the image's estimated physical size and the size it was authored at.
    pub estimated_scale: f32,
    /// Whether ARKit is tracking it this frame, as opposed to remembering where it last saw it.
    pub tracked: bool,
    /// When ARKit last changed the anchor, on the session's clock.
    pub last_changed: Duration,
}

/// Image tracking: the provider the images come from.
pub(super) struct Images {
    /// Held for the lifetime of the session, like every other provider: dropping it is not how a provider is
    /// removed from a running session, and there is nothing here that would want to.
    _provider: Retained<ar_image_tracking_provider_t>,
}

impl Images {
    /// Start tracking the reference images in `group`, or `None` on a device that does not support it.
    ///
    /// A group that does not exist, or is empty, still makes a provider: it tracks nothing, which is the
    /// truth, and the alternative - refusing the whole provider - would make a typo in a group name look like
    /// a device without image tracking.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(providers: &ar_data_providers_t, group: &str) -> Option<Self> {
        let group = group_name(group)?;
        // SAFETY: the calls build ARKit objects and hand the provider to the collection the session retains;
        // support is asked first, because a provider on a device that has none answers nothing.
        unsafe {
            if !ar_image_tracking_provider_t::is_supported() {
                return None;
            }
            // `NULL` is the main bundle, which is where an app's resource group is unless it was built as a
            // framework of its own - a case this call has no way to name and does not guess at.
            let images = ar_reference_images_t::load_reference_images_in_group(
                NonNull::new(group.as_ptr().cast_mut())?,
                None,
            );
            let configuration = ar_image_tracking_configuration_t::new();
            ar_image_tracking_configuration_t::add_reference_images(&configuration, &images);
            let provider = ar_image_tracking_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            Some(Self {
                _provider: provider,
            })
        }
    }

    /// The images ARKit is tracking, copied out for a frame.
    pub(super) fn all(&self) -> Vec<TrackedImage> {
        // SAFETY: the provider is live for as long as this session holds it, and the collection it answers
        // with is `+1` and owned by `anchors` until this function returns.
        unsafe {
            let anchors = ar_image_tracking_provider_t::all_image_anchors(&self._provider);
            // The count is only a capacity; the enumeration is what says which anchors there are.
            let mut out = Vec::with_capacity(ar_image_anchors_t::count(&anchors));
            ar_image_anchors_t::enumerate_anchors_f(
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
unsafe extern "C-unwind" fn collect(context: *mut c_void, anchor: &ar_image_anchor_t) -> bool {
    // SAFETY: the context is the vector the enumeration was given for this call.
    let out = unsafe { &mut *context.cast::<Vec<TrackedImage>>() };
    // SAFETY: the anchor is live for the call, and `read` copies everything out of it.
    out.push(unsafe { read(anchor) });
    true
}

/// Everything one anchor says, copied out of it.
///
/// # Safety
///
/// `anchor` must be live.
unsafe fn read(anchor: &ar_image_anchor_t) -> TrackedImage {
    // SAFETY: the anchor is live, and every getter below reads only it or the reference image it owns.
    unsafe {
        let transform = sys::ar_anchor_get_origin_from_anchor_transform(
            std::ptr::from_ref(anchor).cast::<c_void>(),
        );
        let (_, orientation, position) =
            Mat4::from_cols_array(&transform.0).to_scale_rotation_translation();
        let reference = ar_image_anchor_t::reference_image(anchor);
        TrackedImage {
            identifier: identifier(anchor),
            name: reference_name(&reference),
            pose: wxr::Pose {
                position,
                orientation,
            },
            physical_size: Vec2::new(
                ar_reference_image_t::physical_width(&reference),
                ar_reference_image_t::physical_height(&reference),
            ),
            estimated_scale: ar_image_anchor_t::estimated_scale_factor(anchor),
            tracked: ar_image_anchor_t::is_tracked(anchor),
            // The runtime's clock, in seconds - the same number and the same meaning as a barcode's, because
            // ARKit timestamps the anchor and not what it says.
            last_changed: Duration::from_secs_f64(ar_image_anchor_t::timestamp(anchor).max(0.0)),
        }
    }
}

/// An anchor's identifier, which is the UUID the header writes into sixteen bytes.
fn identifier(anchor: &ar_image_anchor_t) -> [u8; 16] {
    let mut out = [0u8; 16];
    // SAFETY: the anchor is live and `out` is the sixteen bytes the call writes.
    unsafe { ar_image_anchor_t::identifier(anchor, &mut out) };
    out
}

/// The reference image's name, or `None` when the header's answer is null.
///
/// # Safety
///
/// `image` must be live.
unsafe fn reference_name(image: &ar_reference_image_t) -> Option<String> {
    // SAFETY: the image is live, and a non-null answer is a NUL-terminated string that lives as long as it.
    let text = unsafe { ar_reference_image_t::name(image) };
    if text.is_null() {
        return None;
    }
    // SAFETY: as above, and the string is copied before the image can go away.
    Some(
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// The resource group name as the C string ARKit takes, or `None` for one with a NUL inside.
fn group_name(group: &str) -> Option<CString> {
    CString::new(group).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group name is a C string, so a NUL in the middle is not a name ARKit could ever see - and asking it
    /// to load one would be a pointer into the middle of a Rust string rather than the name the app meant.
    #[test]
    fn a_group_name_with_a_nul_is_not_a_name() {
        assert!(group_name("wxr.images").is_some());
        assert!(group_name("wxr images").is_none());
    }
}
