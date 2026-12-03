//! The compositor's half of the Apple backend: the layer, the frames, and the two eyes.
//!
//! `cp_layer_renderer_query_next_frame` hands out a frame, the frame hands out a drawable, the drawable
//! hands out one colour texture per image and one view per eye, and the view says where that eye is
//! (`cp_view_get_transform`), how it opens (`cp_drawable_compute_projection`) and which part of which texture
//! it goes in (the texture map). That is the whole of the frame loop, and every part of it is C - which is the
//! correction this module is built on: the eye transforms are not a Swift property that needs a shim, they
//! are [`crate::sys::cp_view_get_transform`], and the C API has been there all along.
//!
//! The two things the compositor does not answer are outside it, and both are in the crate:
//!
//! * **Where that is in the world.** Device space is the wearer's head, so a pose in it is a scene that
//!   follows them. [`crate::arkit`] is ARKit's session in C, and it is what makes [`wxr::SpaceKind::Local`]
//!   an answer rather than a refusal - and what fills [`wxr::Session::inputs`], because on this platform a
//!   hand is the input.
//! * **When the picture appears.** `cp_drawable_encode_present` has to be encoded into a command buffer and
//!   committed, and the command buffer the renderer drew with is wgpu's, made and committed inside
//!   `Queue::submit` where no backend can reach it. So the present gets a command buffer of its own on the
//!   same queue - Metal runs command buffers on one queue in commit order, so it sequences behind the frame
//!   that was drawn, which is all the compositor needs. `present` is that call.

use std::time::Duration;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_compositor_services::{
    cp_axis_direction_convention, cp_drawable, cp_drawable_array, cp_drawable_t,
    cp_drawable_target, cp_frame, cp_frame_t, cp_frame_timing,
    cp_layer_renderer_configuration_get_color_format, cp_layer_renderer_get_configuration,
    cp_layer_renderer_get_state, cp_layer_renderer_query_next_frame,
    cp_layer_renderer_set_minimum_frame_repeat_count, cp_layer_renderer_set_render_quality,
    cp_layer_renderer_state, cp_layer_renderer_t, cp_time, cp_view, cp_view_texture_map,
};
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLPixelFormat, MTLRasterizationRateMap,
    MTLTexture,
};

use wxr::glam::Mat4;

use crate::arkit::ArKit;
use crate::gamecontroller::GameControllers;
use crate::sys;

/// The layer renderer, which is everything a session is made from.
///
/// The layer is made by the app, in Swift: an immersive space presented with `CompositorLayer` hands the
/// renderer to a closure, and the closure is where Rust is entered. That is three lines of Swift that
/// belong to the app rather than a shim this backend needs - there is nothing to translate in them.
pub struct AppleBackend {
    renderer: Retained<cp_layer_renderer_t>,
}

impl AppleBackend {
    pub fn new(renderer: Retained<cp_layer_renderer_t>) -> Self {
        Self { renderer }
    }

    /// The Metal device the layer draws with, which is the device wgpu must be given.
    ///
    /// This is the core's device story from the other side, and it is worth naming: the renderer is supposed
    /// to make the device and tell the session, but on visionOS the compositor owns the device, because the
    /// textures it hands out belong to one. So the app takes this and makes wgpu adopt it, and what the
    /// renderer hands to [`connect`](wxr::Backend::connect) is the queue it draws on - which the session
    /// needs, because presenting is committing a command buffer on that same queue.
    ///
    /// Handing it to wgpu is a step this crate cannot take for the app, and what is known about it is worth
    /// writing down rather than leaving to be rediscovered. wgpu's Metal backend enumerates devices with
    /// `MTLCopyAllDevices`, so on a device with one - which visionOS is - an ordinary `request_adapter` lands
    /// on this same device and nothing needs adopting. A caller that wants to be certain has
    /// `wgpu-hal`'s `metal::Adapter::new(&device)`, which is public, and then
    /// `Instance::create_adapter_from_hal` - which needs a whole `ExposedAdapter`, and the function that
    /// builds one properly (`AdapterShared::expose`) is private, so its `AdapterInfo` has to be assembled by
    /// hand. That field is for reporting; the device is the part that matters, and it is the one being handed
    /// over here.
    pub fn device(&self) -> Retained<ProtocolObject<dyn MTLDevice>> {
        // SAFETY: the layer renderer is live and this crate holds a reference to it.
        unsafe { objc2_compositor_services::cp_layer_renderer_get_device(&self.renderer) }
    }
}

