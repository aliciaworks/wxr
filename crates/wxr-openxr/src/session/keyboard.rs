//! The physical keyboard the runtime can see, which is `XR_FB_keyboard_tracking`.
//!
//! A keyboard is not an input source. Its keys reach the app through the platform's text input, and what this
//! extension adds is where the keyboard *is*, how big it is and which kind it is - so a scene can put a model
//! of it where the wearer's hands are typing instead of where a guess put it. The runtime answers for the
//! keyboard it is tracking now, not for a list of keyboards it has ever seen.
//!
//! The pose does not come with the description. `xrQuerySystemTrackedKeyboardFB` says which keyboard exists,
//! and `xrCreateKeyboardSpaceFB` makes a space for it; the space is located against the caller's and dropped
//! again before this call returns, because the answer is a place in the frame that asked rather than a handle
//! the app is expected to keep. A runtime with no keyboard answers with a description whose flags do not say
//! `EXISTS`, which is `None` rather than a refusal.

use openxr_sys::Handle as _;

use super::*;

/// A physical keyboard the runtime is tracking.
#[derive(Clone, PartialEq, Debug)]
pub struct Keyboard {
    /// The runtime's name for it, which is a label for a person and not a key that survives a session.
    pub name: String,
    /// Its size in metres, in the keyboard's own space: width, height and depth.
    pub size: wxr::glam::Vec3,
    /// Where it is in the space the query named.
    pub pose: wxr::Pose,
    /// Whether it is the keyboard built into the device rather than one in the room.
    pub local: bool,
    /// Whether it is a keyboard somewhere else, seen over a remote connection.
    pub remote: bool,
    /// Whether it is connected to the system right now. A keyboard that exists and is not connected is one
    /// the runtime can still place, which is why this is a field rather than a reason to answer `None`.
    pub connected: bool,
}

impl OpenXrSession {
    /// The keyboard the runtime is tracking, in `space`, when there is one.
    ///
    /// `Ok(None)` is a runtime with the extension and no keyboard: nobody is typing, or it is out of view.
    /// `Unsupported` is a runtime or a system without `XR_FB_keyboard_tracking`, or a space this session did
    /// not hand out - the same two refusals the other capabilities here answer with.
    pub fn keyboard(&self, space: wxr::ReferenceSpace) -> Result<Option<Keyboard>, wxr::Error> {
        let Some(base) = self.reference(space) else {
            return Err(wxr::Error::NoSpace(space.kind));
        };
        if !self.keyboard_supported {
            return Err(wxr::Error::Unsupported("keyboard tracking".into()));
        }
        let Some(table) = self.instance.exts().fb_keyboard_tracking.as_ref() else {
            return Err(wxr::Error::Unsupported("keyboard tracking".into()));
        };
        let table = *table;

        // Both kinds of keyboard: the one on the headset and one the runtime can see over a link are both
        // keyboards an app can draw, and the description says which it got.
        let query = openxr_sys::KeyboardTrackingQueryFB {
            ty: openxr_sys::StructureType::KEYBOARD_TRACKING_QUERY_FB,
            next: std::ptr::null_mut(),
            flags: openxr_sys::KeyboardTrackingQueryFlagsFB::LOCAL
                | openxr_sys::KeyboardTrackingQueryFlagsFB::REMOTE,
        };
        let mut description = openxr_sys::KeyboardTrackingDescriptionFB {
            tracked_keyboard_id: 0,
            size: openxr_sys::Vector3f {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            flags: openxr_sys::KeyboardTrackingFlagsFB::EMPTY,
            name: [0; openxr_sys::MAX_KEYBOARD_TRACKING_NAME_SIZE_FB],
        };
        // SAFETY: the session is live, the query is fully initialised, and the description is an
        // out-parameter that outlives the call.
        let result = unsafe {
            (table.query_system_tracked_keyboard)(self.session.as_raw(), &query, &mut description)
        };
        if result == openxr_sys::Result::ERROR_FEATURE_UNSUPPORTED {
            return Err(wxr::Error::Unsupported("keyboard tracking".into()));
        }
        if result != openxr_sys::Result::SUCCESS {
            return Err(Error::runtime("query the tracked keyboard", result).into());
        }
        if !description
            .flags
            .contains(openxr_sys::KeyboardTrackingFlagsFB::EXISTS)
        {
            return Ok(None);
        }

        // The description has no pose, so the keyboard's own space is made for this one answer and located
        // against the caller's. It is dropped at the end of the call, which destroys it.
        let info = openxr_sys::KeyboardSpaceCreateInfoFB {
            ty: openxr_sys::StructureType::KEYBOARD_SPACE_CREATE_INFO_FB,
            next: std::ptr::null_mut(),
            tracked_keyboard_id: description.tracked_keyboard_id,
        };
        let mut handle = openxr_sys::Space::NULL;
        // SAFETY: the session is live, the id is the one the query just returned, and `handle` is an
        // out-parameter that outlives the call.
        let result =
            unsafe { (table.create_keyboard_space)(self.session.as_raw(), &info, &mut handle) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(Error::runtime("make the keyboard's space", result).into());
        }
        // SAFETY: success is the runtime's promise that `handle` is a live space belonging to this session,
        // and the clone keeps that session alive for as long as the space.
        let keyboard = unsafe { xr::Space::reference_from_raw(self.session.clone(), handle) };
        let location = keyboard
            .locate(base, self.predicted)
            .map_err(|error| wxr::Error::Present(format!("{error:?}").into()))?;
        if !is_located(location.location_flags) {
            return Ok(None);
        }
        Ok(described(&description, pose(location.pose)))
    }
}

/// The description as the core's answer, or `None` when the flags do not say a keyboard exists.
///
/// Kept apart from the call so the flags, the name and the size can be checked without a runtime: the pose
/// is the caller's, and every other field is the description's.
fn described(
    description: &openxr_sys::KeyboardTrackingDescriptionFB,
    pose: wxr::Pose,
) -> Option<Keyboard> {
    use openxr_sys::KeyboardTrackingFlagsFB as Bits;
    let flags = description.flags;
    if !flags.contains(Bits::EXISTS) {
        return None;
    }
    // The extension says the name is NUL-terminated; a buffer that fills every byte is still a name, and
    // `from_bytes_until_nul` is the read that cannot walk past it. The bytes are read as they are rather
    // than through `c_char`, which is signed on Apple and unsigned on Linux.
    // SAFETY: the array is the runtime's, and the slice covers exactly it.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            description.name.as_ptr().cast::<u8>(),
            description.name.len(),
        )
    };
    let name = std::ffi::CStr::from_bytes_until_nul(bytes)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(Keyboard {
        name,
        size: wxr::glam::Vec3::new(description.size.x, description.size.y, description.size.z),
        pose,
        local: flags.contains(Bits::LOCAL),
        remote: flags.contains(Bits::REMOTE),
        connected: flags.contains(Bits::CONNECTED),
    })
}

