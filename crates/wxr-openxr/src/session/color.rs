//! The gamut a frame is in, and the one the display was built for - `XR_FB_color_space`.
//!
//! A headset's display is not an sRGB monitor: its primaries and white point are its own, and a compositor
//! that is handed sRGB-encoded pixels will either show them slightly wrong or spend a pass converting them.
//! This extension is the two answers that avoid both: `xrEnumerateColorSpacesFB` says which gamuts the
//! runtime can put a frame in, `xrSetColorSpaceFB` labels the frames, and `XrSystemColorSpacePropertiesFB`
//! says which gamut the display itself uses - the one to author in when colour has to land as authored.
//!
//! The vocabulary is this backend's rather than the core's for the usual reason: a browser's canvas and a
//! CompositorServices drawable are handed encoded pixels by a compositor that owns the gamut conversation, so
//! neither has a word for it. A renderer on those platforms has nothing to translate these into.
//!
//! Setting a gamut does not convert anything. The extension is a label, not a filter: the app writes pixels
//! in the gamut it names, and the compositor trusts the label. Calling `set_color_space` for a gamut the
//! app did not author in is therefore worse than not calling it at all.

use super::*;

/// One of the gamuts a runtime can put a frame in, `XrColorSpaceFB`.
///
/// The list is fixed by the specification, and a runtime may add to it in an extension newer than this
/// crate; such a value is not named here, because naming it after a neighbour would claim primaries the
/// frame does not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorSpace {
    /// No correction: the compositor passes the pixels through. The extension calls this not recommended for
    /// production, and it is the right answer only for an app that has already matched the display itself.
    Unmanaged,
    /// Rec. 2020 primaries with a D65 white point.
    Rec2020,
    /// Rec. 709 primaries, which are what sRGB is built on.
    Rec709,
    /// Meta's own gamut, between P3 and Adobe RGB at D75 - the one the extension calls the preferred space
    /// for standardised colour across its headsets.
    RiftCv1,
    /// Rec. 709-like primaries at D75, for the headset that followed Rift CV1.
    RiftS,
    /// Quest's own gamut: Rift CV1-like primaries at D75.
    Quest,
    /// DCI-P3 primaries at a D65 white point, which is the P3 monitors use.
    P3,
    /// Adobe RGB primaries.
    AdobeRgb,
}

impl OpenXrSession {
    /// The gamuts this session can be asked for, which is `xrEnumerateColorSpacesFB`.
    ///
    /// The list is fixed for the session's whole life - the specification requires the same answer every
    /// time - so a caller that wants to know once and keep it can. A gamut newer than this crate is left out
    /// rather than reported as one of its neighbours, because guessing would label the frame with the wrong
    /// primaries; `set_color_space` still refuses a value this crate cannot name, since there is no `ColorSpace`
    /// to hand it.
    ///
    /// `Unsupported` when the instance was not made with `XR_FB_color_space`, which is the one case where the
    /// question has nowhere to go.
    pub fn color_spaces(&self) -> Result<Vec<ColorSpace>, wxr::Error> {
        let table = self
            .instance
            .exts()
            .fb_color_space
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("color spaces".into()))?;

        // The size query: zero capacity with no array is how the specification asks for the count, and it
        // writes nothing but that count.
        let mut count = 0u32;
        // SAFETY: the session is live for this borrow, and a null array with zero capacity is the query the
        // specification defines rather than a buffer the runtime may write through.
        let result = unsafe {
            (table.enumerate_color_spaces)(
                self.session.as_raw(),
                0,
                &mut count,
                std::ptr::null_mut(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        if count == 0 {
            return Ok(Vec::new());
        }

        // The value is only a placeholder for the runtime to overwrite, and every slot the call leaves is
        // trimmed below rather than kept as the placeholder.
        let mut raw = vec![openxr_sys::ColorSpaceFB::UNMANAGED; count as usize];
        let mut written = count;
        // SAFETY: the array has the capacity just asked for, and the count is a live out-parameter.
        let result = unsafe {
            (table.enumerate_color_spaces)(
                self.session.as_raw(),
                count,
                &mut written,
                raw.as_mut_ptr(),
            )
        };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(format!("{result:?}").into()));
        }
        raw.truncate(written as usize);
        Ok(raw.into_iter().filter_map(from_fb).collect())
    }

