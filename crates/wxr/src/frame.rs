//! One frame: the eyes, where they are, and where they land in the picture.

use std::time::Duration;

use crate::space::{Motion, Pose};

/// Which eye a view is for.
///
/// A runtime that presents one image has [`Eye::Mono`], and it is not a degenerate case to be folded into
/// "left": a phone held up is a real XR session with one eye, and a renderer that assumed two would have to
/// invent a second pose for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Eye {
    /// The only view in a monocular session, such as a phone's AR display.
    Mono,
    /// The wearer's left eye in a stereo session.
    Left,
    /// The wearer's right eye in a stereo session.
    Right,
}

use crate::target::Extent2d;

/// A field of view, as the four directions it opens in.
///
/// Asymmetric on purpose. A headset's lens is not centred on the panel, and a runtime reports what the
/// optics actually are rather than a symmetric approximation of them - an approximation that would put the
/// projection centre where the panel centre is and skew everything the user sees.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FieldOfView {
    /// Radians above the centre.
    pub up: f32,
    /// Radians below it.
    pub down: f32,
    /// Radians to the left, from the centre of projection.
    pub left: f32,
    /// Radians to the right.
    pub right: f32,
}

/// The two planes a projection is clipped by, which are also what a depth buffer is measured between.
///
/// Nearer than `near` and further than `far` is not drawn, and the pair is the other half of the projection
/// [`FieldOfView`] describes. A compositor needs it for a reason a picture cannot answer: a frame is drawn at
/// a predicted pose and shown at the real one, and reprojecting it means turning the depth buffer back into
/// distance - which takes these two numbers and nothing else in the frame. WebXR calls them
/// `XRRenderState.depthNear` and `depthFar`, OpenXR `XrCompositionLayerDepthInfoKHR`'s `nearZ` and `farZ`, and
/// CompositorServices takes the pair with the **far** one first - which is the reason this is a struct with
/// two names rather than two `f32` arguments in a row.
///
/// One pair for the session rather than one per view, because that is what the three platforms have: WebXR's
/// is on the render state, Apple's on the drawable, and OpenXR's on a layer - which is a view's picture here.
/// A caller that has nothing to say about depth leaves it unset, and a runtime that reprojects without it
/// does what it did before.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DepthRange {
    /// Metres to the near plane, which has to be more than zero for a projection to exist.
    pub near: f32,
    /// Metres to the far plane, past `near`.
    pub far: f32,
}

impl FieldOfView {
    /// A field that opens the same amount in every direction.
    pub fn symmetric(vertical: f32, horizontal: f32) -> Self {
        Self {
            up: vertical * 0.5,
            down: vertical * 0.5,
            left: horizontal * 0.5,
            right: horizontal * 0.5,
        }
    }

    /// The total horizontal opening in radians, including both sides of an asymmetric field.
    pub fn width(self) -> f32 {
        self.left + self.right
    }

    /// The total vertical opening in radians, including both sides of an asymmetric field.
    pub fn height(self) -> f32 {
        self.up + self.down
    }

    /// Width divided by height, for the projection's horizontal-to-vertical scale.
    pub fn aspect(self) -> f32 {
        self.width() / self.height()
    }

    /// How far off-centre the projection is, horizontally, as a fraction of the width.
    pub fn offset_x(self) -> f32 {
        (self.right - self.left) / self.width()
    }
}

/// Where a view is drawn in the compositor's image.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Viewport {
    /// The left edge of the view's rectangle in pixels, from the image's left.
    pub x: u32,
    /// The top edge of the view's rectangle in pixels, from the image's top.
    pub y: u32,
    /// The rectangle's width in pixels.
    pub width: u32,
    /// The rectangle's height in pixels.
    pub height: u32,
}