impl wxr::Backend for AppleBackend {
    /// The renderer's queue. See [`AppleBackend::device`] for why it is not a device.
    type Device = wgpu::Queue;
    type Session = AppleSession;

    /// The immersive space's style is the app's choice in its own language, and `set_blend` is how it reaches
    /// this session afterwards - so there is no mode to ask for here either.
    fn connect(
        &self,
        queue: wgpu::Queue,
        _mode: wxr::SessionMode,
    ) -> Result<AppleSession, wxr::Error> {
        Ok(AppleSession::new(self.renderer.clone(), queue))
    }
}

/// One of the frame's images: the colour texture, and the depth buffer the compositor gave with it.
///
/// They are one thing here because the compositor hands them over as one - both come from the drawable, per
/// texture index - and because that is what lets an importer answer for both. The depth is the drawable's own,
/// not one this renderer made, which is the entire difference between submitting depth and keeping it.
pub struct FrameImage {
    pub color: Retained<ProtocolObject<dyn MTLTexture>>,
    pub depth: Retained<ProtocolObject<dyn MTLTexture>>,
    /// How densely this image is to be drawn, when the layer was configured to foveate: the compositor works
    /// the distribution out from where the wearer is looking, and the app is never told the gaze because it
    /// does not need it. Setting it on a pass is the renderer's - see [`wxr_render::Import::target_rate_map`].
    pub rate_map: Option<Retained<ProtocolObject<dyn MTLRasterizationRateMap>>>,
}

