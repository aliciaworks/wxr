//! Camera regions: the camera's picture of one rectangle of the room, held still and watched.
//!
//! The camera frame provider answers with the whole picture, and an app that wants to read a label in it
//! has to find the label first. A camera region is the opposite question: the app names a rectangle - a
//! transform, a width and a height in metres - and ARKit keeps watching exactly that patch, handing back a
//! cropped and stabilised picture of it. The rectangle is fixed in the room rather than in the frame, so a
//! page on a table stays the same page while the head moves.
//!
//! **The region is an anchor, and the anchors are made here.** `ar_camera_region_anchor_create_with_parameters`
//! takes the transform, the size and the enhancement, and the provider watches as many of them as the
//! device allows for that enhancement. The add is asynchronous and can be refused - a device has a limit,
//! and `ar_camera_region_error_code_anchor_max_limit_reached` is how it says so - so the id comes back
//! before ARKit has answered, and the answer is a question the app asks later.
//!
//! **A picture is a take, like the camera frame's.** The per-anchor update handler runs on a queue of this
//! backend's own, and a `CFRetained<CVPixelBuffer>` is not something to claim is `Send`: the handler
//! stores the address of the `+1` buffer it was handed, and a frame's read turns it back into a
//! `CFRetained` on the caller's thread. A newer picture replaces an older one nobody read, and the
//! replacement releases the older buffer.
//!
//! **What ARKit refused is kept.** A failed add leaves the region in this backend's table with its error,
//! which `camera_region_error` answers and `camera_regions` leaves out. A caller that never asks still
//! sees the region as absent, and one that does ask gets the reason rather than a region that silently
//! never arrives.
//!
//! **The entitlement is the camera's.** ARKit requires the same enterprise camera authorization for a
//! region as for a frame, and a session without it is a session whose regions are created and never
//! answered. That is the `None` a caller already reads from a provider this device does not have, rather
//! than an error it cannot act on.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_camera_region_anchor_t, ar_camera_region_camera_enhancement_t,
    ar_camera_region_configuration_t, ar_camera_region_error_code_t, ar_camera_region_provider_t,
    ar_data_providers_t,
};
use objc2_core_foundation::CFRetained;
use objc2_core_video::CVPixelBuffer;
use wxr::glam::{Mat4, Vec2};

use super::{ArKit, as_data_provider};
use crate::sys;

mod update;

use update::{RawImage, add_finished, anchor_changed, remove_finished};

/// What ARKit does to a region's picture beyond cropping it.
///
/// The two are the whole of ARKit's list, and the first is implicitly part of the second: a region is
/// always stabilised, and `ContrastAndVibrancy` asks for the extra pass on top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraEnhancement {
    /// Stabilisation only.
    Stabilization,
    /// Stabilisation, plus contrast and vibrancy.
    ContrastAndVibrancy,
}

impl CameraEnhancement {
    /// ARKit's code for this enhancement.
    fn code(self) -> isize {
        match self {
            Self::Stabilization => ar_camera_region_camera_enhancement_t::stabilization.0,
            Self::ContrastAndVibrancy => {
                ar_camera_region_camera_enhancement_t::contrast_and_vibrancy.0
            }
        }
    }

    /// The core's word for one of ARKit's enhancements, or stabilisation for anything this build does not
    /// know - the one thing every enhancement includes.
    fn of(enhancement: ar_camera_region_camera_enhancement_t) -> Self {
        if enhancement == ar_camera_region_camera_enhancement_t::contrast_and_vibrancy {
            Self::ContrastAndVibrancy
        } else {
            Self::Stabilization
        }
    }
}

/// Why ARKit refused a camera region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraRegionError {
    /// The anchor was not added, and the code does not say why.
    AddFailed,
    /// The device already watches as many regions as it can for this enhancement.
    LimitReached,
    /// The anchor was not removed, and the code does not say why.
    RemoveFailed,
    /// A code this build has no word for.
    Unknown,
}

