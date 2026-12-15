//! The pictures a session presents, beyond the one the world is drawn into.
//!
//! A session draws the world into images it is handed, and that is most of what XR is. What the platforms also
//! have - where they have it - is a way to hand the runtime a *picture* instead: a rectangle, a curved
//! rectangle, a sphere's worth, a cube, which the compositor places and warps for the optics itself. The app
//! draws it once rather than once per eye, and the compositor is free to show it on its own clock.
//!
//! WebXR calls these `XRCompositionLayer`s and OpenXR `XrCompositionLayer`s. The projection layer - the one the
//! world is drawn into - is one of them on both platforms, and it is deliberately *not* one of these: it is the
//! session's own, and the frame's views are what draw into it. What is left is the other shapes, and the shapes
//! are the vocabulary both platforms share. A session that has them says so with [`crate::Features::LAYER_QUAD`]
//! and its siblings, one bit per shape, because that is exactly how the platforms say it: OpenXR's quad is the
//! core specification and its cylinder, equirect and cube are extensions, and WebXR's are shapes an app asks a
//! session for by name.
//!
//! A picture is drawn once, and that is the other half of what makes a layer worth one: a compositor may keep
//! showing the picture it already has while the app is busy with something else, and it is the compositor that
//! decides when the picture is stale. [`crate::Session::layer_needs_redraw`] is that question, and
//! [`crate::Event::Redraw`] is the same news for an app that would rather be told - which is WebXR's
//! `needsRedraw` and `redraw`, and no small thing: a layer whose picture was lost and never redrawn is black.

use crate::frame::Viewport;
use crate::target::ImageMeta;

/// A shape a layer's picture can be, and the geometry of it.
///
/// The parameters are the ones both platforms agree on, under the names the platforms use: WebXR's
/// `XRQuadLayerInit` and OpenXR's `XrCompositionLayerQuad` want the same width and height in metres; a cylinder
/// wants a radius, the angle it opens through, and the aspect of what is drawn on it on both; an equirect wants
/// a radius and how far it opens horizontally and above and below the horizon. Sizes are metres and angles are
/// radians.
///
/// What is *not* here is how a layer meets the others: which one is on top, and which eyes see it. Those are
/// the compositor's rules on every platform that has layers, and a renderer that needs to know them is a
/// renderer drawing the composite itself - which is the thing a layer exists to avoid. Alpha is the exception,
/// because it belongs to the picture: [`LayerOptions`] is where the app says whether the compositor reads it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LayerShape {
    /// A flat rectangle, facing the space it was made in: a menu, a monitor, a video - anything that is a
    /// screen.
    Quad {
        /// The rectangle's horizontal size in metres.
        width: f32,
        /// The rectangle's vertical size in metres.
        height: f32,
    },
    /// A rectangle bent around a vertical cylinder, which is the same content at the distance an arm likes.
    Cylinder {
        /// The cylinder's radius in metres.
        radius: f32,
        /// How far the picture wraps around the cylinder, in radians.
        central_angle: f32,
        /// The picture's width divided by its height before it is wrapped.
        aspect: f32,
    },
    /// A sphere's worth of picture, which is what 360° content and a skybox are.
    ///
    /// Two vertical openings rather than one total: both platforms describe how far the picture reaches above
    /// and below the horizon, because a skybox that stops at the horizon and one that covers the zenith are
    /// different pictures that can have the same total height.
    Equirect {
        /// The sphere's radius in metres.
        radius: f32,
        /// The horizontal opening around the viewer in radians.
        central_horizontal: f32,
        /// The opening above the horizon in radians.
        upper_vertical: f32,
        /// The opening below the horizon in radians.
        lower_vertical: f32,
    },
    /// Six faces of a cube, in one image - a skybox the compositor can turn without resampling it.
    Cube,
}

impl LayerShape {
    /// What the shape is called, for a message and for a [`crate::Features`] bit to be about.
    pub fn name(self) -> &'static str {
        match self {
            Self::Quad { .. } => "quad",
            Self::Cylinder { .. } => "cylinder",
            Self::Equirect { .. } => "equirect",
            Self::Cube => "cube",
        }
    }
}