/// One of the four views a quad-views session is configured around.
///
/// A quad-views runtime - `XR_VARJO_quad_views`, promoted into OpenXR 1.1 as the
/// `PRIMARY_STEREO_WITH_FOVEATED_INSET` view configuration - renders each eye twice: an outer view over the
/// whole field of view, and an inner view over a smaller, higher-resolution region inside it, the foveated
/// part. The order is the runtime's own and fixed: the outer left and right first, then the inner left and
/// right. The runtime guarantees the inner view's field of view lies entirely inside the outer one's, and
/// that each eye's pair shares a pose when views are located - which is why these four are a property of the
/// session's configuration rather than of a frame, and [`crate::Session::quad_views`] asks for the
/// configuration without a frame open. What a frame carries is the other half: the located pose and the
/// optics' angles for each of the four, once the session draws with the configuration.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct QuadView {
    /// Which eye this view is for.
    pub eye: Eye,
    /// Whether this is the inner, foveated view of the eye rather than the outer whole-field one.
    pub foveated: bool,
    /// The recommended image size for this quad view, as the session's view configuration reports it -
    /// what the render path draws each quad view into. The optics' angles for a quad view are not here:
    /// they arrive per frame with the located views once the session draws with this configuration, and
    /// this query is the configuration half of the pair.
    pub size: Extent2d,
}

/// The located half of one quad-views view: where it is and which way it opens, for the frame in
/// progress.
///
/// [`QuadView`] is the configuration - the four views a session is built around - and this is what a frame
/// says about each of them: the pose the runtime located and the optics' angles for that view. What it does
/// not carry is an image: a frame's own views name at most the images the session handed over, and a
/// quad-views frame is four, so which image each quad view draws into is the swapchain's answer rather than
/// the locate's - see [`crate::Session::quad_views_frame`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct QuadViewFrame {
    /// Which eye this view is for, as the configuration's fixed order says.
    pub eye: Eye,
    /// Whether this is the inner, foveated view of the eye rather than the outer whole-field one.
    pub foveated: bool,
    /// Where the view is, in the space it was located in.
    pub pose: Pose,
    /// The optics' four opening angles for this view.
    pub fov: FieldOfView,
}

/// One eye's worth of a frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    /// Which eye or observer camera this view represents.
    pub eye: Eye,
    /// In whichever [`crate::space::ReferenceSpace`] the views were asked for.
    pub pose: Pose,
    /// The optics' four opening angles for this view.
    pub fov: FieldOfView,
    /// Where in the image this eye is drawn - a sub-rectangle, not necessarily a whole layer.
    pub viewport: Viewport,
    /// Which of the session's images, indexed as the backend hands them out.
    pub image: usize,
    /// Which array layer of that image.
    pub layer: u32,
    /// Whether this is a camera watching the wearer rather than an eye of theirs - WebXR's
    /// `XRView.isFirstPersonObserver`.
    ///
    /// An AR session may show more than the wearer's two eyes: a capture or a spectator view is a third
    /// camera in the same picture, and the specification hides it among the views. What differs is what a
    /// renderer draws into it - the hands a runtime suppresses on the wearer's own eyes, a cursor, a menu
    /// pinned to one eye - so a view that is an observer is one a scene usually draws as a plain camera.
    ///
    /// False by default and false on every view of a headset: an observer view is a camera a phone's AR
    /// session has and a compositor's two eyes are not.
    pub is_first_person_observer: bool,
    /// What scale the runtime suggests rendering this view at, which is WebXR's `recommendedViewportScale`.
    ///
    /// `None` when the runtime has no opinion - and a runtime with no opinion is one where rendering at full
    /// resolution is the right answer, so this is a hint to pass to `Session::request_viewport_scale` rather
    /// than a field to obey.
    pub recommended_viewport_scale: Option<f32>,
}

/// What the caller should do with the frame it just began.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FrameState {
    /// Draw into the views and present.
    Render,
    /// The session is not showing anything yet. Wait and begin another frame.
    /// The default, because a frame nobody has begun is not a frame to draw.
    #[default]
    Wait,
    /// The runtime wants out. Stop, rather than presenting anything else.
    Exit,
}