/// A live session, with a compositor presenting what the renderer draws.
pub struct AppleSession {
    renderer: Retained<cp_layer_renderer_t>,
    /// The queue the renderer draws on, which is the compositor's device's queue and the one the present is
    /// committed on.
    queue: wgpu::Queue,
    /// The frame the layer handed out and the drawable in it, for as long as they last. Both are the
    /// layer's and are given back in `end`.
    frame: cp_frame_t,
    drawable: cp_drawable_t,
    /// Whether the open frame's update window has been closed, which `views` does and `end` has to if the
    /// caller never asked for views. Submitting with it still open is the one ordering the compositor's
    /// header says a client must not take.
    updated: bool,
    /// The frame's images, retained while the frame is in flight: the drawable's own references are not ours
    /// to keep, and the renderer wraps these between `begin` and `end`.
    textures: Vec<FrameImage>,
    /// This frame's eyes as the drawable described them, read once inside the update window. Kept because the
    /// window is closed by the first `views`, and a second one has to answer without touching the drawable.
    eyes: Vec<frame::EyeView>,
    /// The near and far planes the app draws with, which the compositor is told each frame so that it can
    /// reproject with the depth buffer. `None` until an app says - see `set_depth_range`.
    depth_range: Option<wxr::DepthRange>,
    /// The pair the last drawable was actually using, read back after the app's was applied - which is the
    /// layer configuration's own until an app sets one. `None` before the first frame.
    depth_in_force: Option<wxr::DepthRange>,
    /// What the display shows behind the picture, told by the app rather than by the compositor - see
    /// `set_blend`.
    blend: wxr::Blend,
    /// ARKit, when it came up. `None` means every pose is relative to the wearer's head and there are no
    /// hands.
    arkit: Option<ArKit>,
    /// The controllers and styli GameController knows about. A different framework from ARKit and the only
    /// place this platform's haptics are, which is why it is here rather than inside [`ArKit`].
    controllers: GameControllers,
    /// The colour format the layer was configured with.
    ///
    /// Kept because it is answerable before there is a frame, which is what lets a caller make its renderer in
    /// advance instead of in the middle of its first one. A drawable's own texture still wins when there is
    /// one: it is what will actually be drawn into.
    configured: wxr::ColorFormat,
    /// Where the device is in the world at this frame's presentation time, when ARKit answered. The frame's
    /// views are built from it, and it is what was handed to the compositor to reproject against.
    origin: Option<Mat4>,
    /// Whether [`AppleSession::origin`]'s place is inferred rather than measured, as ARKit's device anchor
    /// said this frame. [`wxr::Frame::emulated_position`] is the core's name for it; a frame with no origin -
    /// no tracking yet, or no ARKit - leaves it false rather than inventing a guess ARKit did not report.
    emulated: bool,
    predicted: Duration,
    /// The Mach absolute time this frame's ARKit anchors are predicted for, from
    /// `cp_frame_timing_get_trackable_anchor_time`: the compositor's own answer to which time a trackable
    /// anchor is asked about, and a different time from the presentation one. `None` between frames.
    anchor_time: Option<f64>,
    /// What `poll` reported last, on both axes, so that a state the layer is simply still in is not news
    /// twice.
    reported: (wxr::State, wxr::Visibility),
    /// Whether the final `Lost` has been said. An invalidated layer is over for good, and the event is the
    /// same one the other two backends give a session the runtime has taken away.
    lost: bool,
    /// Whether the app asked the session to stop, which is `request_exit`: ARKit's providers are stopped and
    /// the session reads as `Ended` from then on. The layer is the app's to end, not this backend's.
    stopped: bool,
    /// Where each space sits inside the one it was made from, and the kind it was made as, oldest first: a
    /// space at a place in the room is this much transform, and an offset of an offset has to add up. The
    /// kind is kept beside it so that a handle whose public kind was changed is not a handle this session
    /// handed out.
    spaces: Vec<(wxr::SpaceKind, wxr::Pose)>,
    /// Whether `light_probe` handed out a probe. This session has one estimate for the whole room, so the
    /// handle is always zero - but a zero the caller made up is not a handle, and `light` cannot tell the two
    /// apart without this.
    light_probe: bool,
    /// How many hands were there the last frame, so that the set of inputs changing is news once.
    hands_seen: usize,
    /// Whether the set of inputs changed since the last poll, waiting to be said.
    inputs_changed: bool,
    /// The hit-test sources an app has asked for: each a space and the ray it casts, or the space's aim.
    hits: hits::Hits,
}

impl AppleSession {
    fn new(renderer: Retained<cp_layer_renderer_t>, queue: wgpu::Queue) -> Self {
        // SAFETY: the layer renderer is live, and the configuration is Apple's to hand out - it is the one the
        // app asked for when it made the immersive space.
        let configured = unsafe {
            color_format(cp_layer_renderer_configuration_get_color_format(
                &cp_layer_renderer_get_configuration(&renderer),
            ))
        };
        Self {
            renderer,
            queue,
            frame: std::ptr::null_mut(),
            drawable: std::ptr::null_mut(),
            updated: false,
            textures: Vec::new(),
            eyes: Vec::new(),
            depth_range: None,
            depth_in_force: None,
            blend: wxr::Blend::Opaque,
            // Tracking that will not start is a head-locked scene, not a session that failed.
            arkit: ArKit::new(),
            controllers: GameControllers::new(),
            configured,
            origin: None,
            emulated: false,
            predicted: Duration::ZERO,
            anchor_time: None,
            reported: (wxr::State::Ready, wxr::Visibility::Hidden),
            lost: false,
            stopped: false,
            spaces: Vec::new(),
            light_probe: false,
            hands_seen: 0,
            inputs_changed: false,
            hits: hits::Hits::default(),
        }
    }

