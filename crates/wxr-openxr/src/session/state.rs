use super::*;

use crate::import::SwapchainImage;

/// A live OpenXR session, including its frame stream and the native capabilities the core does not name.
///
/// Use it through [`wxr::Session`] for the shared vocabulary, or its inherent methods for OpenXR-specific
/// tracking, metrics and presentation state.
pub struct OpenXrSession {
    /// Which composition-layer extensions this instance was made with, and so which shapes it will take.
    pub(super) layers_enabled: LayerExtensions,
    /// Whether the runtime will take a display refresh rate.
    pub(super) refresh_rate: bool,
    /// Which haptic extensions the instance was made with, which is what the capability bit and the two
    /// output calls are built on.
    pub(super) haptics: HapticExtensions,
    /// The instance is kept for its event queue: OpenXR polls events from the instance, not the session.
    pub(super) instance: xr::Instance,
    /// The system the views are enumerated against: the view configuration is a fact about the hardware,
    /// and `xrEnumerateViewConfigurationViews` asks the system for it, not the session.
    pub(super) system: xr::SystemId,
    pub(super) events: xr::EventDataBuffer,
    pub(super) session: xr::Session<xr::Vulkan>,
    /// Waiting and submitting are two handles, and the wait is where the frame's timing comes from.
    pub(super) waiter: xr::FrameWaiter,
    pub(super) stream: xr::FrameStream<xr::Vulkan>,
    pub(super) swapchain: xr::Swapchain<xr::Vulkan>,
    /// The compositor's images, as the runtime names them - a `VkImage`, which on this platform is an
    /// integer. The renderer wraps these; the core carries them.
    pub(super) images: Vec<u64>,
    pub(super) extent: wxr::Extent2d,
    /// What the swapchain's images are. This backend chooses it from what the runtime offers, so it is the one
    /// that has to report it - and the renderer builds its pipeline from the answer.
    pub(super) color: wxr::ColorFormat,
    pub(super) blend: xr::EnvironmentBlendMode,
    /// How many composition layers one `xrEndFrame` will take, from the system's graphics properties. `None`
    /// when the runtime would not say.
    pub(super) max_layers: Option<u32>,
    pub(super) spaces: Vec<xr::Space>,
    /// Which kind each of `spaces` was made as. The core's handle carries the kind publicly, so a handle whose
    /// kind no longer matches the space at its id is not one this session handed out.
    pub(super) kinds: Vec<wxr::SpaceKind>,
    /// Where each of `spaces` sits inside its kind, because an offset space is the kind's origin moved - and an
    /// offset of an offset has to add up.
    pub(super) offsets: Vec<wxr::Pose>,
    /// The viewer's own space, whose one job is the head pose: OpenXR reports where the eyes are and not where
    /// the wearer is, and `VIEW` is the single reference space that is the wearer.
    pub(super) view: xr::Space,
    /// Whether the runtime says it can track hands and controllers at the same time, from
    /// `XrSystemSimultaneousHandsAndControllersPropertiesMETA` when the session was made. `false` when the
    /// extension is absent, which is what makes `set_simultaneous_tracking(true)` an honest refusal.
    pub(super) simultaneous_supported: bool,
    /// The hands, which are declared once and read once a frame. `None` when the runtime would not take
    /// the action set - a runtime with no controllers is a session with no inputs rather than no session.
    pub(super) hands: Option<input::Hands>,
    /// The eyes one at a time, when the runtime has `XR_FB_eye_tracking_social` and the system has eyes.
    /// `None` is a runtime that tracks one gaze ray at most, which is still a session with eyes in it.
    pub(super) eye_tracking: Option<eye::Tracker>,
    /// The views the runtime located for the frame in progress. Kept because the composition layer is
    /// built from them, and they cannot be recovered from the core's view type without a round trip that
    /// would have to be exact to be honest.
    pub(super) located: Vec<xr::View>,
    /// The space those views were located in, as its index in `spaces`, which is the space the projection
    /// layer has to name: the runtime reads the view poses relative to it, so a layer that named any other
    /// space would put the scene somewhere the eyes are not. An index rather than a handle because a
    /// `Space` is not `Clone`, and the vector is append-only.
    pub(super) view_space: Option<usize>,
    /// The lifecycle and the visibility the core speaks, derived from OpenXR's own ladder below.
    pub(super) state: wxr::State,
    pub(super) visibility: wxr::Visibility,
    /// OpenXR's own state, kept because it carries more than the core's two axes do - and a program that
    /// needs the rest needs the platform.
    pub(super) openxr_state: xr::SessionState,
    /// Whether the instance has `XR_EXT_user_presence` and the system has a way to detect a wearer, which
    /// is what `OpenXrSession::user_presence` reports on. Distinct from the core's visibility: a headset on
    /// a desk is visible and empty.
    pub(super) presence_supported: bool,
    /// What the last presence event said. `None` until the runtime says - the extension queues a value when
    /// the session starts running as well as whenever presence changes, so a begun session has one.
    pub(super) user_presence: Option<presence::UserPresence>,
    /// Whether the instance has `XR_FB_keyboard_tracking` and the system has a keyboard for it to track.
    /// Fixed at `xrCreateInstance`, like the rest, and read by `OpenXrSession::keyboard`.
    pub(super) keyboard_supported: bool,
    /// Whether the instance was made with `XR_VARJO_quad_views`, which is what makes the four-view
    /// configuration - and so [`wxr::Session::quad_views`] - available at all.
    pub(super) quad_views: bool,
    /// Whether the quad-views request was granted, which is what makes a frame carry four located views
    /// and four images rather than the pair.
    pub(super) quad_rendering: bool,
    /// Whether the system foveates on its own, read once from the system property at creation: a fact about
    /// the runtime rather than the frame, so it is a cache here and not a query per call.
    pub(super) foveated_rendering: bool,
    /// The combined eye space - the wearer's gaze - made once at creation where the runtime foveates on
    /// its own, and located per frame against the view space to learn whether the runtime is following the
    /// eyes right now. `None` where the runtime would not make the space, which is an unknown rather than
    /// a no.
    pub(super) combined_eye: Option<xr::Space>,
    /// The swapchains a granted request made, one per quad view, each sized from its configuration view's
    /// recommended rectangle. Empty while the request is not granted.
    pub(super) quad_swapchains: Vec<xr::Swapchain<xr::Vulkan>>,
    /// Each quad swapchain's enumerated image handles, in the configuration's order - one list per
    /// swapchain, because each swapchain's handles are its own. Enumerated when the request is granted and
    /// never again: the handles are the images the runtime made with the swapchain, and what changes frame
    /// to frame is which one `acquire_image` names.
    pub(super) quad_images: Vec<Vec<u64>>,
    /// Which image each quad swapchain took this frame. The `Option` is the frame-open fact itself, read the
    /// way `held` is: all `None` is a frame that has taken nothing.
    pub(super) quad_held: Vec<Option<u32>>,
    /// The renderer's per-quad-swapchain frame images, in the configuration's order. Written in one place,
    /// [`super::frames::OpenXrSession::record_quad_frame_images`], so there is no stale quadruple to clear
    /// when a frame ends - the same reason `frame_image` is written in one.
    pub(super) quad_frame_images: Vec<Option<SwapchainImage>>,
    /// Each quad swapchain's size in pixels, from its configuration view's recommended rectangle. The four
    /// are allowed to differ - that density difference is what quad views are for - and each view's viewport
    /// is its own image's size.
    pub(super) quad_extents: Vec<wxr::Extent2d>,
    pub(super) predicted: xr::Time,
    /// Which image the frame took, until it is given back.
    pub(super) held: Option<u32>,
    /// Whether this session has been begun, which is a thing OpenXR makes the app do once.
    pub(super) begun: bool,
    /// Whether `Lost` has been said, so the end of a session is news once.
    pub(super) lost: bool,
    /// The foveation profile the app last asked for, kept because the swapchain points at it - dropping it
    /// would leave the swapchain with a dangling one.
    pub(super) foveation: Option<xr::FoveationProfileFB>,
    /// The swapchain format as the runtime names it, kept because a layer's swapchain has to be made in a
    /// format the runtime offered too - and the same one is the honest choice: the renderer's pipeline is
    /// built once.
    pub(super) format: u32,
    /// The layers the app made, each `None` once released. The index is the handle's id, so a release leaves a
    /// hole rather than shifting the ones after it.
    pub(super) layers: Vec<Option<Layer>>,
    /// The planes the runtime has found, when the runtime has a way to find any.
    ///
    /// `None` is a runtime without `XR_EXT_plane_detection`, and then `planes` is the core's default: a
    /// session whose surfaces list is empty. Each one is a detector with a pass of its own in flight - see
    /// [`super::PlaneDetector`].
    pub(super) planes: Option<super::PlaneDetector>,
    /// The anchors the runtime is keeping fixed, when it keeps any.
    ///
    /// `None` is a runtime without `XR_FB_spatial_entity`, and then anchors are `Unsupported` rather than a
    /// handle that never answers - which is the difference between a runtime that lost the place and one
    /// that never had it.
    pub(super) anchors: Option<super::Anchors>,
    /// The raycaster a hit-test source is measured out of, when the runtime has one.
    ///
    /// Made lazily and asynchronously - see [`super::Raycaster`] - so `Some` here means the extension was
    /// enabled and not that a ray can be cast yet.
    pub(super) raycast: Option<super::Raycaster>,
    /// The runtime's own measurement of the room, when it makes one.
    ///
    /// Made at connect time and *started* at the first query or by [`wxr::Session::set_depth_active`]: a
    /// provider begins producing depth the moment it is started, and one kept running for an app that never
    /// asks would be holding a camera for nothing. So `Some` here is "this runtime can measure the room",
    /// which is what `Features::DEPTH` means, and whether it is running is
    /// [`wxr::Session::depth_sensing`]'s business.
    pub(super) depth: Option<super::EnvironmentDepth>,
    /// What the frame in progress measured of the room, and what its values are worth - read by
    /// [`Self::environment_depth_impl`] and cleared at the end of the frame, because the runtime takes the image
    /// back then. See [`super::MeasuredDepth`] for why the two are carried apart.
    pub(super) measured: Option<super::MeasuredDepth>,
    /// Whether this frame has already asked the runtime for its depth, which it permits once per frame -
    /// including the ask that answered that no depth was ready yet.
    pub(super) depth_asked: bool,
    /// The parts of the eyes' views the display shows, when the runtime has `XR_KHR_visibility_mask`.
    ///
    /// Read lazily and kept until the runtime's change event drops one, because a mask follows the headset on
    /// the wearer's face rather than the frame loop. `None` is a runtime that draws every pixel it renders.
    pub(super) visibility_masks: Option<super::VisibilityMasks>,
    /// The app's own depth, as the swapchain it goes out through, when the runtime takes one.
    ///
    /// The opposite direction from [`Self::depth`] above: that one is the runtime measuring the room, and
    /// this one is the app's picture on its way to the compositor. `None` is a runtime without
    /// `XR_KHR_composition_layer_depth`, or one that offers no swapchain format the renderer draws into - see
    /// [`super::depth_submission`].
    pub(super) target_depth: Option<super::depth_submission::DepthSwapchain>,
    /// The motion vectors the app draws for [`super::space_warp`], when the runtime synthesises frames.
    pub(super) motion: Option<super::space_warp::MotionSwapchain>,
    /// Whether the app asked for space warp. The image is acquired either way; the layer carries it only
    /// when this is set and both images are this frame's.
    pub(super) space_warp: bool,
    /// What the app's depth values mean, which is `XrCompositionLayerDepthInfoKHR`'s `nearZ`/`farZ`. `None`
    /// until the app says, and a frame with no planes submits no depth: the numbers are unbounded otherwise,
    /// so a compositor given them would move the picture by an unknown amount.
    pub(super) depth_range: Option<wxr::DepthRange>,
    /// Recenters the runtime has announced whose moment has not come, as the time they happen and the event
    /// they will become.
    ///
    /// `XrEventDataReferenceSpaceChangePending` says an origin *will* move at a time, while the core's
    /// [`wxr::Event::Reset`] is WebXR's `reset` - the news that it has moved. Each is held here until a frame
    /// has been predicted at or after its time, which is the first frame whose poses were read in the new
    /// origin.
    pub(super) changes: Vec<(xr::Time, wxr::Event)>,
    /// The pair this frame is holding, colour and depth, for [`wxr::Session::image`] to hand out.
    ///
    /// `None` on a frame whose colour image the runtime named but never enumerated - an image zero would be
    /// drawing into a picture nobody presents - and it is written in one place, [`super::depth_submission`],
    /// so there is no stale pair to clear when a frame ends.
    pub(super) frame_image: Option<SwapchainImage>,
    /// The wgpu objects every swapchain above was allocated through, kept so that they outlive the handles
    /// that name their images.
    ///
    /// A `Device` is what a session is given rather than what it makes, and the contract is that it is alive
    /// for as long as the session - which was only ever a comment, and a caller that dropped it early got a
    /// use-after-free at the end rather than an error: `xrDestroySwapchain` reaches into the `VkDevice` the
    /// images came from, and by then nothing here could keep it there. The backend keeps its own reference
    /// instead, which is cheap - both halves are refcounted handles - and makes the contract something the
    /// types enforce.
    ///
    /// Last, and that is load-bearing: fields are dropped in the order they are declared, and the swapchains
    /// that reference this device have to be destroyed while it is still here.
    #[allow(dead_code, reason = "held for its destructor; nothing reads it")]
    pub(super) device: Device,
}