impl CameraRegionError {
    /// The core's word for one of ARKit's error codes.
    fn of(code: isize) -> Self {
        if code == ar_camera_region_error_code_t::add_anchor_failed.0 {
            Self::AddFailed
        } else if code == ar_camera_region_error_code_t::anchor_max_limit_reached.0 {
            Self::LimitReached
        } else if code == ar_camera_region_error_code_t::remove_anchor_failed.0 {
            Self::RemoveFailed
        } else {
            Self::Unknown
        }
    }
}

/// One rectangle of the room the camera is watching.
pub struct CameraRegion {
    /// The name this backend gave the region, which is what `remove_camera_region` takes. ARKit's own
    /// identifier is sixteen bytes and belongs to the provider; this is the handle a caller keeps.
    pub id: u32,
    /// Where the rectangle is in ARKit's world, which is the core's [`wxr::SpaceKind::Local`].
    pub pose: wxr::Pose,
    /// The rectangle's size in metres: width along the anchor's X axis, height along its Y.
    pub extent: Vec2,
    /// The enhancement the region was created with.
    pub enhancement: CameraEnhancement,
    /// When ARKit last updated the region, in seconds on the session's clock - zero until the first update
    /// arrives, which is a callback after the add rather than a frame after it.
    pub timestamp: f64,
    /// The newest picture, or `None` when none has arrived since the last call.
    pub image: Option<CameraRegionImage>,
}

/// One picture of a region.
pub struct CameraRegionImage {
    /// The pixel buffer, owned by this value. Its format is `pixel_format`, and its dimensions are
    /// `width` and `height`.
    pub buffer: CFRetained<CVPixelBuffer>,
    /// The buffer's width in pixels.
    pub width: usize,
    /// The buffer's height in pixels.
    pub height: usize,
    /// The CoreVideo pixel format type, such as `'BGRA'` or `'420f'`.
    pub pixel_format: u32,
}

/// What one region is, as both the app and ARKit's handler see it.
struct Slot {
    /// The request, kept so a region answers before its first picture arrives.
    pose: wxr::Pose,
    extent: Vec2,
    enhancement: CameraEnhancement,
    /// ARKit's name for the anchor, or `None` when the anchor was never made.
    identifier: Option<[u8; 16]>,
    timestamp: f64,
    /// The newest picture, taken by `camera_regions`.
    image: Option<RawImage>,
    /// The add's answer when it was a refusal.
    failure: Option<CameraRegionError>,
    /// Whether the app has asked for the region to go, or ARKit has reported it gone. Late updates for a
    /// region in this state are ignored rather than resurrecting it.
    gone: bool,
}

/// Camera regions: the provider, its queue, and one slot per region this session asked for.
pub(super) struct Regions {
    /// Held for the lifetime of the session: dropping it is not how a provider is removed from a running
    /// session.
    _provider: Retained<ar_camera_region_provider_t>,
    /// Held because the update handlers are registered for it, and the queue must outlive them.
    _queue: DispatchRetained<DispatchQueue>,
    /// One slot per region ever asked for, by the id this backend gave it. A removed region keeps its slot
    /// because ARKit may still call the handler with the address the slot is at; the slot is leaked for the
    /// same reason.
    slots: HashMap<u32, &'static Mutex<Slot>>,
    /// The anchor this backend created for each live region, kept alive until the region is removed rather
    /// than trusting the provider's own retain. A region is the one anchor here this crate makes, so it is
    /// the one whose lifetime it can keep.
    anchors: HashMap<u32, Retained<ar_camera_region_anchor_t>>,
    /// The next id to give out. Never reused, so a late update for a removed region cannot land in a new
    /// one's slot.
    next: u32,
}

