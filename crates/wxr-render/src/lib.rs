//! The renderer: what happens between a session's frame and a picture.
//!
//! It sits under every backend and knows about none of them. What it is given is a [`wxr::Frame`] - poses,
//! fields of view and which image each eye goes in - and a device it did not make. What it needs from a
//! backend is the one thing a backend knows and it cannot: how *this* platform's images become wgpu
//! textures. That is [`Import`], and it is implemented by the backend, next to the images it names.
//!
//! This is the shape the core's [`wxr::Session::Image`] was built for. The renderer is generic over it, the
//! core never looks inside it, and the two meet in an `impl` that lives in the backend - which is the only
//! place that can name both a `VkImage` and a `wgpu::Texture` without either crate depending on the other.

#![warn(missing_docs)]

mod import;
mod layer;
pub use import::{Import, RateMap};
pub mod projection;
pub mod scene;

pub use projection::{
    Depth, angles, angles_from_tangents, forward, from_gl, perspective, pose_from_transform,
    pose_from_view, view,
};

use wxr::ImageMeta;

/// A core colour format as wgpu's.
///
/// `None` for a format this renderer has not learned: an image it cannot draw into is a frame it does not
/// draw, which is better than one drawn in the wrong colour space. It lives here and not in a backend
/// because every backend needs the same answer and two copies of it would be two answers.
pub fn texture_format(format: wxr::ColorFormat) -> Option<wgpu::TextureFormat> {
    match format {
        wxr::ColorFormat::Rgba8Srgb => Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        wxr::ColorFormat::Rgba8Unorm => Some(wgpu::TextureFormat::Rgba8Unorm),
        wxr::ColorFormat::Bgra8Srgb => Some(wgpu::TextureFormat::Bgra8UnormSrgb),
        wxr::ColorFormat::Bgra8Unorm => Some(wgpu::TextureFormat::Bgra8Unorm),
        wxr::ColorFormat::Rgba16Float => Some(wgpu::TextureFormat::Rgba16Float),
        wxr::ColorFormat::Rgb10a2Unorm => Some(wgpu::TextureFormat::Rgb10a2Unorm),
        wxr::ColorFormat::Unknown => None,
    }
}

/// The depth format every pass in this renderer uses.
///
/// One format and not a choice: `Depth32Float` is what every compositor this workspace draws into can take -
/// visionOS's asks for it by name - and a depth buffer swapped per platform is one no pass can be written
/// against.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// What a depth buffer does for a projection convention.
///
/// The two fields are one decision and have to agree: a reverse projection puts the near plane at one and the
/// far at zero, so nearer is *greater* and an empty buffer is zero. Getting one right and the other wrong is a
/// picture where everything hides behind everything, or nothing does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DepthState {
    /// The comparison a fragment's depth must pass to replace what is already in the buffer.
    pub compare: wgpu::CompareFunction,
    /// The value every depth texel starts with before the scene draws, matching the projection convention.
    pub clear: f32,
}

/// The depth state a projection convention needs.
pub fn depth_state(depth: Depth) -> DepthState {
    match depth {
        Depth::Reverse => DepthState {
            compare: wgpu::CompareFunction::Greater,
            clear: 0.0,
        },
        Depth::ZeroToOne | Depth::MinusOneToOne => DepthState {
            compare: wgpu::CompareFunction::Less,
            clear: 1.0,
        },
    }
}

/// Whether a viewport is a non-empty rectangle inside an image of this extent.
///
/// A viewport is a pass's one rectangle, so a zero width, a zero height, or a right or bottom edge past the
/// image is a pass wgpu refuses rather than a blank picture. A session that reports one is malformed; the
/// renderer's answer is to leave that view or layer out, the same way it treats an image it cannot wrap.
fn viewport_fits(viewport: wxr::Viewport, extent: wxr::Extent2d) -> bool {
    viewport.width > 0
        && viewport.height > 0
        && u64::from(viewport.x) + u64::from(viewport.width) <= u64::from(extent.width)
        && u64::from(viewport.y) + u64::from(viewport.height) <= u64::from(extent.height)
}