    /// Tell the compositor which gamut this app's frames are in, which is `xrSetColorSpaceFB`.
    ///
    /// The call labels the frames it does not convert them, so the value has to be the one the app actually
    /// drew in. Without it the runtime uses the gamut it deems appropriate, which is usually
    /// [`ColorSpace::RiftCv1`] on Meta's PC and mobile headsets.
    ///
    /// `Unsupported` when the instance was not made with `XR_FB_color_space`, or when the runtime answers
    /// `XR_ERROR_COLOR_SPACE_UNSUPPORTED_FB` - the specification's answer for a value it did not enumerate.
    pub fn set_color_space(&self, space: ColorSpace) -> Result<(), wxr::Error> {
        let table = self
            .instance
            .exts()
            .fb_color_space
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("color spaces".into()))?;
        // SAFETY: the session is live for this borrow, and the value is a plain enumeration the runtime takes
        // by value.
        let result = unsafe { (table.set_color_space)(self.session.as_raw(), to_fb(space)) };
        match result {
            openxr_sys::Result::SUCCESS => Ok(()),
            openxr_sys::Result::ERROR_COLOR_SPACE_UNSUPPORTED_FB => Err(wxr::Error::Unsupported(
                format!("the color space {space:?}").into(),
            )),
            other => Err(wxr::Error::Rejected(format!("{other:?}").into())),
        }
    }
}

/// The gamut the display itself was built for, which is `XrSystemColorSpacePropertiesFB` chained to
/// `xrGetSystemProperties`.
///
/// `None` when the runtime was not made with `XR_FB_color_space`, would not answer, or answered with a gamut
/// newer than this crate - the three cases where there is no name here to give.
pub(crate) fn native_color_space(
    instance: &xr::Instance,
    system: xr::SystemId,
) -> Option<ColorSpace> {
    // The property is part of this extension, so a runtime that does not know it would reject the chained
    // structure rather than ignore it - asking only where the table exists keeps that from being a failed
    // call.
    instance.exts().fb_color_space.as_ref()?;

    let mut colors = openxr_sys::SystemColorSpacePropertiesFB::out(std::ptr::null_mut());
    let mut properties = openxr_sys::SystemProperties::out(colors.as_mut_ptr().cast());
    // SAFETY: `properties` and the structure chained off it are live out-parameters whose headers are filled
    // in, and the instance and system are the runtime's own and outlive the call.
    let result = unsafe {
        (instance.fp().get_system_properties)(instance.as_raw(), system, properties.as_mut_ptr())
    };
    if result != openxr_sys::Result::SUCCESS {
        log::debug!("wxr-openxr: no native color space: {result:?}");
        return None;
    }
    // SAFETY: the call returned success, which is the runtime's promise that it filled in every structure in
    // the chain it was given.
    let colors = unsafe { colors.assume_init() };
    from_fb(colors.color_space)
}

/// This crate's name for a gamut, or `None` when the raw value is one it does not know.
fn from_fb(space: openxr_sys::ColorSpaceFB) -> Option<ColorSpace> {
    Some(match space {
        openxr_sys::ColorSpaceFB::UNMANAGED => ColorSpace::Unmanaged,
        openxr_sys::ColorSpaceFB::REC2020 => ColorSpace::Rec2020,
        openxr_sys::ColorSpaceFB::REC709 => ColorSpace::Rec709,
        openxr_sys::ColorSpaceFB::RIFT_CV1 => ColorSpace::RiftCv1,
        openxr_sys::ColorSpaceFB::RIFT_S => ColorSpace::RiftS,
        openxr_sys::ColorSpaceFB::QUEST => ColorSpace::Quest,
        openxr_sys::ColorSpaceFB::P3 => ColorSpace::P3,
        openxr_sys::ColorSpaceFB::ADOBE_RGB => ColorSpace::AdobeRgb,
        _ => return None,
    })
}

/// The runtime's value for one of the gamuts this crate names.
fn to_fb(space: ColorSpace) -> openxr_sys::ColorSpaceFB {
    match space {
        ColorSpace::Unmanaged => openxr_sys::ColorSpaceFB::UNMANAGED,
        ColorSpace::Rec2020 => openxr_sys::ColorSpaceFB::REC2020,
        ColorSpace::Rec709 => openxr_sys::ColorSpaceFB::REC709,
        ColorSpace::RiftCv1 => openxr_sys::ColorSpaceFB::RIFT_CV1,
        ColorSpace::RiftS => openxr_sys::ColorSpaceFB::RIFT_S,
        ColorSpace::Quest => openxr_sys::ColorSpaceFB::QUEST,
        ColorSpace::P3 => openxr_sys::ColorSpaceFB::P3,
        ColorSpace::AdobeRgb => openxr_sys::ColorSpaceFB::ADOBE_RGB,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_named_gamut_survives_a_round_trip() {
        for space in [
            ColorSpace::Unmanaged,
            ColorSpace::Rec2020,
            ColorSpace::Rec709,
            ColorSpace::RiftCv1,
            ColorSpace::RiftS,
            ColorSpace::Quest,
            ColorSpace::P3,
            ColorSpace::AdobeRgb,
        ] {
            assert_eq!(from_fb(to_fb(space)), Some(space));
        }
    }

    #[test]
    fn a_gamut_newer_than_this_crate_has_no_name() {
        // The raw type is a newtype rather than an enum, so a runtime can answer with a value the
        // specification did not define when this crate was written. Naming it after a neighbour would be a
        // quiet lie about the frame's primaries.
        assert_eq!(from_fb(openxr_sys::ColorSpaceFB::from_raw(1234)), None);
    }
}