/// How a layer's picture meets what is already in the frame.
///
/// A layer is drawn *over* the world, and whether its alpha is part of what it draws is the app's answer
/// rather than the compositor's guess: WebXR's `XRCompositionLayer.blendTextureSourceAlpha` is exactly this
/// question, and OpenXR asks it with `XR_COMPOSITION_LAYER_BLEND_TEXTURE_SOURCE_ALPHA_BIT` on every
/// composition layer. Apple's CompositorServices has no app-made layers, so its backend has no layer to ask.
///
/// True is the default, and it is the safe answer: a panel drawn with a transparent background is transparent
/// only when the channel is read, and opaque content says the same thing with every alpha at one. False is a
/// promise about the picture - every texel is opaque - which lets a compositor skip the blend rather than
/// sample an alpha that is always one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayerOptions {
    /// Whether the compositor blends the picture with what is behind it using the picture's own alpha.
    ///
    /// The two platforms spell the flag differently and mean the same thing by it: `true` reads the alpha
    /// channel, `false` treats the picture as opaque.
    pub blend_texture_source_alpha: bool,
}

impl Default for LayerOptions {
    fn default() -> Self {
        Self {
            blend_texture_source_alpha: true,
        }
    }
}

/// A picture the compositor places, named rather than carried.
///
/// A handle and not the shape, the same way [`crate::ReferenceSpace`] is a name and not a transform: what a
/// caller holds is the runtime's name for the layer, and the geometry it asked for is the caller's own
/// business. There is a second reason the shape is not in here, and it is the same reason a space's kind is:
/// a layer is made asynchronously on every platform that has them, so what a caller has for a frame or two is
/// a name for something that is not there yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Layer {
    id: u32,
}

impl Layer {
    /// A layer a backend has handed out, named by whatever it uses to tell them apart.
    pub fn new(id: u32) -> Self {
        Self { id }
    }

    /// The backend's own name for it.
    pub fn id(self) -> u32 {
        self.id
    }
}

/// What a layer's picture is, and where in it the app draws.
///
/// The image itself is [`crate::Session::Image`], and it is the same kind of thing a frame's is: a compositor's
/// image is a compositor's image whether the app is drawing a world into it or a menu. What is beside it here is
/// everything else a render target needs to be built from it - and it comes back per frame, because on every
/// platform that has layers the runtime hands out the picture the compositor is about to read, not one the app
/// keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LayerImage {
    /// The format and extent of the image, which is what decides the render target's own.
    pub meta: ImageMeta,
    /// The part of the image that belongs to this layer. All of it on a platform that gives a layer its own
    /// texture, which every platform here does; a sub-rectangle on one that pools several layers into one.
    pub viewport: Viewport,
}

impl LayerImage {
    /// Whether the viewport is the whole image, which is the common case and the one a renderer can skip
    /// looking at.
    pub fn is_whole(self) -> bool {
        self.viewport.x == 0
            && self.viewport.y == 0
            && self.viewport.width == self.meta.extent.width
            && self.viewport.height == self.meta.extent.height
    }
}

/// How a layer's picture is arranged for the eyes, which is WebXR's `XRLayerLayout`.
///
/// `Mono` is one picture for both eyes, `Stereo` has the two and lets the runtime find them, and the two named
/// ones are the packings - side by side and over and under. `Default` is the runtime choosing.
///
/// Nothing takes one yet: [`crate::Session::layer`] makes a single-image, mono layer, so a stereo layout is a
/// request no backend here can honour. The type is here because it is one of the names this core shares with
/// another reading of the same specification - `wxr-conformance` compares the spellings - and the day a
/// projection layer arrives it is the argument that arrives with it. `XRLayerQuality` and `XRTextureType` are
/// not here at all: one is a hint about where sampling should go and the other says how many slices an image
/// has, and neither means anything to a call that takes one picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LayerLayout {
    /// Let the runtime choose how the eye images are arranged.
    #[default]
    Default,
    /// One picture shared by both eyes.
    Mono,
    /// Separate pictures for the two eyes, in the runtime's preferred arrangement.
    Stereo,
    /// The left and right eye images packed side by side.
    StereoLeftRight,
    /// The left and right eye images packed one above the other.
    StereoTopBottom,
}