    /// Tell the session what the display is showing behind the picture.
    ///
    /// The compositor does not say: whether the space mixes with the room is the app's choice of immersion
    /// style, made in Swift, and nothing in the C surface reports it back. So the app that chose says, and the
    /// default until it does is opaque - a fully immersive space, which is what a `CompositorLayer` is unless
    /// somebody asked for otherwise.
    pub fn set_blend(&mut self, blend: wxr::Blend) {
        self.blend = blend;
    }

    /// Stop the session, which is ARKit's `ar_session_stop`: the app is finished, and data providers that keep
    /// the camera and the sensors running until the process exits are providers nobody asked for. The
    /// compositor's layer is not this backend's to invalidate - the app ends its own immersive space - but an
    /// ended session is one whose frame loop stops.
    pub(super) fn request_exit_impl(&mut self) -> Result<(), wxr::Error> {
        if !self.stopped {
            self.stopped = true;
            if let Some(arkit) = self.arkit.as_mut() {
                arkit.stop();
            }
        }
        Ok(())
    }

    /// Whether ARKit gave this session a world to put things in, as opposed to one that follows the wearer.
    pub fn is_world_tracked(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::is_world_tracked)
    }

    /// The depth convention a pass drawn into this session's images has to use.
    ///
    /// Reverse-Z, because that is the only depth a `CompositorServices` drawable accepts - it is what the
    /// compositor reprojects against and what its own `cp_drawable_compute_projection` produces. It is asked
    /// of the session rather than written into the app because the platform is what knows it, which is the
    /// same reason everything else here is a backend.
    pub fn depth(&self) -> wxr_render::Depth {
        wxr_render::Depth::Reverse
    }

    /// The device's pose in the space the caller asked for, which is what a view is built from.
    ///
    /// ARKit's origin is the `Local` space and device space is identity otherwise, and a space made by
    /// `offset_space` is that one seen from a pose inside it - so this is where an offset becomes a transform,
    /// and there is exactly one place it has to be right. `Local` is the world, not the head: the device's
    /// pose in it is the device's world pose, which cancels the device's place in an eye's own transform.
    fn device_in_space(&self, space: wxr::ReferenceSpace) -> Mat4 {
        let base = match (space.kind, self.origin) {
            (wxr::SpaceKind::Local, Some(origin)) => origin,
            _ => Mat4::IDENTITY,
        };
        let offset = self
            .spaces
            .get(space.id() as usize)
            .map(|(_, inside)| *inside)
            .unwrap_or_default();
        Mat4::from(offset.transform()).inverse() * base
    }

    /// Whether this session handed out `space`, which is the id being one of ours and the public kind still
    /// the one it was made as. A handle from another session - or one whose kind a caller changed - is not a
    /// space this session can answer for, and every entry point that takes one says so rather than treating
    /// it as the identity.
    fn has_space(&self, space: wxr::ReferenceSpace) -> bool {
        spaces::has(&self.spaces, space)
    }

    /// `space` seen from ARKit's world, which is where a plane, a mesh, a hand and an anchor are reported.
    fn space_from_world(&self, space: wxr::ReferenceSpace) -> Mat4 {
        spaces::space_from_world(self.device_in_space(space), self.origin)
    }

    /// ARKit's world seen from `space`, which is where an anchor asked for in it has to go.
    fn world_from_space(&self, space: wxr::ReferenceSpace) -> Mat4 {
        spaces::world_from_space(self.device_in_space(space), self.origin)
    }

    /// Where one space is seen from another, composed from the two transforms that make each.
    ///
    /// ARKit's world is the pivot: `space` in `base` is `base` seen from the world composed with the world seen
    /// from `space`. There is no runtime call to ask and no speed to report - a `CompositorServices` frame is
    /// drawn when the app draws it - so the motion is `None` and the position is measured rather than guessed.
    fn locate_impl(
        &self,
        space: wxr::ReferenceSpace,
        base: wxr::ReferenceSpace,
    ) -> Result<Option<wxr::TrackedPose>, wxr::Error> {
        // Both handles are checked before either transform is read: a space this session never made is
        // `NoSpace`, which is not the same answer as one it made and cannot place.
        for handle in [space, base] {
            if !self.has_space(handle) {
                return Err(wxr::Error::NoSpace(handle.kind));
            }
        }
        let (_, orientation, position) = (self.space_from_world(base)
            * self.world_from_space(space))
        .to_scale_rotation_translation();
        Ok(Some(wxr::TrackedPose {
            pose: wxr::Pose {
                position,
                orientation,
            },
            motion: None,
            emulated_position: false,
        }))
    }

    /// What the session is doing, as the two things it can be: here or not, and shown or not.
    ///
    /// There is no event queue on this side - the C surface has a state and no events - so this is read
    /// rather than waited for. Its three states carry both axes between them: a paused layer is a session that
    /// exists and is not on a display, a running one is both, and an invalidated one is over. A session the app
    /// asked to stop is over too, even while the layer it draws into is still the app's to end.
    fn layer_state(&self) -> (wxr::State, wxr::Visibility) {
        if self.stopped {
            return (wxr::State::Ended, wxr::Visibility::Hidden);
        }
        // SAFETY: the layer renderer is live.
        let state = unsafe { cp_layer_renderer_get_state(&self.renderer) };
        if state == cp_layer_renderer_state::running {
            (wxr::State::Ready, wxr::Visibility::Visible)
        } else if state == cp_layer_renderer_state::invalidated {
            (wxr::State::Ended, wxr::Visibility::Hidden)
        } else {
            (wxr::State::Ready, wxr::Visibility::Hidden)
        }
    }

    /// The compositor's render level: a share of the resolution the layer configuration allowed, from `0`
    /// (the least this display supports) to `1` (the most), which the compositor eases to rather than snaps.
    /// Clamped to that range, and a NaN - which is not a number rather than a small one - leaves the knob as
    /// it was.
    ///
    /// `cp_layer_renderer_set_render_quality` arrived in visionOS 26, which is the SDK this backend is built
    /// against: a session on an older system has no such call, and an app that must run there should not
    /// offer the knob.
    fn set_render_quality_impl(&mut self, level: f32) {
        if level.is_nan() {
            log::debug!("wxr-apple: no render level for {level}, which is not a number");
            return;
        }
        // SAFETY: the layer renderer is live for as long as this session is.
        unsafe { cp_layer_renderer_set_render_quality(&self.renderer, level.clamp(0.0, 1.0)) };
    }

    /// How many times the compositor may show the same frame again, `count` repeats - so a count of one keeps
    /// a frame on the display for two frame times. The C call takes an `int`, and this is where the one number
    /// the core carries is made to fit it.
    fn set_frame_repeat_impl(&mut self, count: u32) {
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        // SAFETY: the layer renderer is live for as long as this session is.
        unsafe { cp_layer_renderer_set_minimum_frame_repeat_count(&self.renderer, count) };
    }

    /// Give the frame back. The textures are the compositor's and were only borrowed for one frame.
    fn release(&mut self) {
        self.textures.clear();
        self.eyes.clear();
        self.origin = None;
        self.anchor_time = None;
        self.drawable = std::ptr::null_mut();
        self.frame = std::ptr::null_mut();
        self.updated = false;
    }

    /// Encode the presentation event and commit it, on a command buffer of its own.
    ///
    /// The event has to go into a command buffer before it is committed, and the one that drew the frame is
    /// wgpu's. A second, empty command buffer on the same queue is what is left, and it is enough: command
    /// buffers on one Metal queue run in commit order, so it sequences behind the frame that was drawn.
    fn present(&mut self) {
        if self.drawable.is_null() {
            return;
        }
        // SAFETY: the queue is live, and a device this session was told about is a Metal one - if it were
        // not, the compositor's textures could not have been wrapped by `metal::texture` either.
        let Some(hal) = (unsafe { self.queue.as_hal::<wgpu::hal::api::Metal>() }) else {
            log::error!("wxr-apple: the queue is not a Metal one; the frame cannot be presented");
            return;
        };
        let Some(buffer) = hal.as_raw().commandBuffer() else {
            log::error!("wxr-apple: the compositor's queue made no command buffer");
            return;
        };
        // SAFETY: the drawable is this frame's and has not been given back.
        unsafe { cp_drawable::encode_present(self.drawable, &buffer) };
        buffer.commit();
    }
}