/// A frame the runtime has begun.
///
/// The views are owned and reused by the session, so a frame loop does not allocate a `Vec` per frame - and
/// so a caller cannot hold on to one frame's views while the next is being built.
///
/// One `Frame` serves the whole loop, and the runtime is what makes it this frame's:
/// [`Session::begin`](crate::Session::begin) resets it and says what to do,
/// [`Session::views`](crate::Session::views) fills in the head and the eyes around it, and
/// [`Session::end`](crate::Session::end) presents it. Both writers clear the
/// previous answer first - see [`Frame::reset`] - because the two halves are one fact: a head with no eyes, or
/// eyes under the last call's head, is a frame no backend can mean.
#[derive(Default, Debug)]
pub struct Frame {
    /// When the picture will be on the display, as the runtime predicts it. A simulation that wants to be
    /// in step with the head wants to be sampled for this time and not for now.
    pub predicted_display_time: Duration,
    /// The time by which everything for this frame must be finished, on the same clock as
    /// [`predicted_display_time`](Frame::predicted_display_time) - visionOS's
    /// `cp_frame_timing_get_rendering_deadline`.
    ///
    /// `None` on a runtime that does not publish one: WebXR owns the frame loop and OpenXR paces it with
    /// `xrWaitFrame`, so neither has a number to give. A frame finished late is still presented; it is
    /// presented for a later display than the one it was predicted for.
    pub rendering_deadline: Option<Duration>,
    /// The time at which this frame's input should be read, on the same clock - visionOS's
    /// `cp_frame_timing_get_optimal_input_time`.
    ///
    /// Earlier than the deadline by the time the picture takes to draw, which is what makes it the time to
    /// ask for the head rather than the time it will be at. `None` where nothing publishes a deadline either.
    pub optimal_input_time: Option<Duration>,
    /// The runtime's own number for this frame - visionOS's `cp_frame_get_frame_index`.
    ///
    /// A layer numbers every frame it hands out, starting at the first and adding one for each new frame, so
    /// this is the counter a caller can key per-frame state to without keeping one of its own. `None` for a
    /// runtime that numbers no frame: neither WebXR's animation callback nor OpenXR's `xrWaitFrame` names one.
    pub index: Option<u64>,
    /// The number the compositor will show this frame under - visionOS's
    /// `cp_drawable_get_presentation_frame_index`.
    ///
    /// The compositor numbers what it presents rather than what it hands out, and the header names the use:
    /// start an audio file when a particular presentation index appears onscreen. Kept apart from
    /// [`index`](Frame::index) because they are two counters with two owners, and each says only what its
    /// own framework promises.
    pub presentation_index: Option<u64>,
    /// Whether a capture of this frame is protected - visionOS's
    /// `cp_drawable_is_content_capture_protected`.
    ///
    /// A headset can mirror what the wearer sees, and an app drawing something that must not leave the device
    /// (a message, a password, a camera feed) has to know whether what it draws now will be hidden in that
    /// mirror and in any recording of it. `Some(true)` is the compositor's promise that it will be; `Some(false)`
    /// is the answer to draw that content somewhere else, or not at all. The compositor can answer differently
    /// from one frame to the next, which is why it is asked per frame.
    ///
    /// `None` for a runtime with no such notion, and for a frame the compositor did not serve: WebXR and OpenXR
    /// name no protection, so a caller with content to protect can only draw it where this says `Some(true)`.
    pub content_capture_protected: Option<bool>,
    /// What the caller should do with this frame: draw it, wait for the next one, or exit.
    pub state: FrameState,
    /// Where the head is, in whichever reference space the views were asked for - WebXR's
    /// `XRViewerPose.transform`.
    ///
    /// The eyes are placed around it, and a scene that wants the camera *at* the wearer rather than at an eye
    /// asks for this. Filled by `views`, because that is the call the space is given to; identity until then.
    pub viewer: Pose,
    /// Whether [`Frame::viewer`]'s position is estimated rather than tracked - WebXR's
    /// `XRPose.emulatedPosition`, which a `XRViewerPose` carries for the head.
    ///
    /// A 3DOF runtime estimates where the head has moved from what the neck does, and a runtime that has lost
    /// tracking for a moment fills the gap the same way. The pose is still there and still worth drawing with;
    /// what changes is that it is a guess, and content pinned to the room is the thing that shows it. `false`
    /// for a runtime that only reports poses it tracked, which is every one of the three that can say.
    pub emulated_position: bool,
    /// How fast the head is moving, when the runtime tracks that - the same fact `emulated_position` is the
    /// trustworthiness of, on the same pose.
    ///
    /// `None` for a runtime that does not report it, and filled by `views` the way [`Frame::viewer`] is.
    pub motion: Option<Motion>,
    views: Vec<View>,
}

impl Frame {
    /// The eyes located for this frame, empty until the session has supplied them.
    pub fn views(&self) -> &[View] {
        &self.views
    }