impl Regions {
    /// Start the camera region provider, or `None` on a system that does not have it.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(providers: &ar_data_providers_t) -> Option<Self> {
        // The provider is a visionOS 26 symbol, and asking the OS first means it is never called on a
        // system that does not have it.
        if !objc2::available!(visionos = 26.0) {
            return None;
        }
        // SAFETY: the calls build ARKit objects and hand the provider to the collection the session
        // retains; support is asked first, because a provider on a device that has none answers nothing.
        unsafe {
            if !ar_camera_region_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_camera_region_configuration_t::new();
            let provider = ar_camera_region_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            // Serial, and not the main queue: a picture landing behind a frame's worth of work is a picture
            // the frame that wanted it never sees.
            let queue = DispatchQueue::new(Some(c"wxr.region"), None);
            Some(Self {
                _provider: provider,
                _queue: queue,
                slots: HashMap::new(),
                anchors: HashMap::new(),
                next: 0,
            })
        }
    }

    /// Ask ARKit to watch a rectangle, answering with the id the app keeps.
    ///
    /// The add is asynchronous: a device that refuses it leaves the region in the table with its error,
    /// which `camera_region_error` answers.
    pub(super) fn add(
        &mut self,
        pose: wxr::Pose,
        extent: Vec2,
        enhancement: CameraEnhancement,
    ) -> u32 {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        let slot = Box::leak(Box::new(Mutex::new(Slot {
            pose,
            extent,
            enhancement,
            identifier: None,
            timestamp: 0.0,
            image: None,
            failure: None,
            gone: false,
        })));
        // SAFETY: every call below is the provider's own add path: the anchor is created from the request,
        // the handler is registered before the add so the first picture cannot arrive before it exists, and
        // the context is the slot that lives as long as the process does.
        unsafe {
            let raw = sys::ar_camera_region_anchor_create_with_parameters(
                sys::Float4x4(
                    Mat4::from_rotation_translation(pose.orientation, pose.position)
                        .to_cols_array(),
                ),
                extent.x,
                extent.y,
                enhancement.code(),
            );
            match Retained::from_raw(raw.cast::<ar_camera_region_anchor_t>()) {
                Some(anchor) => {
                    let mut identifier = [0u8; 16];
                    ar_camera_region_anchor_t::identifier(&anchor, &mut identifier);
                    slot.get_mut()
                        .expect("the slot was just leaked and is not shared yet")
                        .identifier = Some(identifier);
                    let context = std::ptr::from_ref(&*slot).cast::<Mutex<Slot>>() as usize;
                    let handler: RcBlock<
                        'static,
                        fn(
                            *mut ar_camera_region_anchor_t,
                            *mut ar_camera_region_anchor_t,
                            *mut ar_camera_region_anchor_t,
                        ),
                    > = RcBlock::new(move |added, updated, removed| {
                        anchor_changed(context, added, updated, removed);
                    });
                    // Leaked for the reason every handler context here is: ARKit may call the block after
                    // this session is gone, and there is no point at which it says it is finished with one.
                    let handler = Box::leak(Box::new(handler));
                    ar_camera_region_provider_t::set_update_handler_for_anchor_with_identifier(
                        &self._provider,
                        &mut identifier,
                        Some(&self._queue),
                        Some(&**handler),
                    );
                    let context = context as *mut c_void;
                    ar_camera_region_provider_t::add_camera_region_anchor_f(
                        &self._provider,
                        &anchor,
                        context,
                        add_finished,
                    );
                    self.anchors.insert(id, anchor);
                }
                None => {
                    slot.get_mut()
                        .expect("the slot was just leaked and is not shared yet")
                        .failure = Some(CameraRegionError::AddFailed);
                }
            }
        }
        self.slots.insert(id, &*slot);
        id
    }

    /// Stop watching a region, by the id `add` gave.
    ///
    /// The slot is dropped from the table and the leaked slot is marked gone, so a picture already in
    /// flight is released rather than kept. The anchor itself is removed by identifier, which is the key the
    /// per-anchor handler was registered under and does not depend on the anchor object this backend made
    /// being the one ARKit tracks.
    pub(super) fn remove(&mut self, id: u32) {
        let Some(slot) = self.slots.remove(&id) else {
            return;
        };
        // Dropping this one is enough: ARKit holds its own reference for as long as the region exists.
        self.anchors.remove(&id);
        let Ok(mut state) = slot.lock() else {
            return;
        };
        let Some(identifier) = state.identifier else {
            return;
        };
        state.gone = true;
        state.image = None;
        drop(state);
        // SAFETY: the provider and the queue are live, the identifier is the anchor's own, and the context
        // is the slot that outlives the call.
        unsafe {
            ar_camera_region_provider_t::remove_camera_region_anchor_with_identifier_f(
                &self._provider,
                &mut { identifier },
                std::ptr::from_ref(slot).cast::<Mutex<Slot>>() as *mut c_void,
                remove_finished,
            );
        }
    }

    /// Every region ARKit has accepted, with whatever picture is unread, in id order.
    pub(super) fn all(&self) -> Vec<CameraRegion> {
        let mut out = Vec::with_capacity(self.slots.len());
        for (&id, slot) in &self.slots {
            let Ok(mut state) = slot.lock() else {
                continue;
            };
            if state.gone || state.failure.is_some() {
                continue;
            }
            out.push(CameraRegion {
                id,
                pose: state.pose,
                extent: state.extent,
                enhancement: state.enhancement,
                timestamp: state.timestamp,
                image: state.image.take().map(RawImage::into_owned),
            });
        }
        out.sort_unstable_by_key(|region| region.id);
        out
    }

    /// Why ARKit refused a region, or `None` when it did not.
    pub(super) fn error(&self, id: u32) -> Option<CameraRegionError> {
        self.slots.get(&id)?.lock().ok()?.failure
    }
}

