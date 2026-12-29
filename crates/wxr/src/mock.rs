//! A runtime that is not there.
//!
//! A headset is not needed to test what a session *is*: the frame loop, the two ladders a session climbs, the
//! eye poses, and the arithmetic that turns a hand in a shoulder into a hand in a room. The mock fabricates
//! all of it, so the core's tests run on a machine with no XR runtime at all - and so a renderer can be
//! developed against a session before any backend exists.

use std::collections::VecDeque;
use std::time::Duration;

use glam::{Quat, Vec3};

use crate::feature::Features;
use crate::frame::{Eye, FieldOfView, Frame, FrameState, QuadView, QuadViewFrame, View, Viewport};
use crate::input::{
    Axes, Buttons, Hand, HandJoint, Handedness, InputId, InputSource, Joint, TargetRayMode,
};
use crate::layer::{Layer, LayerImage, LayerOptions, LayerShape};
use crate::mesh::{Mesh, SurfaceKind};
use crate::session::{
    Backend, Error, Event, Presentation, Session, SessionMode, State, Visibility,
};
use crate::space::{Pose, ReferenceSpace, SpaceKind, TrackedPose};
use crate::target::{ColorFormat, Extent2d, ImageMeta};

/// How many sources the mock hands out: two controllers, or two hands when it has them.
const INPUT_COUNT: u32 = 2;

/// How far apart the mock eyes are: a real interpupillary distance, near enough to be worth rendering.
pub const IPD: f32 = 0.063;

/// How far ahead of the frame the mock predicts the display, which is what a real prediction is for.
pub const PREDICTION: Duration = Duration::from_micros(11_000);

/// A backend that invents a session.
///
/// # Example
///
/// ```
/// use wxr::{Backend as _, Session as _};
///
/// let session = wxr::mock::MockBackend::default()
///     .connect((), wxr::SessionMode::ImmersiveVr)?;
/// assert_eq!(session.state(), wxr::State::Connecting);
/// # Ok::<(), wxr::Error>(())
/// ```
#[derive(Clone, Debug)]
/// Non-exhaustive on purpose: this struct grows a field per capability a test can ask for, and a
/// downstream literal that names every field is a compile error waiting for the next capability. Build one
/// with [`Default`](Default::default) and assign the fields a test needs, the way the tree's own tests do.
#[non_exhaustive]
pub struct MockBackend {
    /// The pixel size of the mock session's image.
    pub extent: Extent2d,
    /// Whether to put the two eyes in two array layers rather than pretending there is one.
    pub stereo: bool,
    /// The lifecycle rungs to hand out, in order. `Ready` by default, and on its own, because that is what
    /// WebXR's promise does: the session arrives and that is the whole of it.
    pub states: Vec<State>,
    /// The visibility rungs to hand out after them, in order. What makes the other ladder something to test
    /// rather than something to assume - and the rung that a core with one ladder had nowhere to put.
    pub visibility: Vec<Visibility>,
    /// Whether this mock has a quad layer to hand out, which it does not by default: a session with no
    /// capabilities is the floor every backend shares, and the one the mock is by default so that a test of
    /// "a session without the feature" has a session without the feature.
    pub quad_layers: bool,
    /// Whether this mock has a quad-views session behind it - four configured views per frame rather than
    /// two - which it does not by default, for the reason the layers are not: the floor is two eyes and
    /// nothing else, and a test that wants the foveated pair asks for it.
    pub quad_views: bool,
    /// Whether this mock's runtime foveates on its own - gaze-driven, per the runtime's settings - which it
    /// does not by default, for the reason the quad views are not: the floor is a runtime that draws what it
    /// is told and nothing more, and a test that wants the foveating runtime asks for it.
    pub foveated_rendering: bool,
    /// The frame number - counted by `begin`, from one - whose `begin` fails with a `Present` error, which is
    /// how a test drives a loop's error handling without a runtime that misbehaves. `None` - the default -
    /// never fails, and the refusal lands on exactly that one frame: the retry, or the next frame, is the
    /// loop's next one, which is what makes fail-and-recover a single test.
    pub fail_begin: Option<u64>,
    /// The same for `views`: the named frame's eyes are refused, and the frame that is already open keeps its
    /// other answers - a failed `views` is a locate that failed, not a session that ended.
    pub fail_views: Option<u64>,
    /// Whether the two sources are hands with skeletons behind them, which they are not by default for the
    /// same reason the layers are not: a session without hand tracking is the floor, and a test that wants
    /// fingers asks for them.
    ///
    /// A hand and a controller cannot both be true of one source, so a mock with hands makes its two sources
    /// hands - which is also what makes two ids worth having, since the joints of the left and the right are
    /// in different places.
    pub hands: bool,
}

impl Default for MockBackend {
    fn default() -> Self {
        Self {
            extent: Extent2d::new(2048, 2048),
            stereo: true,
            states: vec![State::Ready],
            visibility: vec![
                Visibility::Hidden,
                Visibility::Visible,
                Visibility::VisibleBlurred,
            ],
            quad_layers: false,
            quad_views: false,
            foveated_rendering: false,
            fail_begin: None,
            fail_views: None,
            hands: false,
        }
    }
}

impl Backend for MockBackend {
    /// Nothing to hand over: there is no device, because there is no renderer.
    type Device = ();
    type Session = MockSession;

    fn probe(&self) -> Features {
        features(
            self.quad_layers,
            self.hands,
            self.quad_views,
            self.foveated_rendering,
        )
    }