mod configuration;
mod dispatch;
mod features;
mod frame;
mod hits;
mod model;
mod quality;
mod sources;
mod spaces;

pub use configuration::{LayerConfiguration, LayerLayout, LayerProperties};
pub use quality::RenderQuality;

/// A Metal pixel format in the core's terms.
///
/// `Unknown` for a format this core has not learned, which the renderer turns into a frame it does not draw
/// - better than one drawn through the wrong answer about what the bits mean.
fn color_format(format: MTLPixelFormat) -> wxr::ColorFormat {
    match format {
        MTLPixelFormat::BGRA8Unorm_sRGB => wxr::ColorFormat::Bgra8Srgb,
        MTLPixelFormat::BGRA8Unorm => wxr::ColorFormat::Bgra8Unorm,
        MTLPixelFormat::RGBA8Unorm_sRGB => wxr::ColorFormat::Rgba8Srgb,
        MTLPixelFormat::RGBA8Unorm => wxr::ColorFormat::Rgba8Unorm,
        MTLPixelFormat::RGBA16Float => wxr::ColorFormat::Rgba16Float,
        MTLPixelFormat::RGB10A2Unorm => wxr::ColorFormat::Rgb10a2Unorm,
        _ => wxr::ColorFormat::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The formats a compositor is required to accept, which is the whole of the core's short list.
    #[test]
    fn a_pixel_format_the_core_has_a_word_for_is_that_word() {
        assert_eq!(
            color_format(MTLPixelFormat::BGRA8Unorm_sRGB),
            wxr::ColorFormat::Bgra8Srgb
        );
        assert_eq!(
            color_format(MTLPixelFormat::BGRA8Unorm),
            wxr::ColorFormat::Bgra8Unorm
        );
        assert_eq!(
            color_format(MTLPixelFormat::RGBA8Unorm_sRGB),
            wxr::ColorFormat::Rgba8Srgb
        );
        assert_eq!(
            color_format(MTLPixelFormat::RGBA8Unorm),
            wxr::ColorFormat::Rgba8Unorm
        );
        assert_eq!(
            color_format(MTLPixelFormat::RGBA16Float),
            wxr::ColorFormat::Rgba16Float
        );
        assert_eq!(
            color_format(MTLPixelFormat::RGB10A2Unorm),
            wxr::ColorFormat::Rgb10a2Unorm
        );
    }

    /// `Unknown` rather than a frame refused: a format this core has not learned is a frame the renderer
    /// does not draw, which is the better of the two answers a backend can give - and one of these three
    /// is the depth buffer a `CompositorServices` drawable already has, which the core has no colour word
    /// for and must not be mistaken for one.
    #[test]
    fn a_pixel_format_the_core_never_heard_of_is_unknown() {
        assert_eq!(
            color_format(MTLPixelFormat::RGBA32Float),
            wxr::ColorFormat::Unknown
        );
        assert_eq!(
            color_format(MTLPixelFormat::Depth32Float),
            wxr::ColorFormat::Unknown
        );
        assert_eq!(
            color_format(MTLPixelFormat::BC1_RGBA),
            wxr::ColorFormat::Unknown
        );
    }
}