/// Whether the system has a keyboard for this extension to track, from
/// `XrSystemKeyboardTrackingPropertiesFB`.
///
/// The extension is an instance fact and the keyboard is the system's, so both are asked - the pair every
/// other capability here is built from. `false` when the extension was not enabled, the system would not
/// answer, or answered no.
pub(crate) fn supported(instance: &xr::Instance, system: xr::SystemId) -> bool {
    if instance.exts().fb_keyboard_tracking.is_none() {
        return false;
    }
    let mut properties = openxr_sys::SystemKeyboardTrackingPropertiesFB::out(std::ptr::null_mut());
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
        log::debug!("wxr-openxr: no keyboard tracking: {result:?}");
        return false;
    }
    // SAFETY: success is the runtime's promise that it filled in every structure in the chain.
    let properties = unsafe { properties.assume_init() };
    properties.supports_keyboard_tracking.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn description(
        flags: openxr_sys::KeyboardTrackingFlagsFB,
        name: &str,
    ) -> openxr_sys::KeyboardTrackingDescriptionFB {
        let mut raw = openxr_sys::KeyboardTrackingDescriptionFB {
            tracked_keyboard_id: 7,
            size: openxr_sys::Vector3f {
                x: 0.3,
                y: 0.02,
                z: 0.12,
            },
            flags,
            name: [0; openxr_sys::MAX_KEYBOARD_TRACKING_NAME_SIZE_FB],
        };
        for (slot, byte) in raw.name.iter_mut().zip(name.bytes()) {
            *slot = byte as _;
        }
        raw
    }

    #[test]
    fn a_description_without_a_keyboard_is_none() {
        let raw = description(openxr_sys::KeyboardTrackingFlagsFB::EMPTY, "");
        assert_eq!(described(&raw, wxr::Pose::IDENTITY), None);
    }

    #[test]
    fn a_description_carries_the_keyboard_it_names() {
        use openxr_sys::KeyboardTrackingFlagsFB as Bits;
        let raw = description(Bits::EXISTS | Bits::LOCAL | Bits::CONNECTED, "a keyboard");
        let keyboard = described(&raw, wxr::Pose::IDENTITY).expect("a keyboard exists");
        assert_eq!(keyboard.name, "a keyboard");
        assert_eq!(keyboard.size, wxr::glam::Vec3::new(0.3, 0.02, 0.12));
        assert!(keyboard.local);
        assert!(!keyboard.remote);
        assert!(keyboard.connected);
    }
}