    /// The views, to be filled by the backend. Emptying it first is the backend's business - `views` starts
    /// with [`Frame::reset`].
    pub fn views_mut(&mut self) -> &mut Vec<View> {
        &mut self.views
    }

    /// Forget where the head was: its eyes, its place, how fast it was going, and whether that place was a
    /// guess.
    ///
    /// A frame is the caller's and is reused, so a runtime that begins a new one has to say that the old one's
    /// answer is gone. `viewer` is part of the same fact - it is filled by `views`, and a frame whose views
    /// have not been asked for yet is a frame with no head either; reading the last one would stand a scene at
    /// an eye height that was never located for this frame. The head's [`motion`](Frame::motion) and whether
    /// its place was a guess are that pose's other halves, so they go with it.
    ///
    /// Both writers call this: `begin` for a new frame, and `views` before it answers, including the ways it
    /// can answer with nothing. That is what makes "no eyes" and "no head" one state rather than two that a
    /// failed call can leave half-applied.
    pub fn reset(&mut self) {
        self.viewer = Pose::IDENTITY;
        self.emulated_position = false;
        self.motion = None;
        self.views.clear();
    }

    /// Whether the caller has anything to draw.
    pub fn is_render(&self) -> bool {
        self.state == FrameState::Render
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn a_quarter_turn_is_a_square() {
        let fov = FieldOfView::symmetric(FRAC_PI_2, FRAC_PI_2);
        assert!((fov.aspect() - 1.0).abs() < 1e-6);
        assert!(fov.offset_x().abs() < 1e-6, "symmetric means centred");
    }

    #[test]
    fn an_offset_projection_is_not_centred() {
        // All of the opening on the right: the centre sits on the left edge.
        let fov = FieldOfView {
            up: 0.5,
            down: 0.5,
            left: 0.0,
            right: 1.0,
        };
        assert!((fov.offset_x() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_frame_with_no_runtime_is_not_a_render() {
        let frame = Frame::default();
        assert!(!frame.is_render());
        assert!(frame.views().is_empty());
    }

    #[test]
    fn forgetting_a_frame_forgets_its_eyes_and_its_head() {
        let mut frame = Frame {
            viewer: Pose {
                position: crate::glam::Vec3::Y,
                orientation: crate::glam::Quat::IDENTITY,
            },
            emulated_position: true,
            motion: Some(Motion {
                linear_velocity: Some(crate::glam::Vec3::Z),
                angular_velocity: None,
            }),
            ..Default::default()
        };
        frame.views_mut().push(View {
            eye: Eye::Mono,
            pose: Pose::IDENTITY,
            fov: FieldOfView::symmetric(1.0, 1.0),
            viewport: Viewport::default(),
            image: 0,
            layer: 0,
            is_first_person_observer: false,
            recommended_viewport_scale: None,
        });
        frame.reset();
        assert!(
            frame.views().is_empty(),
            "the old eyes are not this frame's"
        );
        assert_eq!(frame.viewer, Pose::IDENTITY, "and neither is the old head");
        assert!(
            !frame.emulated_position,
            "and nor is the old head's guess still this frame's"
        );
        assert!(
            frame.motion.is_none(),
            "and nor is the speed it was going when it was there"
        );
    }

    #[test]
    fn forgetting_a_frames_head_leaves_its_clock_and_its_numbers_alone() {
        // `views` starts with `reset`, and a backend that has just been given a frame's timing sets it in
        // `begin`: clearing the clock with the head would wipe what the frame had only just been told. The
        // capture promise is the same kind of answer, and a scene that redraws after a second `views` call
        // must not lose the one reason it was allowed to draw what it did.
        let mut frame = Frame {
            rendering_deadline: Some(Duration::from_secs(1)),
            optimal_input_time: Some(Duration::from_secs(2)),
            index: Some(7),
            presentation_index: Some(8),
            content_capture_protected: Some(true),
            ..Default::default()
        };
        frame.reset();
        assert_eq!(frame.rendering_deadline, Some(Duration::from_secs(1)));
        assert_eq!(frame.optimal_input_time, Some(Duration::from_secs(2)));
        assert_eq!(frame.index, Some(7));
        assert_eq!(frame.presentation_index, Some(8));
        assert_eq!(frame.content_capture_protected, Some(true));
    }
}