/// A way for an app to lend a layer its own GPU resource, which is WebXR's three bindings in one word.
///
/// WebXR has `XRWebGLBinding`, `XRGPUBinding` and `XRMediaBinding` because it has three APIs to bind from -
/// WebGL, WebGPU and a media element - and they are the same thing said three ways: a layer whose image is not
/// the session's but the app's, handed over *at the binding*. This core draws with `wgpu` on all three
/// platforms, so it has one word for it; a backend that cannot take an app's resource answers
/// [`crate::Error::Unsupported`] where it would hand one back.
///
/// A handle and not the resource, like every other name in the core: what a caller holds is the binding, and
/// the sub-images [`SubImage`] come back from it per view.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct Binding {
    id: u32,
}

impl Binding {
    /// A binding a backend has handed out, named by whatever it uses to tell them apart.
    pub fn new(id: u32) -> Self {
        Self { id }
    }

    /// The backend's own name for it.
    pub fn id(self) -> u32 {
        self.id
    }
}

/// One eye's worth of a layer's image, which is WebXR's `XRSubImage`.
///
/// A layer's texture is one image for both eyes, a packed pair, or an array with a slice per eye - the
/// `LayerLayout` says which - and what tells those apart, and what a renderer needs to draw into the right
/// part of it, is this: the size of the colour and depth textures, the viewport within them, and which slice
/// of an array it is. WebXR hands back one of these per view from a binding, and every other platform has the
/// same idea under its own name, which is why it is in the core while the binding that produces it is not.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SubImage {
    /// The size of the colour texture, in texels.
    pub color_size: glam::UVec2,
    /// The size of the depth-stencil texture, in texels, where the layer has one.
    pub depth_size: Option<glam::UVec2>,
    /// The part of the texture this eye draws into.
    pub viewport: Viewport,
    /// Which slice of a texture array this eye is, for a layer whose image is one array with a slice per eye.
    pub array_index: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_is_its_name() {
        // A layer is the runtime's name for one picture, so two handles with the same id are the same layer -
        // and a backend hands out ids that are unique across every shape rather than unique within one.
        assert_eq!(Layer::new(7), Layer::new(7));
        assert_ne!(Layer::new(7), Layer::new(8));
    }

    #[test]
    fn a_shape_is_named_the_way_the_platforms_name_it() {
        assert_eq!(LayerShape::Cube.name(), "cube");
        assert_eq!(
            LayerShape::Cylinder {
                radius: 2.0,
                central_angle: 1.0,
                aspect: 1.5,
            }
            .name(),
            "cylinder"
        );
    }

    #[test]
    fn a_layer_reads_its_alpha_unless_it_says_otherwise() {
        // The default is the behaviour both backends had before the option existed, and the safe one for a
        // picture whose alpha the app bothered to write: an opaque layer is the case that has to ask.
        assert!(LayerOptions::default().blend_texture_source_alpha);
        let opaque = LayerOptions {
            blend_texture_source_alpha: false,
        };
        assert_ne!(opaque, LayerOptions::default());
    }

    #[test]
    fn a_layer_image_knows_when_it_is_the_whole_image() {
        let meta = ImageMeta {
            extent: crate::Extent2d::new(1024, 768),
            ..Default::default()
        };
        let whole = LayerImage {
            meta,
            viewport: Viewport {
                x: 0,
                y: 0,
                width: 1024,
                height: 768,
            },
        };
        assert!(whole.is_whole());
        // One pixel short is not the whole image, and a viewport that starts inside it is not either.
        assert!(
            !LayerImage {
                viewport: Viewport {
                    width: 1023,
                    ..whole.viewport
                },
                ..whole
            }
            .is_whole()
        );
        assert!(
            !LayerImage {
                viewport: Viewport {
                    x: 1,
                    ..whole.viewport
                },
                ..whole
            }
            .is_whole()
        );
    }
}
