//! Where the two eyes are on the head, as ARKit describes the optics.
//!
//! `ar_stereo_properties_provider_t` is a pull provider like world tracking: it is added to the session's
//! data providers and answers `ar_stereo_properties_provider_get_viewpoint_properties` with a fresh
//! `ar_viewpoint_properties_t`, which says how each eye's viewpoint sits in the device's own space. It is
//! not the frame's eye transforms - those are the compositor's, and they carry the whole pose chain down to
//! the space the app draws in - but the geometry of the hardware itself: where the two viewports are on this
//! headset, which an app measuring the optics or placing a per-eye effect needs.
//!
//! **A pull, and a copy.** The provider fills one properties object that this session owns, and the two
//! matrices are read out of it here rather than kept, because ARKit reuses the object for the next answer.
//! `None` is an answer ARKit has not updated yet - before the session has run, or while it has nothing to
//! say about the optics - which is a frame to draw without them rather than a frame to fail, the same trade
//! every other provider here makes.

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_data_providers_t, ar_stereo_properties_configuration_t, ar_stereo_properties_provider_t,
    ar_viewpoint_properties_t,
};
use wxr::glam::Mat4;

use super::{ArKit, as_data_provider};
use crate::sys;

/// The two viewpoints of the headset, each in the device's own space.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Viewpoints {
    /// The transform that takes a point in the left eye's space to the device's.
    pub left: Mat4,
    /// The transform that takes a point in the right eye's space to the device's.
    pub right: Mat4,
}

/// Stereo properties: the provider and the one properties object its answers fill.
pub(super) struct Stereo {
    /// Held for the session's lifetime, like every other provider: dropping it is not how a provider is
    /// removed from a running session, and nothing here would want to.
    provider: Retained<ar_stereo_properties_provider_t>,
    /// The object the provider writes into. Kept because the query fills a caller's object rather than
    /// answering with a new one, so a pull has to have somewhere to put the answer.
    properties: Retained<ar_viewpoint_properties_t>,
}

impl Stereo {
    /// Start stereo properties, or `None` on a device that does not describe its optics.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(providers: &ar_data_providers_t) -> Option<Self> {
        // SAFETY: the calls build ARKit objects and hand the provider to the collection the session
        // retains; support is asked first, because a provider on a device that has none answers nothing.
        unsafe {
            if !ar_stereo_properties_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_stereo_properties_configuration_t::new();
            let provider = ar_stereo_properties_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            Some(Self {
                provider,
                properties: ar_viewpoint_properties_t::new(),
            })
        }
    }

    /// The two viewpoints as ARKit last described them, or `None` when it has not updated them.
    pub(super) fn viewpoints(&self) -> Option<Viewpoints> {
        // SAFETY: the provider and the properties object are both live for the session's life, and the query
        // writes the one this value owns.
        let updated = unsafe {
            ar_stereo_properties_provider_t::viewpoint_properties(&self.provider, &self.properties)
        };
        if !updated {
            return None;
        }
        let properties = Retained::as_ptr(&self.properties).cast::<c_void>();
        // SAFETY: the query above just filled the live properties object, and the two getters read it.
        unsafe {
            Some(Viewpoints {
                left: Mat4::from_cols_array(
                    &sys::ar_viewpoint_properties_get_device_from_left_viewpoint_transform(
                        properties,
                    )
                    .0,
                ),
                right: Mat4::from_cols_array(
                    &sys::ar_viewpoint_properties_get_device_from_right_viewpoint_transform(
                        properties,
                    )
                    .0,
                ),
            })
        }
    }
}

impl ArKit {
    /// Whether the stereo viewpoint provider came up, which is a property of the device.
    pub fn has_viewpoints(&self) -> bool {
        self.stereo.is_some()
    }

    /// Where the two eyes are in the device's own space, or `None` before ARKit has an answer.
    ///
    /// A copy like [`ArKit::planes`]: ARKit may refine the optics as it learns about the wearer, and the
    /// matrices are a few floats rather than a cache worth keeping.
    pub fn viewpoints(&self) -> Option<Viewpoints> {
        self.stereo.as_ref()?.viewpoints()
    }
}