impl ArKit {
    /// Ask the camera to watch a rectangle of the room, or `None` when this session has no region provider.
    ///
    /// The pose is the rectangle's centre and turn, the extent is its width and height in metres along the
    /// anchor's X and Y, and the enhancement is what ARKit should do to the picture. A device has a limit
    /// per enhancement; a region over it is created and refused, which
    /// [`ArKit::camera_region_error`] reports.
    pub fn add_camera_region(
        &mut self,
        pose: wxr::Pose,
        extent: Vec2,
        enhancement: CameraEnhancement,
    ) -> Option<u32> {
        self.regions
            .as_mut()
            .map(|regions| regions.add(pose, extent, enhancement))
    }

    /// Stop watching a region. An id that is not watching anything is ignored.
    pub fn remove_camera_region(&mut self, id: u32) {
        if let Some(regions) = &mut self.regions {
            regions.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two enhancements round-trip through ARKit's codes.
    #[test]
    fn an_enhancement_is_the_code_arkit_knows() {
        for enhancement in [
            CameraEnhancement::Stabilization,
            CameraEnhancement::ContrastAndVibrancy,
        ] {
            assert_eq!(
                CameraEnhancement::of(ar_camera_region_camera_enhancement_t(enhancement.code())),
                enhancement
            );
        }
    }

    /// A code this build does not know is stabilisation rather than a guess at a third pass.
    #[test]
    fn an_unknown_enhancement_is_the_plain_one() {
        assert_eq!(
            CameraEnhancement::of(ar_camera_region_camera_enhancement_t(99)),
            CameraEnhancement::Stabilization
        );
    }

    /// The three codes ARKit names map to their reasons, and anything else is unknown.
    #[test]
    fn a_refusal_carries_arkits_reason() {
        assert_eq!(
            CameraRegionError::of(ar_camera_region_error_code_t::add_anchor_failed.0),
            CameraRegionError::AddFailed
        );
        assert_eq!(
            CameraRegionError::of(ar_camera_region_error_code_t::anchor_max_limit_reached.0),
            CameraRegionError::LimitReached
        );
        assert_eq!(
            CameraRegionError::of(ar_camera_region_error_code_t::remove_anchor_failed.0),
            CameraRegionError::RemoveFailed
        );
        assert_eq!(CameraRegionError::of(-1), CameraRegionError::Unknown);
    }
}
