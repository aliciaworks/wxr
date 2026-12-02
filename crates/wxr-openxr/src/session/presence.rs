//! Whether anyone is wearing the device, which is `XR_EXT_user_presence`.
//!
//! The core's [`wxr::Visibility`] is whether the session is on a display: a headset on a desk can be
//! `Visible` with the run loop healthy and nobody in it. Presence is the other question - is there a wearer -
//! and only OpenXR has an extension that answers it. WebXR's visibility is a page, and visionOS's layer
//! renderer knows whether it is running rather than whether it is being worn, so the vocabulary stays here
//! beside the platform that reports it.
//!
//! There is no query call: `XR_EXT_user_presence` is a [system property](Self::supports_user_presence) and
//! one event, which the specification queues when the session starts running as well as whenever the answer
//! changes. So a session that has been begun has a value after its next poll, and one that has not has
//! `None` - which is also the answer from a runtime without the extension, and why the two are told apart.

use super::*;

/// Whether the runtime has detected someone in the experience.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UserPresence {
    /// Someone is there: the headset is being worn, or, on a system that is not worn, someone is in the
    /// tracking area.
    Present,
    /// The system has detected nobody.
    Absent,
}

impl OpenXrSession {
    /// Whether anyone is wearing the device, from the last presence event.
    ///
    /// `None` before the runtime has said, which is a session that has not been begun and a runtime without
    /// [`supports_user_presence`](Self::supports_user_presence) alike. The event is queued when a session
    /// starts running, so the first poll after [`wxr::Session::begin`] is where a supported session's answer
    /// arrives - and a change after that is the same value being replaced.
    ///
    /// This is news a frame loop acts on: a headset that is `Absent` is a scene nobody is looking at, and
    /// pausing the expensive half of a frame until it is `Present` again is the use the extension exists for.
    pub fn user_presence(&self) -> Option<UserPresence> {
        self.user_presence
    }

    /// Whether this runtime can report presence at all, from `XrSystemUserPresencePropertiesEXT`.
    ///
    /// The extension says the runtime has the event and the property. The system property says whether this
    /// device has a way to detect a wearer, which a runtime on a desktop may not: `false` means
    /// [`user_presence`](Self::user_presence) will stay `None` rather than that nobody is there.
    pub fn supports_user_presence(&self) -> bool {
        self.presence_supported
    }
}

/// Whether the system has presence to report, from `XrSystemUserPresencePropertiesEXT`.
///
/// The extension is an instance fact and the presence is the system's, so both are asked - the same pair
/// the eye trackers are built from. `false` when the extension was not enabled, the system would not answer,
/// or answered no.
pub(crate) fn supported(instance: &xr::Instance, system: xr::SystemId) -> bool {
    if instance.exts().ext_user_presence.is_none() {
        return false;
    }
    let mut properties = openxr_sys::SystemUserPresencePropertiesEXT::out(std::ptr::null_mut());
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
        log::debug!("wxr-openxr: no presence support: {result:?}");
        return false;
    }
    // SAFETY: success is the runtime's promise that it filled in every structure in the chain.
    let properties = unsafe { properties.assume_init() };
    properties.supports_user_presence.into()
}