/// A layer the app made, and the swapchain it draws into.
///
/// One swapchain per layer, which is what a composition layer *is* on OpenXR: the runtime reads the image the
/// layer names at `xrEndFrame`, and a swapchain is how an app hands one over without the compositor and the
/// renderer sharing a fence. The projection layer is the same machinery and is not one of these, because a
/// session has it whether an app asked for one or not.
pub(super) struct Layer {
    pub(super) swapchain: xr::Swapchain<xr::Vulkan>,
    /// Its images, as the runtime names them - one `VkImage`, which on this platform is an integer, for the
    /// renderer to wrap - in the same pair the eyes' images arrive in, with no depth half: a layer has no
    /// depth chain of its own.
    pub(super) images: Vec<SwapchainImage>,
    /// The space it was made in, by the session's own index, and what kind of space that was. A cube has no
    /// pose in its composition struct, so placing one off the origin means making a space of the same kind at
    /// that point, which needs the kind.
    pub(super) space: usize,
    pub(super) space_kind: wxr::SpaceKind,
    /// The pose within that space: where it is, and for a cube, which way its six faces are turned.
    pub(super) pose: xr::Posef,
    /// For a cube, the reference space at its translation. The cube struct carries an orientation and no
    /// position, so the position is the space's origin instead. `None` means the layer's own space.
    pub(super) placed: Option<xr::Space>,
    /// The position [`Self::placed`] was made for. A frame that only turns a cube keeps the same space.
    pub(super) placed_at: Option<wxr::glam::Vec3>,
    /// The shape, which is what `xrEndFrame` is told about it - and the reason a layer is not just a size:
    /// `XR_KHR_composition_layer_*` is one extension per shape and each has its own struct.
    pub(super) shape: wxr::LayerShape,
    /// And the image's size in pixels, which is the resolution the app asked to draw at - a different fact, and
    /// the one a renderer makes its target from.
    pub(super) extent: wxr::Extent2d,
    /// Which image this frame took, until it is given back.
    pub(super) held: Option<u32>,
    /// How the picture meets what is behind it, kept until `xrEndFrame` builds the layer's flags - the
    /// composition struct is one per frame and not one per layer, so the app's choice lives here.
    pub(super) options: wxr::LayerOptions,
}

