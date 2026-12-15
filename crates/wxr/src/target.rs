//! The picture at the end of the frame: its shape, and where it comes from.
//!
//! There is no image here. [`ImageMeta`] describes the images a session hands out, and the images
//! themselves are [`crate::Session::Image`] - an associated type, because the three platforms do not agree
//! on what one is, and pretending they do is what makes a core that only fits one of them.

/// How many pixels wide and tall.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Extent2d {
    /// The horizontal size in pixels.
    pub width: u32,
    /// The vertical size in pixels.
    pub height: u32,
}

impl Extent2d {
    /// Make an extent from its width and height in pixels.
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// How many pixels, as a count wide enough not to wrap: the widest extent by the tallest is still
    /// under `u64::MAX`, where the `u32` product this used to be wrapped at four gigapixels.
    pub fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }
}

/// What a colour channel is made of.
///
/// A short list on purpose: these are the formats a compositor is required to accept, and a runtime that
/// offers something outside it is a runtime to be told what it must offer rather than one to be
/// accommodated. `Unknown` exists so that a backend can report a format this core has not learned yet
/// without failing a frame over it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorFormat {
    /// Eight bits each, sRGB-encoded. What every compositor accepts.
    #[default]
    Rgba8Srgb,
    /// Eight bits each, linear. What a compositor that does its own encoding asks for.
    Rgba8Unorm,
    /// Eight bits each, sRGB-encoded, with blue first: the arrangement a compositor that follows the
    /// display's own channel order asks for. Apple's layers hand out BGRA, and a core that could not name it
    /// would have to call every one of them `Unknown`.
    Bgra8Srgb,
    /// Eight bits each, linear, blue first.
    Bgra8Unorm,
    /// Half floats, linear light with values above one. HDR, which is what a headset wants and a tone map
    /// is needed for.
    Rgba16Float,
    /// Ten bits each, packed. HDR at half the bandwidth.
    Rgb10a2Unorm,
    /// A format the core has no name for; the backend must not pretend it is another one.
    Unknown,
}

impl ColorFormat {
    /// Whether values may exceed one, which changes how the shading has to be written.
    pub fn is_hdr(self) -> bool {
        matches!(self, Self::Rgba16Float | Self::Rgb10a2Unorm)
    }
}

/// The shape of the images a session presents: the same for every image it hands out.
///
/// One format and one extent for all of them, because a compositor presents one thing - the two eyes differ
/// in where they are drawn, not in what they are drawn as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ImageMeta {
    /// The colour encoding every presented image uses.
    pub format: ColorFormat,
    /// The width and height of every presented image in pixels.
    pub extent: Extent2d,
    /// Array layers per image: two for a stereo session that puts an eye in a layer, one when the eyes are
    /// two viewports of the same image.
    pub layers: u32,
}

impl ImageMeta {
    /// Whether the eyes are the layers of one image rather than two images.
    pub fn is_layered(self) -> bool {
        self.layers > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_is_what_a_tone_map_is_for() {
        assert!(ColorFormat::Rgba16Float.is_hdr());
        assert!(ColorFormat::Rgb10a2Unorm.is_hdr());
        assert!(!ColorFormat::Rgba8Srgb.is_hdr());
    }

    #[test]
    fn two_layers_is_two_eyes_in_one_image() {
        let meta = ImageMeta {
            layers: 2,
            extent: Extent2d::new(2048, 2048),
            ..Default::default()
        };
        assert!(meta.is_layered());
        assert_eq!(meta.extent.pixels(), 2048 * 2048);
    }

    #[test]
    fn a_pixel_count_does_not_wrap() {
        // Two `u32`s multiply past `u32::MAX` long before the extent is too large to name, so the count is a
        // `u64`: a caller sizing a buffer from a wrapped count asks for a quarter of the memory it needs.
        let widest = Extent2d::new(u32::MAX, u32::MAX);
        assert_eq!(widest.pixels(), u64::from(u32::MAX) * u64::from(u32::MAX));
        assert_eq!(Extent2d::new(65_536, 65_536).pixels(), 4_294_967_296);
    }
}
