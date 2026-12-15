//! What the camera device gave this session, said in words an app can read.
//!
//! The provider asks the device which formats exist and takes the first answer, so nothing here was chosen by
//! the app or by this crate. That makes the answer something to report rather than something to configure:
//! an app that gets `BGRA` at half the resolution it expected has to be able to see that, and the frame's own
//! buffer says what it is only if the app already knows what to look for.
//!
//! **Nothing here changes while the session runs.** The format is fixed when the provider is made, so it is
//! read once at start and copied into [`CameraFormat`] rather than asked for again on every query.
//!
//! **The rectification getter arrived in visionOS 26.** On an older system [`Rectification::Unknown`] is the
//! answer: that is true, and it is the same shape as a provider this device does not support.

use objc2_ar_kit::{
    ar_camera_position_t, ar_camera_rectification_type_t, ar_camera_type_t,
    ar_camera_video_format_t,
};

/// Which camera a sample came from, or which cameras a format covers.
///
/// A format may name a single side or both - a stereo format covers the pair - while a sample is always one
/// picture from one camera, so a [`CameraSample`](super::CameraSample) never reports [`Both`](CameraPosition::Both).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraPosition {
    /// The left camera's picture.
    Left,
    /// The right camera's picture.
    Right,
    /// A format or stream that covers the stereo pair.
    Both,
    /// ARKit reported a position this binding does not name.
    Unknown,
}

/// Which camera the format is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraType {
    /// The main camera, which is the only one ARKit's C API names.
    Main,
    /// A type this binding does not name.
    Unknown,
}

/// How a format's pair of pictures relates to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rectification {
    /// One picture, or two that are not matched to each other.
    Mono,
    /// Two pictures rectified so that a point in one is on the same row in the other - what stereo depth
    /// from the pair needs.
    StereoCorrected,
    /// A rectification this binding does not name, or a system too old to report one.
    Unknown,
}

/// The video format the provider was set up with, as the device described it.
///
/// The format is chosen by asking the device and taking the first answer, so the app cannot know what it got
/// without reading this back: the size, the frame rate range, the pixel format, which camera, and whether
/// the pair is rectified.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraFormat {
    /// The frame size in pixels, as the format declares it.
    pub width: u32,
    /// The frame height in pixels.
    pub height: u32,
    /// The shortest frame duration the format allows, in seconds - the fastest rate it runs at.
    pub minimum_frame_duration: f64,
    /// The longest frame duration, in seconds - the slowest rate.
    pub maximum_frame_duration: f64,
    /// The CoreVideo pixel format the buffers arrive in, such as \`'BGRA'\` or \`'420f'\`.
    pub pixel_format: u32,
    /// Which camera the format is for.
    pub camera_type: CameraType,
    /// Which side or sides the format covers.
    pub position: CameraPosition,
    /// How the pair is rectified.
    pub rectification: Rectification,
}

impl CameraFormat {
    /// Read a format's description, once, at start.
    ///
    /// None of these change while the provider runs, so they are copied here rather than asked for again
    /// on every query - and the size is taken as whole pixels because that is what `frame_size` is.
    ///
    /// # Safety
    ///
    /// `format` must be a live video format from the generated crate.
    pub(super) unsafe fn of(format: &ar_camera_video_format_t) -> Self {
        // SAFETY: the format is live, and every getter below reads only it.
        unsafe {
            let size = ar_camera_video_format_t::frame_size(format);
            Self {
                width: size.width as u32,
                height: size.height as u32,
                minimum_frame_duration: f64::from(
                    ar_camera_video_format_t::minimum_frame_duration(format),
                ),
                maximum_frame_duration: f64::from(
                    ar_camera_video_format_t::maximum_frame_duration(format),
                ),
                pixel_format: ar_camera_video_format_t::pixel_format(format),
                camera_type: type_of(ar_camera_video_format_t::camera_type(format)),
                position: position_of(ar_camera_video_format_t::camera_position(format)),
                rectification: rectification_of(format),
            }
        }
    }
}

/// The cameras a position names, as this backend's name for them.
///
/// Asked bit by bit rather than compared as a whole, because a format may name both sides at once while a
/// sample names exactly one.
pub(super) fn position_of(position: ar_camera_position_t) -> CameraPosition {
    let left = position.contains(ar_camera_position_t::left);
    let right = position.contains(ar_camera_position_t::right);
    match (left, right) {
        (true, false) => CameraPosition::Left,
        (false, true) => CameraPosition::Right,
        (true, true) => CameraPosition::Both,
        (false, false) => CameraPosition::Unknown,
    }
}

/// The camera type as this backend's name for it.
fn type_of(camera_type: ar_camera_type_t) -> CameraType {
    if camera_type == ar_camera_type_t::main {
        CameraType::Main
    } else {
        CameraType::Unknown
    }
}

/// A format's rectification, as this backend's name for it.
///
/// The getter is a visionOS 26 symbol, so the system is asked before it is called: an older system reports
/// `Unknown` rather than being handed a call it does not have.
///
/// # Safety
///
/// `format` must be a live video format from the generated crate.
unsafe fn rectification_of(format: &ar_camera_video_format_t) -> Rectification {
    if !objc2::available!(visionos = 26.0) {
        return Rectification::Unknown;
    }
    // SAFETY: the caller's contract is the format's, and the system was just asked whether the symbol is
    // there.
    let rectification = unsafe { ar_camera_video_format_t::camera_rectification_type(format) };
    if rectification == ar_camera_rectification_type_t::mono {
        Rectification::Mono
    } else if rectification == ar_camera_rectification_type_t::stereo_corrected {
        Rectification::StereoCorrected
    } else {
        Rectification::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_position_names_one_side_or_both() {
        assert_eq!(
            position_of(ar_camera_position_t::left),
            CameraPosition::Left
        );
        assert_eq!(
            position_of(ar_camera_position_t::right),
            CameraPosition::Right
        );
        assert_eq!(
            position_of(ar_camera_position_t::left | ar_camera_position_t::right),
            CameraPosition::Both
        );
        assert_eq!(
            position_of(ar_camera_position_t::empty()),
            CameraPosition::Unknown
        );
    }

    #[test]
    fn the_only_camera_type_the_c_api_names_is_main() {
        assert_eq!(type_of(ar_camera_type_t::main), CameraType::Main);
        assert_eq!(type_of(ar_camera_type_t(7)), CameraType::Unknown);
    }
}