    fn connect(&self, _device: (), mode: SessionMode) -> Result<Self::Session, Error> {
        // Two ladders, in the order they happen: the session arrives, and then it is shown.
        let pending: VecDeque<Event> = self
            .states
            .iter()
            .copied()
            .map(Event::StateChanged)
            .chain(
                self.visibility
                    .iter()
                    .copied()
                    .map(Event::VisibilityChanged),
            )
            .collect();
        Ok(MockSession {
            mode,
            state: State::Connecting,
            visibility: Visibility::Hidden,
            pending,
            extent: self.extent,
            stereo: self.stereo,
            quad_layers: self.quad_layers,
            quad_views: self.quad_views,
            foveated_rendering: self.foveated_rendering,
            fail_begin: self.fail_begin,
            fail_views: self.fail_views,
            quad_rendering: false,
            quad_image_handles: [0; 4],
            hands: self.hands,
            spaces: Vec::new(),
            frames: 0,
            frame_open: false,
            image: 0,
            layers: Vec::new(),
            pulses: Vec::new(),
            stops: Vec::new(),
            waveforms: Vec::new(),
            hand_asks: Vec::new(),
        })
    }
}

/// The capability bits a mock with these flags reports, shared by the session and the backend's probe so
/// that the two cannot disagree about what the flags mean.
fn features(
    quad_layers: bool,
    hands: bool,
    quad_views: bool,
    foveated_rendering: bool,
) -> Features {
    // The mock's controllers buzz and play waveforms, so both haptic capabilities are in its floor.
    let mut features = Features::HAPTICS
        .union(Features::HAPTIC_PCM)
        .union(Features::MESH);
    if quad_layers {
        features = features.union(Features::LAYER_QUAD);
    }
    if hands {
        features = features.union(Features::HAND_TRACKING);
    }
    if quad_views {
        features = features.union(Features::QUAD_VIEWS);
    }
    if foveated_rendering {
        features = features.union(Features::FOVEATED_RENDERING);
    }
    features
}

/// A layer the mock is holding, so that placing one and drawing into it are things a test can see.
struct MockLayer {
    shape: LayerShape,
    space: ReferenceSpace,
    pose: Pose,
    /// What the app asked to draw it at, which is what comes back as the image's extent.
    pixels: Extent2d,
    /// How the app said the picture meets what is behind it, kept so a test can see it arrived.
    options: LayerOptions,
    /// This frame's image, which changes the way the session's own does and for the same reason.
    image: u32,
}

/// A session with no runtime behind it.
///
/// Its `Image` is a number, because there is nothing to name: the point of the mock is that the core never
/// asks what an image *is*.
pub struct MockSession {
    mode: SessionMode,
    state: State,
    visibility: Visibility,
    pending: VecDeque<Event>,
    extent: Extent2d,
    stereo: bool,
    /// The kind and place of each space handed out, indexed by the handle's id. The core's handle carries
    /// its kind, so both halves have to agree for the mock to treat it as one of its own; the pose is how an
    /// offset space is a place rather than merely another handle.
    spaces: Vec<(SpaceKind, Pose)>,
    frames: u64,
    /// Whether `begin` has opened a frame the caller can draw into and has not ended it yet.
    frame_open: bool,
    /// The image this frame hands out. It changes every frame because a compositor's handles do - a drawable's
    /// textures, a swapchain's acquired image - and a mock that handed out one handle forever would let a
    /// renderer cache it and still look right.
    image: u32,
    quad_layers: bool,
    quad_views: bool,
    /// Whether this runtime foveates on its own, which is what [`Session::foveated_rendering`](crate::Session::foveated_rendering)
    /// answers for: `false` is a runtime with no such concept, the floor's answer.
    foveated_rendering: bool,
    /// Which frame's `begin` and `views` fail, on injection - the frame number counted by `begin`. `None` is
    /// a runtime that never refuses, which is the floor's answer.
    fail_begin: Option<u64>,
    fail_views: Option<u64>,
    /// Whether the quad-views request was granted, which is what makes `views` answer the four rather than
    /// the pair. Off until [`crate::Session::set_quad_views`] says otherwise, and off on the floor.
    quad_rendering: bool,
    /// The image handles a quad frame hands out, one per view, written by `begin`. The mock's handles are
    /// symbolic, but they have to be distinct per view: a mock that handed one handle to all four would lie
    /// about what a quad frame carries, and a renderer's cache would look right exactly where it is wrong.
    quad_image_handles: [u32; 4],
    /// Whether the sources are hands, which is what makes `hand` answer with something rather than with an
    /// empty skeleton. A session without it is the floor, and the mock's default.
    hands: bool,
    /// `None` for one that was released, so that a test can tell the difference between a layer that is gone and
    /// one that was never there - which is the difference `release_layer` exists to make.
    layers: Vec<Option<MockLayer>>,
    /// Every vibration asked for, oldest first: what source, how hard, and for how long. A mock records
    /// because a `pulse` that returns `Ok` and does nothing is indistinguishable from one that failed.
    pulses: Vec<(InputId, f32, Duration)>,
    /// Every vibration told to stop, oldest first. Recorded for the same reason the pulses are, and read the
    /// other way round: a stop is only worth sending for a buzz that was sent.
    stops: Vec<InputId>,
    /// Every waveform asked for, as the source, how many samples, and the rate - the samples themselves are
    /// not kept, because what a test asks is whether the call happened and with what.
    waveforms: Vec<(InputId, usize, f32)>,
    /// Every skeleton asked for, oldest first. Recorded for the same reason the vibrations are - but the other
    /// way round: asking a session for a hand that says it has none is a call that should not have been made,
    /// and the only way to see it is to count who was asked.
    hand_asks: Vec<InputId>,
}

mod session;

#[cfg(test)]
mod tests;

mod accessors;