/// Which composition-layer extensions the instance was made with.
///
/// The quad is in the core specification; the other three are one extension each, and an extension is asked
/// for when the instance is made and not afterwards. So this is a fact about the instance that both the
/// capability bits and the per-shape refusal need, kept in one place rather than asked twice.
#[derive(Clone, Copy, Default)]
pub(crate) struct LayerExtensions {
    pub(crate) cylinder: bool,
    pub(crate) equirect: bool,
    pub(crate) cube: bool,
}

/// Which haptic extensions the instance was made with.
///
/// Two of them and not one, because they are two calls of different ages: `XR_EXT_haptic_feedback` is the
/// vibration every runtime with an actuator has, and `XR_FB_haptic_pcm` is Meta's waveform on top of it - so
/// a session can have [`wxr::Session::pulse`] and not [`wxr::Session::play_pcm`]. Like the layer extensions,
/// this is fixed at `xrCreateInstance`, so it is remembered rather than asked again.
#[derive(Clone, Copy, Default)]
pub(crate) struct HapticExtensions {
    pub(crate) feedback: bool,
    pub(crate) pcm: bool,
}

/// Which hand-interaction profiles the instance was made with.
///
/// Hand tracking says where the fingers are; these two say how a pinch and a grasp become a click. Each is a
/// profile defined by an extension of its own - Microsoft's `/interaction_profiles/microsoft/hand_interaction`
/// and the Khronos `/interaction_profiles/ext/hand_interaction_ext` - and a runtime with neither is a runtime
/// whose hands have no buttons, which is a different thing from a runtime with no hands.
///
/// Like the layer and haptic sets, this is fixed at `xrCreateInstance` and remembered rather than asked again.
#[derive(Clone, Copy, Default)]
pub(crate) struct InputExtensions {
    pub(crate) ext_hand: bool,
    pub(crate) msft_hand: bool,
    /// The five controllers whose profile an extension of its own defines: Samsung's Odyssey, HP's Reverb,
    /// HTC's Cosmos, Meta's Touch Plus and the Touch Pro. A profile is a path the runtime only knows while
    /// its extension is enabled, so each is suggested only when the flag here says it can be.
    pub(crate) samsung_odyssey: bool,
    pub(crate) hp_mixed_reality: bool,
    pub(crate) vive_cosmos: bool,
    pub(crate) touch_plus: bool,
    pub(crate) touch_pro: bool,
    /// Whether the instance has `XR_EXT_eye_gaze_interaction`, which is the one source that is not a hand
    /// and the profile that gives it a pose to read.
    pub(crate) eye_gaze: bool,
    /// Whether the instance has `XR_FB_eye_tracking_social` and the system has eyes to track, which is what
    /// `OpenXrSession::eye_gazes` reads. Distinct from `eye_gaze` above: that is the one combined ray as an
    /// input source, and this is each eye's own pose.
    pub(crate) eye_tracking: bool,
}