/// Which array slice of a room measured once per eye belongs to an eye.
///
/// OpenXR's environment depth is an array of two and the extension orders its views left then right, which is
/// the order the frame's views come in. A buffer that is one picture has a single slice, and every eye reads
/// it: the clamp is what keeps a session that hands back one layer from naming a slice that does not exist.
fn eye_layer(eye: wxr::Eye, layers: u32) -> u32 {
    let eye = match eye {
        wxr::Eye::Right => 1,
        wxr::Eye::Mono | wxr::Eye::Left => 0,
    };
    eye.min(layers.saturating_sub(1))
}

/// What a renderer draws, for one eye.
///
/// The renderer's part is the half that is the same for every picture - the attachments, the depth buffer,
/// and the room's occlusion - and what is *in* a picture is the app's: geometry, materials, lighting, and how
/// many draws that takes are none of this crate's business, because an XR core over wgpu does not know what
/// an app wants to show. This trait is the seam the two meet at, and it is the only thing a renderer needs
/// from a scene.
///
/// [`scene::Scene`] is one implementation, and it is a fixture rather than the renderer: the two triangles
/// exist to exercise the projection and the depth buffer - a picture whose projection is only ever tested and
/// never used is a projection no one has verified - and an app writes its own.
///
/// The room's occlusion is passed through rather than resolved here, because it belongs to the view and the
/// frame owns it: a scene that hides behind real furniture needs the texture and what its values mean, and a
/// scene with no use for it ignores the argument.
pub trait Draw {
    /// Draw the scene for one eye, into the pass the renderer made for it.
    ///
    /// `occlusion` is the session's measurement of the real world for this view, when it made one: the
    /// texture to test fragments against and what one of its values is worth. `None` is a session that
    /// measured nothing - the WebXR mock, a device with no room sensing - and then a scene draws everything.
    fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wxr::View,
        occlusion: Option<&(wgpu::Texture, scene::Occlusion)>,
        pass: &mut wgpu::RenderPass<'_>,
    );
}

/// A private depth buffer and the shape it was made for.
///
/// The shape is kept because the image it has to match can change under it: a browser resizes its canvas,
/// and a session that reports a new extent is still one image. A buffer from the old shape is not a stale
/// picture, it is an attachment a pass is refused for.
struct OwnDepth {
    texture: wgpu::Texture,
    extent: wxr::Extent2d,
    layers: u32,
}

/// Draws a frame into whatever the session says the picture goes into.
pub struct Renderer {
    /// The colour every eye starts as. A scene draws on top of it.
    clear: wgpu::Color,
    /// What to draw, if anything. A renderer with no scene clears, which is what a frame loop wants to be
    /// able to do while the thing being drawn is still being written.
    scene: Option<Box<dyn Draw>>,
    /// One private depth buffer per image, made on first use - the same shape as the image it tests against,
    /// and what a session with no depth of its own gets. Remade when that image changes shape.
    depth_textures: Vec<Option<OwnDepth>>,
    /// The compositor's depth for the view being drawn, kept only as long as the view is: a compositor's depth
    /// belongs to the frame it came with, like its colour does.
    target_depth: Option<wgpu::Texture>,
    /// The convention the target insists on, which decides how the depth buffer compares and what an empty
    /// one is worth.
    depth: Depth,
}

impl Renderer {
    /// Make a renderer that clears every eye to `clear` and has no scene yet.
    ///
    /// The projection uses [`Depth::default`]. Use [`Renderer::with`] or [`Renderer::with_scene`] when the
    /// target needs a different convention, or when there is already something to draw.
    pub fn new(clear: [f64; 4]) -> Self {
        Self {
            clear: wgpu::Color {
                r: clear[0],
                g: clear[1],
                b: clear[2],
                a: clear[3],
            },
            scene: None,
            depth_textures: Vec::new(),
            target_depth: None,
            depth: Depth::default(),
        }
    }

    /// A renderer that draws the built-in fixture: two triangles, with each eye's own projection and place.
    ///
    /// `depth` is the convention the target insists on - [`Depth::ZeroToOne`] everywhere but visionOS, whose
    /// compositor drawables are reverse-Z. It is an argument rather than a default because drawing into one
    /// with the wrong convention is a wrong picture rather than a compilation error.
    ///
    /// This is a convenience for an app that wants *something* on screen before it has a scene of its own -
    /// the tests, the backend examples, the visionOS app. A real app builds its own [`Draw`] and hands it to
    /// [`Renderer::with`].
    pub fn with_scene(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        clear: [f64; 4],
        depth: Depth,
    ) -> Self {
        Self {
            scene: Some(Box::new(scene::Scene::new(device, format, depth))),
            depth,
            ..Self::new(clear)
        }
    }

