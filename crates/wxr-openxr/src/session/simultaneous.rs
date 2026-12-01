//! Hands and controllers at the same time - `XR_META_simultaneous_hands_and_controllers`.
//!
//! A runtime normally resolves a hand one way: it is either holding a controller, and the controller is what
//! is tracked, or it is empty, and the skeleton is. Meta's multimodal input is the third answer - both are
//! tracked at once - and it is what an app wants when one hand is a spell and the other is a tool with
//! haptics, or when it wants to show the wearer where the controllers are without leaving the scene.
//!
//! Two things about it are the extension's, and both are worth knowing before calling:
//!
//! * **A session starts paused.** The specification requires the feature to be paused when the session
//!   starts, so an app that wants it has to ask - and asking again is success rather than an error, so it
//!   does not have to remember what it asked last. It also overrides the runtime's own transitions: a
//!   double-tap or an automatic switch between hands and controllers stops being the thing that decides.
//! * **The interaction profile follows.** A runtime that can tell a controller is not being held switches the
//!   profile for that hand from the controller's to the hand's, so [`wxr::Session::profiles`] and what
//!   [`wxr::Session::inputs`] reports are how the app sees what the wearer is actually doing. This backend
//!   reads the skeleton and the controller pose from the same hand, so both answers are there with no extra
//!   work - the profile is what says which one the wearer is using.
//!
//! The vocabulary is this backend's rather than the core's: WebXR has one input source per device and no
//! notion of a runtime switching between them, and ARKit has no controllers at all. A core concept would be
//! one two of the three backends could never fill.

use super::*;

impl OpenXrSession {
    /// Ask the runtime to track the hands and the controllers at the same time, or to stop - which is
    /// `xrResumeSimultaneousHandsAndControllersTrackingMETA` and
    /// `xrPauseSimultaneousHandsAndControllersTrackingMETA`.
    ///
    /// Resuming is idempotent by the specification, and pausing a session that was never resumed is the state
    /// it was in anyway, so either call is safe to repeat. Resuming only works where the runtime says it
    /// supports the feature, which is `XrSystemSimultaneousHandsAndControllersPropertiesMETA` - asked once
    /// when the session was made - and everywhere else this is `Unsupported` before any call is made.
    ///
    /// `Unsupported` too when the instance was not made with the extension, which is the ordinary case of a
    /// runtime that has never heard of it.
    pub fn set_simultaneous_tracking(&self, simultaneous: bool) -> Result<(), wxr::Error> {
        let table = self
            .instance
            .exts()
            .meta_simultaneous_hands_and_controllers
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("simultaneous hands and controllers".into()))?;
        if simultaneous && !self.simultaneous_supported {
            return Err(wxr::Error::Unsupported(
                "simultaneous hands and controllers on this runtime".into(),
            ));
        }
        // Both calls take a structure with only a header in it, so the two differ in nothing but which way
        // they go.
        let result = if simultaneous {
            let info = openxr_sys::SimultaneousHandsAndControllersTrackingResumeInfoMETA {
                ty: openxr_sys::SimultaneousHandsAndControllersTrackingResumeInfoMETA::TYPE,
                next: std::ptr::null(),
            };
            // SAFETY: the session is live for this borrow, the info is a live input structure with its header
            // filled in, and the table was loaded for this instance.
            unsafe {
                (table.resume_simultaneous_hands_and_controllers_tracking)(
                    self.session.as_raw(),
                    &info,
                )
            }
        } else {
            let info = openxr_sys::SimultaneousHandsAndControllersTrackingPauseInfoMETA {
                ty: openxr_sys::SimultaneousHandsAndControllersTrackingPauseInfoMETA::TYPE,
                next: std::ptr::null(),
            };
            // SAFETY: the same three facts as above.
            unsafe {
                (table.pause_simultaneous_hands_and_controllers_tracking)(
                    self.session.as_raw(),
                    &info,
                )
            }
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        Ok(())
    }
}

/// Whether the runtime offers the feature, from `XrSystemSimultaneousHandsAndControllersPropertiesMETA`
/// chained to `xrGetSystemProperties`.
///
/// `false` when the instance was not made with the extension, would not answer, or answered no - the three
/// cases where there is no feature to start.
pub(crate) fn supported(instance: &xr::Instance, system: xr::SystemId) -> bool {
    // A runtime that does not know the structure would reject the chain rather than ignore it, so it is
    // asked only where the extension was enabled.
    if instance
        .exts()
        .meta_simultaneous_hands_and_controllers
        .is_none()
    {
        return false;
    }
    let mut properties =
        openxr_sys::SystemSimultaneousHandsAndControllersPropertiesMETA::out(std::ptr::null_mut());
    let mut system_properties = openxr_sys::SystemProperties::out(properties.as_mut_ptr().cast());
    // SAFETY: both structures are live out-parameters with their headers filled in, and the instance and
    // system are the runtime's own and outlive the call.
    let result = unsafe {
        (instance.fp().get_system_properties)(
            instance.as_raw(),
            system,
            system_properties.as_mut_ptr(),
        )
    };
    if result != openxr_sys::Result::SUCCESS {
        log::debug!("wxr-openxr: no simultaneous tracking support: {result:?}");
        return false;
    }
    // SAFETY: success is the runtime's promise that it filled in every structure in the chain it was given.
    let properties = unsafe { properties.assume_init() };
    properties
        .supports_simultaneous_hands_and_controllers
        .into()
}
