//! Leaving the wearer's hands out of the depth map, which is `XR_META_environment_depth`'s hand removal.
//!
//! The extension measures the room, and the wearer's hands are part of what it sees: a hand is nearer to the
//! camera than anything behind it, so it wins the depth test against the scene and occludes it. An app that
//! draws its own hands - from the hand-tracking extension, say - wants the depth map to be the room *behind*
//! them; otherwise the two answers fight and the app's hands are hidden by the runtime's copy of the same
//! hands. With removal on, the runtime replaces the depth pixels the hands cover with an estimate of the
//! background behind them.
//!
//! It is a capability of the backend rather than of the core, because whether there are hands to remove is a
//! question about a depth provider, and the core has one depth concept with no hands in it. A renderer that
//! wants to answer it differently for another runtime does so in that backend.
//!
//! The runtime's own answer to "can you?" is `XrSystemEnvironmentDepthPropertiesMETA::supportsHandRemoval`,
//! asked once when the provider is made. The set call must answer `XR_ERROR_FEATURE_UNSUPPORTED` when that
//! boolean is false, so a known no becomes [`wxr::Error::Unsupported`] without a call that can only fail.
//! Removal may be turned on and off at any time - it is not tied to the provider being started - so a caller
//! can switch it per frame.

use super::*;

impl EnvironmentDepth {
    /// Ask the runtime for hand removal, which is `xrSetEnvironmentDepthHandRemovalMETA`.
    ///
    /// A runtime that said it cannot is answered without a call. A runtime whose answer to the system
    /// properties query was lost is asked, and its `XR_ERROR_FEATURE_UNSUPPORTED` is remembered so a second
    /// ask is not another call. The setting lives on the provider and not on the frame, so it applies to the
    /// next acquire whether or not the provider was running when it was set.
    pub(super) fn set_hand_removal(&mut self, enabled: bool) -> Result<(), wxr::Error> {
        if self.hand_removal == Some(false) {
            return Err(wxr::Error::Unsupported("depth hand removal".into()));
        }
        let info = openxr_sys::EnvironmentDepthHandRemovalSetInfoMETA {
            ty: openxr_sys::StructureType::ENVIRONMENT_DEPTH_HAND_REMOVAL_SET_INFO_META,
            next: std::ptr::null(),
            enabled: enabled.into(),
        };
        // SAFETY: the provider is live for as long as this struct, and `info` is a fully built input
        // structure that outlives the call.
        let result =
            unsafe { (self.table.set_environment_depth_hand_removal)(self.provider, &info) };
        match result {
            openxr_sys::Result::SUCCESS => Ok(()),
            openxr_sys::Result::ERROR_FEATURE_UNSUPPORTED => {
                // The runtime just said no, which is the same answer the system properties query would have
                // given; remembering it keeps the next ask from being a call that can only say no again.
                self.hand_removal = Some(false);
                Err(wxr::Error::Unsupported("depth hand removal".into()))
            }
            other => Err(wxr::Error::Rejected(format!("{other:?}").into())),
        }
    }
}

impl OpenXrSession {
    /// Turn the runtime's removal of the wearer's hands from the depth map on or off, which is
    /// `xrSetEnvironmentDepthHandRemovalMETA`.
    ///
    /// With it on, the runtime replaces the depth pixels the hands cover with an estimate of the background,
    /// so [`wxr::Session::environment_depth`] measures the room and not the hands in front of it. That is
    /// what an app that draws its own hands from [`wxr::Session::hand`] wants: the room still occludes the
    /// scene, and the app's hands are not covered by a second, runtime-made copy of themselves. The extension
    /// does not state which way it starts, so this backend asks for nothing until the app does; it can be
    /// changed at any time - the provider does not have to be running.
    ///
    /// `Unsupported` when this session has no depth provider, or when the runtime has one but does not offer
    /// hand removal: the extension requires the set call to answer `XR_ERROR_FEATURE_UNSUPPORTED` for a
    /// system whose `supportsHandRemoval` is false, and this backend passes that answer on rather than
    /// pretending the setting took.
    pub fn set_depth_hand_removal(&mut self, enabled: bool) -> Result<(), wxr::Error> {
        let Some(depth) = self.depth.as_mut() else {
            return Err(wxr::Error::Unsupported("depth hand removal".into()));
        };
        depth.set_hand_removal(enabled)
    }
}

/// Whether the runtime says it can leave hands out of the depth map, asked once when the provider is made.
///
/// `supportsHandRemoval` is one of the two booleans in `XrSystemEnvironmentDepthPropertiesMETA`, and the
/// only place the extension states it before the set call. `None` is "the runtime did not answer" and not
/// "no": the set call is required to answer `XR_ERROR_FEATURE_UNSUPPORTED` itself, so the first ask settles
/// it either way.
pub(super) fn supports_hand_removal(instance: &xr::Instance, system: xr::SystemId) -> Option<bool> {
    let mut depth = openxr_sys::SystemEnvironmentDepthPropertiesMETA::out(std::ptr::null_mut());
    let mut properties = openxr_sys::SystemProperties::out(depth.as_mut_ptr().cast());
    // SAFETY: `properties` and the structure chained off it are live out-parameters whose headers are
    // filled in, and the instance and system are the runtime's own and outlive the call.
    let result = unsafe {
        (instance.fp().get_system_properties)(instance.as_raw(), system, properties.as_mut_ptr())
    };
    if result != openxr_sys::Result::SUCCESS {
        log::debug!("wxr-openxr: no answer on depth hand removal: {result:?}");
        return None;
    }
    // SAFETY: the call returned success, which is the runtime's promise that it filled in every structure in
    // the chain it was given.
    let depth = unsafe { depth.assume_init() };
    Some(depth.supports_hand_removal.into())
}