    /// A renderer that draws what it is handed, which is how an app brings its own scene.
    ///
    /// The scene is boxed rather than a type parameter because the renderer is made once and lives for the
    /// session, and a game's scene is not a compile-time fact of the renderer that draws it. `depth` is the
    /// same convention [`with_scene`](Renderer::with_scene) takes, for the same reason.
    pub fn with(clear: [f64; 4], depth: Depth, scene: impl Draw + 'static) -> Self {
        Self {
            scene: Some(Box::new(scene)),
            depth,
            ..Self::new(clear)
        }
    }

    /// Draw one frame into every eye, and hand it back for the compositor.
    ///
    /// The session is taken mutably because presenting is part of drawing: a frame that is drawn and not
    /// presented is a frame the headset never sees, and leaving the two to be called separately is leaving
    /// them to be called out of order. A frame that is not `FrameState::Render` returns zero and is not
    /// ended here: the backend closes a wait frame itself, so the caller must not submit it a second time.
    pub fn draw<S, I>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        session: &mut S,
        importer: &I,
        frame: &mut wxr::Frame,
    ) -> Result<usize, wxr::Error>
    where
        S: wxr::Session,
        I: Import<Image = S::Image, EnvironmentDepth = S::EnvironmentDepth>,
    {
        // The compositor's depth is the frame's, and the last frame's is already over - including on a frame
        // that will not draw at all. Dropping it here is what keeps a compositor's buffer from being held by a
        // renderer that is waiting for the next picture.
        self.target_depth = None;
        if !frame.is_render() {
            return Ok(0);
        }
        let meta = session.images();
        // An image with no pixels or no layers is no place to draw, and an importer told to wrap one makes a
        // texture wgpu refuses. A frame is still a frame to hand back: there is simply nothing in it.
        if meta.extent.width == 0 || meta.extent.height == 0 || meta.layers == 0 {
            session.end(frame)?;
            return Ok(0);
        }
        self.depth_textures
            .resize_with(session.image_count(), || None);
        let clear_depth = depth_state(self.depth).clear;

        // One encoder per frame, not one per eye: each pass still has its own clear, viewport and depth
        // attachment, but the two eyes are one submission to the compositor's queue.
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("wxr frame"),
        });
        let mut drawn = 0;
        for (index, view) in frame.views().iter().enumerate() {
            // A session whose images differ in size - a quad-views frame, whose four images are four
            // rectangles - answers each image's own meta; one whose images share a shape answers the
            // frame's, and the fallback is the frame's meta for the images the session will not describe
            // individually. The view is drawn at the size its image is, not at the size the frame says.
            let view_meta = session.image_meta(view.image).unwrap_or(meta);
            // A viewport with no pixels, or one that reaches outside the image, is no place to draw:
            // `set_viewport` refuses both as a validation error rather than a blank picture. Leave the view
            // out, the way a session that could not place it does.
            if !viewport_fits(view.viewport, view_meta.extent) {
                continue;
            }
            // An array layer past the image's own is not a view of it: a session that says so is malformed,
            // and a colour view of the layer would be a validation error rather than a picture.
            if view.layer >= view_meta.layers {
                continue;
            }
            // The room's depth, if this session measured any: imported and let go of in one breath, because the
            // buffer belongs to the frame and the session cannot be asked for anything else while a reference
            // into it is held.
            let occlusion = session.environment_depth(index).and_then(|(depth, info)| {
                let texture = importer.environment_depth(device, info, depth)?;
                // A room measured once per eye is an array, and this eye is one slice of a depth map that has
                // one picture per eye. A buffer that is one picture has a single slice, and the clamp in
                // `eye_layer` leaves the left eye's zero alone.
                let layer = eye_layer(view.eye, texture.size().depth_or_array_layers);
                Some((texture, scene::Occlusion::from(info).at_layer(layer)))
            });
            let Some(image) = session.image(view.image) else {
                continue;
            };
            // Wrapped here, per view, per frame: the session's handle for *this* frame is the only one that
            // can be drawn into, and a cache would make the first frame's textures outlive their frame.
            let Some(texture) = importer.texture(device, view_meta, image) else {
                continue;
            };
            // One layer per eye, which is what the viewport is expressed in.
            let layer = texture.create_view(&wgpu::TextureViewDescriptor {
                base_array_layer: view.layer,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let Some(depth) = self.depth_for(device, importer, view_meta, view.image, image) else {
                continue;
            };
            // A one-layer measurement is the view's own; a layered one is indexed by the view.
            let depth_layer = depth.create_view(&wgpu::TextureViewDescriptor {
                base_array_layer: view.layer.min(depth.size().depth_or_array_layers - 1),
                array_layer_count: Some(1),
                ..Default::default()
            });

            // The colour, the depth, and nothing else: what a scene *is* belongs to whatever is being drawn,
            // and this crate's job is the part that is the same for all of them - the attachments, and what
            // an empty buffer is worth in the convention this target insists on.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("wxr eye"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &layer,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_layer,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_depth),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                // A frame that is one view per pass has nothing to multi-view, and the field is here so that a
                // renderer that does can say so.
                ..Default::default()
            });
            // Where in the layer this eye goes. It is the whole layer on the backends that give an eye an
            // array layer of its own, which is all of them today - but the core's `View` says a viewport is a
            // sub-rectangle, a runtime that pools two eyes into one texture gives one, and a pass that drew
            // across the whole layer would put the second eye on top of the first.
            pass.set_viewport(
                view.viewport.x as f32,
                view.viewport.y as f32,
                view.viewport.width as f32,
                view.viewport.height as f32,
                0.0,
                1.0,
            );
            if let Some(scene) = &self.scene {
                scene.draw(device, queue, view, occlusion.as_ref(), &mut pass);
            }
            drop(pass);
            drawn += 1;
        }
        if drawn > 0 {
            queue.submit(Some(encoder.finish()));
        }

        // The last view is over too, and its depth buffer belongs to the frame that `end` is about to hand
        // back. Letting it go here means a session that is waiting for a slow compositor is not also holding
        // the previous frame's depth - which is the whole reason the field is per view rather than per renderer.
        self.target_depth = None;
        session.end(frame)?;
        Ok(drawn)
    }

    /// The depth buffer for this view: the compositor's if the session's image carries one this renderer can
    /// draw into, and a private one otherwise.
    ///
    /// The format is what decides it, and the check is not a formality: a pipeline declares the depth format it
    /// was built for, and a pass has to attach one of that format - so a compositor handing over another one is
    /// a validation error rather than a frame. Falling back to a private buffer keeps the frame and loses only
    /// the reprojection, which is the right way round.
    fn depth_for<I: Import>(
        &mut self,
        device: &wgpu::Device,
        importer: &I,
        meta: ImageMeta,
        index: usize,
        image: &I::Image,
    ) -> Option<&wgpu::Texture> {
        // The previous view's target depth is not this view's, even in the same frame: each is a separate
        // attachment for a separate pass, and only the one being returned has to outlive the call.
        self.target_depth = None;
        if let Some(target) = importer.target_depth(device, meta, image) {
            if target.format() == DEPTH_FORMAT {
                self.target_depth = Some(target);
                return self.target_depth.as_ref();
            }
            log::warn!(
                "wxr-render: the compositor's depth is {:?} and the pipeline was built for \
                 {DEPTH_FORMAT:?}; drawing into a private one, which loses the reprojection and not \
                 the frame",
                target.format()
            );
        }
        self.private_depth(device, meta, index)
    }

    /// The renderer's own depth buffer for an image, made once per shape: the same extent and the same layers
    /// as the colour image, so that a view's array layer means the same thing in both.
    fn private_depth(
        &mut self,
        device: &wgpu::Device,
        meta: wxr::ImageMeta,
        index: usize,
    ) -> Option<&wgpu::Texture> {
        let layers = meta.layers.max(1);
        let same_shape = self
            .depth_textures
            .get(index)
            .and_then(Option::as_ref)
            .is_some_and(|own| own.extent == meta.extent && own.layers == layers);
        if !same_shape {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("wxr depth"),
                size: wgpu::Extent3d {
                    width: meta.extent.width,
                    height: meta.extent.height,
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            *self.depth_textures.get_mut(index)? = Some(OwnDepth {
                texture,
                extent: meta.extent,
                layers,
            });
        }
        self.depth_textures[index].as_ref().map(|own| &own.texture)
    }
}

#[cfg(test)]
mod tests;