/// Which of the world-modelling extensions the instance was made with.
///
/// All of them are asked for from a runtime that lists them and no others, and all of them are facilities
/// rather than levers: an extension not enabled at `xrCreateInstance` is a set of function pointers the
/// session does not have, so what a session can answer about the room was decided before the session existed.
///
/// Some of them are more than one extension, and that is worth saying because it is not visible from here:
/// `XR_META_environment_raycast` cannot be enabled without `XR_EXT_future` (`xrCreateInstance` answers
/// `XR_ERROR_EXTENSION_DEPENDENCY_NOT_ENABLED`), so a runtime missing the future loses the raycaster too;
/// `anchors` is `XR_FB_spatial_entity`, the one carrying anchors - the Khronos `XR_EXT_spatial_anchor` is an
/// entity-and-context API whose pieces are not in this backend yet, and an anchor here is an `XrSpace`
/// which is what the core's vocabulary has a place for; and `persistence` is the pair that keeps a name
/// between sessions, which is `XR_META_spatial_entity_persistence` and `XR_META_spatial_entity_discovery`
/// together.
#[derive(Clone, Copy, Default)]
pub(crate) struct SpatialExtensions {
    pub(crate) planes: bool,
    pub(crate) anchors: bool,
    /// Whether the instance has both of the extensions that keep an anchor's name between runs,
    /// `XR_META_spatial_entity_persistence` and `XR_META_spatial_entity_discovery`. Read as one flag
    /// because either alone is half an answer: see [`super::persistence`].
    pub(crate) persistence: bool,
    pub(crate) raycast: bool,
    pub(crate) depth: bool,
}
