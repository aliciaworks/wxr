//! An OpenXR backend for [`wxr`], rendering with wgpu.
//!
//! The whole of this crate is shaped by one decision the core made: **the renderer makes the device, and
//! the session is told about it.** OpenXR offers the other order - `XR_KHR_vulkan_enable2` has the runtime
//! create the `VkInstance` and `VkDevice` for the app to adopt - and that is not the one this is built on,
//! because a runtime that makes the device also gets to decide what the device can do.
//!
//! So a session is created from `XR_KHR_vulkan_enable`, which takes handles that already exist. They come
//! from the wgpu device the renderer was given, read out through wgpu's HAL (`hal`), which is the only
//! place in the workspace that names a Vulkan type. Nothing here creates a device, and nothing here
//! outlives one.
//!
//! ## Quick start
//!
//! Discover the runtime with [`OpenXr::load`], then adopt the wgpu device the application made. The frame
//! loop is the core's `begin` / `views` / `end`, with `Wait` frames left to the backend to finish:
//!
//! ```no_run
//! # #[cfg(all(not(target_family = "wasm"), not(target_vendor = "apple")))]
//! # mod quick_start {
//! use wxr::{Backend as _, Session as _};
//!
//! fn connect(
//!     instance: wgpu::Instance,
//!     device: wgpu::Device,
//! ) -> Result<(), Box<dyn std::error::Error>> {
//!     let backend = wxr_openxr::OpenXr::load()?;
//!     let mut session = backend.connect(
//!         wxr_openxr::Device { instance, device },
//!         wxr::SessionMode::ImmersiveVr,
//!     )?;
//!     let space = session.space(wxr::SpaceKind::LocalFloor)?;
//!     let mut frame = wxr::Frame::default();
//!     session.begin(std::time::Duration::ZERO, &mut frame)?;
//!     if frame.is_render() {
//!         session.views(space, &mut frame)?;
//!         session.end(&mut frame)?;
//!     }
//!     Ok(())
//! }
//! # }
//! ```
//!
//! Device creation and a complete frame loop are in
//! [`examples/headless.rs`](https://github.com/aliciaworks/wxr/blob/main/crates/wxr-openxr/examples/headless.rs);
//! drawing, layers and room data have examples beside it. A machine without an OpenXR runtime can build all
//! of them, but `load` will report that there is no runtime to connect to.
//!
//! The frames are the other half, and they are where the core's [`wxr::Session::Image`] pulls its weight: a
//! session hands out images the compositor will present and nothing else. The renderer wraps them as `wgpu`
//! textures; the core carries them and never looks inside.
//!
//! **Depth is submitted, when the app says what it means.** `XR_KHR_composition_layer_depth` is how an app's
//! own depth reaches the compositor: the app draws into a depth swapchain of its own, and each projection view
//! carries an `XrCompositionLayerDepthInfoKHR` naming that image and the planes it was projected between, so
//! the compositor reprojects the frame instead of guessing where the head will be when it is shown. The
//! renderer draws into whatever depth the image carries - [`wxr_render::Import::target_depth`] is how this
//! backend hands it over - and that is why [`wxr::Session::set_depth_range`] is real here: the chain has to say
//! what the values mean, and a session that was never told holds its depth back rather than sending numbers a
//! compositor cannot use.
//!
//! A session has a depth swapchain only where two things hold, and both are decided before it exists: the
//! instance was made with the extension, and the runtime offers `D32_SFLOAT`, the one format the renderer's
//! pipeline is built for. Anything else would be a buffer the app drew into privately, and submitting that is
//! worse than submitting nothing. The chain itself is raw - `openxr` 0.22 binds no `CompositionLayerDepthInfoKHR`
//! - and both halves are in `session/depth_submission.rs`.
//!
//! **The view is bigger than the part the optics show.** `XR_KHR_visibility_mask` answers with the triangle
//! mesh a display actually presents, per eye, and says when it moves - a stencil a renderer can test against,
//! so the fragments outside the lens are never shaded. It is the one extension here whose answer follows the
//! headset on the wearer's face rather than the room, so each view's mask is kept until the runtime's event
//! drops it. A runtime without it draws every pixel it renders, which is a whole view and not a failure.
//!
//! **How big a layer should be is a question for the runtime.** `XR_META_recommended_layer_resolution`
//! takes a layer and the frame's predicted display time and answers the pixel size the display would like
//! it to have - a text panel moved closer needs more pixels for the same legibility, and the optics know
//! the density. `OpenXrSession::recommended_layer_resolution` is inherent because the other two platforms
//! have no per-layer question to answer, and it resizes nothing: the app reads the suggestion and decides.
//! A runtime with no recommendation for a layer says so with `is_valid` false, which is `None`; one without
//! the extension is `Unsupported`.
//!
//! **A controller's shape comes from the runtime.** `XR_FB_render_model` hands over the binary glTF the
//! runtime uses for a connected device, at paths it enumerates - so a controller is drawn as the device the
//! runtime knows rather than as a box this backend guessed. The bytes are a renderer's business, so the
//! capability is an inherent method on the session rather than a core type: `OpenXrSession::render_model` is
//! where they come from, and a runtime without the extension is `Unsupported`.
//!
//! **The keyboard can be placed too.** `XR_FB_keyboard_tracking` says whether a physical keyboard is being
//! tracked, its size and which kind it is, and makes a space for it - so a scene can draw the keyboard where
//! the wearer's hands are typing rather than where a guess put it. `OpenXrSession::keyboard` is inherent for
//! the same reason `render_model` is: a keyboard is a fact about the device, and the core's `InputSource` is
//! about the hands. A runtime without the extension, or one whose system has no keyboard to track, is
//! `Unsupported`; a runtime with it and nothing being typed on is `None`.
//!
//! **A hand has an aim as well as joints.** `XR_FB_hand_tracking_aim` writes an aim pose, the per-finger
//! pinch flags and the four strengths into a structure chained onto the hand joints' own locate call - so
//! `OpenXrSession::hand_aims` makes that call itself and reads the answer. It is inherent for the reason
//! `eye_gazes` is: WebXR has a joint space per finger and no aim, and visionOS reports joints and no discrete
//! pinch, so a core type would be one two backends could never fill.
//!
//! **A hand has a surface as well as joints.** `XR_FB_hand_tracking_mesh` is the skinned mesh over the same
//! skeleton - vertices, normals, texture coordinates, the four joints and weights per vertex, and the bind
//! pose and radius of each joint. `OpenXrSession::hand_meshes` makes the extension's two calls and answers
//! with it. It is inherent for the same reason: WebXR has joints and no mesh, and a core `Mesh` is a patch of
//! room with an identity and a clock, which a hand is not. The mesh is constant for the life of the instance,
//! so it is fetched once and kept; only the joints move.
//!
//! **The eyes have two extensions here, and both are reached.** `XR_EXT_eye_gaze_interaction` is one
//! combined ray - the shape WebXR has, and the core's `InputSource` with `TargetRayMode::Gaze`, in
//! `input/gaze.rs`. `XR_FB_eye_tracking_social` is a pose, a confidence and a validity per eye, which no
//! core type holds: WebXR has no per-eye pose and visionOS exposes no gaze at all, so
//! `OpenXrSession::eye_gazes` is inherent here beside the core's `inputs` rather than a widening of the
//! trait. Each extension is asked for only from a runtime that lists it, and each is a session without it
//! rather than a failed one.
//!
//! **Whether anyone is wearing it is a third extension, on a different axis.** `XR_EXT_user_presence` is a
//! system property and one event, queued when a session starts running and on every change;
//! `user_presence` and `supports_user_presence` are inherent here because the core's `Visibility` is whether
//! the session is on a display, and a headset on a desk is visible and empty. WebXR's visibility is a page's,
//! and visionOS's layer renderer knows whether it is running rather than whether it is worn.
//!
//! **Reading the room is a different extension, and it is driven by hand.** `XR_EXT_plane_detection`,
//! `XR_FB_spatial_entity`, `XR_META_environment_raycast` and `XR_META_environment_depth` are the four that
//! answer the core's `planes`, `anchor`, `hits` and `environment_depth`, and `openxr` 0.22 loads all four's
//! function
//! pointers and wraps none of them - so each of the four is a state machine this crate drives over
//! `openxr-sys` structs and raw pointers, in a module of its own under `session/`. Two of them need care that
//! is not visible from the call site: `XR_META_environment_raycast` cannot be enabled without `XR_EXT_future`
//! or `xrCreateInstance` refuses the pair, and the depth map can only be taken once between a frame's begin
//! and its end, with the provider itself started and stopped by `Session::set_depth_active`.
//!
//! **An anchor's name is three extensions, not one.** `XR_FB_spatial_entity` makes the anchor and says
//! whether it can be stored (`STORABLE`), and Meta's `XR_META_spatial_entity_persistence` and
//! `XR_META_spatial_entity_discovery` are what actually keep it and find it again - so `anchor_id`,
//! `restore_anchor` and `delete_persistent_anchor` are real only where all three are. The pair is also where
//! the FB storage and query extensions are deliberately not used: the registry marks both obsolete, and the
//! META ones erase by UUID rather than by space. `session/persistence.rs` is that story.
//!
//! The honest part of that list is what a runtime that does not have one of them gets. Every extension is
//! asked for from a runtime that lists it and no others, and a session without one answers with the core's
//! `Unsupported`, an empty list, or `None` - so `features()` is the same fact read from the other side, and a
//! bit that says yes where the method says no would be a promise this backend is not keeping.
//!
//! What is *not* on that list is light estimation. There is no multivendor extension for it: the registry's
//! two are ByteDance's `XR_BD_spatial_light_estimation` and Android's `XR_ANDROID_light_estimation`, and
//! neither is in `openxr-sys` 0.14, which is what this crate drives the raw calls through. A runtime that
//! measures the room's light therefore has nothing to tell this crate with, so `light` and `light_probe` are
//! the core's defaults here for want of an extension this backend could ask for rather than want of the work.
//!
//! **Meshes are the one left undone**, and it is a choice rather than a gap: `XR_FB_triangle_mesh`,
//! `XR_META_spatial_entity_mesh`, `XR_BD_spatial_mesh` and `XR_ML_world_mesh_detection` are all bound, all
//! raw, and they are four different shapes - a triangle mesh with its own lifecycle, a component of a spatial
//! entity, and two whole-room scans. Picking one is picking which headsets this backend can mesh, and it has
//! not been picked.

// Not wasm, and not Apple: this backend speaks Vulkan, and `wgpu::hal::api::Vulkan` is a type that does
// not exist where wgpu has no Vulkan - so a macOS or visionOS build is a build where this crate is
// empty rather than one that fails on a type it cannot name.
#![cfg(all(not(target_family = "wasm"), not(target_vendor = "apple")))]
#![warn(missing_docs)]

mod blend;
mod convert;
mod debug;
mod error;
mod extensions;
mod hal;
mod import;
mod input;
mod session;

pub use error::Error;
pub use import::{Images, SwapchainImage};
pub use session::{
    ColorSpace, EnvironmentDepthImage, EyeGaze, HandAim, HandBone, HandMesh, HandVertex, Keyboard,
    Metric, MetricUnit, MetricValue, OpenXrSession, PerformanceDomain, PerformanceLevel, Pinching,
    RenderModel, ThermalLevel, ThermalTrend, UserPresence,
};
pub(crate) use session::{HapticExtensions, InputExtensions, LayerExtensions, SpatialExtensions};

/// The pose and velocity conversions `input` reaches by name, kept at the root so a module can say
/// `crate::pose` and `crate::motion`.
pub(crate) use convert::{motion, pose};

use blend::blend_for;
use openxr as xr;

/// What the renderer hands over: the wgpu objects it made, and owns.
#[derive(Clone, Debug)]
pub struct Device {
    /// The wgpu instance `device` belongs to, kept because OpenXR needs both Vulkan handles.
    pub instance: wgpu::Instance,
    /// The logical device the session must use for every image it creates or imports.
    pub device: wgpu::Device,
}

/// An OpenXR runtime, connected to but not yet in a session.
pub struct OpenXr {
    /// Held only for its `Drop`: the messenger forwarding the runtime's validation messages to `log`, when
    /// the runtime has `XR_EXT_debug_utils`. Declared before `instance` so it is destroyed first, while the
    /// instance it belongs to is still alive.
    _debug: Option<debug::DebugUtils>,
    instance: xr::Instance,
    system: xr::SystemId,
    views: Vec<xr::ViewConfigurationView>,
    /// How many composition layers one `xrEndFrame` will take, from
    /// `XrSystemGraphicsProperties::maxLayerCount`. `None` when the runtime would not say, which the core
    /// reports as an unpublished limit rather than as zero.
    max_layers: Option<u32>,
    /// The blend modes the display offers, highest runtime preference first. The session's choice is made
    /// from this list at connect, where the app's [`wxr::SessionMode`] is known - see `blend_for`.
    blends: Vec<xr::EnvironmentBlendMode>,
    /// Whether to ask for an HDR swapchain when a runtime offers one. Off by default - see [`OpenXr::prefer_hdr`].
    prefer_hdr: bool,
    /// Whether the runtime takes a display refresh rate. Fixed at `xrCreateInstance`, like the layer
    /// extensions, and the capability bit and the two calls read from here.
    refresh_rate: bool,
    /// Which composition-layer extensions the instance was made with. They are fixed at `xrCreateInstance`,
    /// so what a session can hand over was decided before the session existed - and both the capability bits
    /// and the per-shape refusal read from here rather than from the runtime.
    layers: LayerExtensions,
    /// Whether the instance was made with `XR_KHR_composition_layer_depth`, which is how the app's own depth
    /// reaches the compositor - the direction [`SpatialExtensions::depth`] is not. Fixed at the same moment,
    /// so a session that will submit no depth says so before it exists.
    depth_layer: bool,
    /// Whether the instance was made with `XR_FB_space_warp`, which is how the compositor is allowed to
    /// synthesise intermediate frames from the app's motion vectors. Fixed at the same moment.
    space_warp: bool,
    /// Which haptic extensions it was made with, fixed at the same moment and read by the capability bit and
    /// by the two output calls.
    haptics: HapticExtensions,
    /// Which of the world-modelling extensions it was made with, fixed at the same moment. What a session
    /// can say about the room was therefore decided before the session existed, which is the reason this is
    /// carried rather than asked again.
    spatial: SpatialExtensions,
    /// Which input extensions it was made with, fixed at the same moment: the profiles for hands and for the
    /// eyes, and the controllers whose own extension names them. A profile is a path the runtime only knows
    /// while its extension is enabled, so which of them can be suggested was decided here as well.
    input: InputExtensions,
    /// Whether the instance was made with `XR_EXT_user_presence` and the system can detect a wearer. Fixed
    /// at `xrCreateInstance`, and read by the capability query and by the event `poll` watches for.
    user_presence: bool,
    /// Whether the instance was made with `XR_FB_keyboard_tracking` and the system has a keyboard to track.
    /// Fixed at `xrCreateInstance`, and read by `OpenXrSession::keyboard`.
    keyboard_tracking: bool,
    /// Whether the runtime lists `XR_VARJO_quad_views`, which is what makes the four-view foveated
    /// configuration available. Fixed at `xrCreateInstance`, like the rest, and the capability bit and
    /// [`wxr::Session::quad_views`] read from here rather than from the runtime.
    quad_views: bool,
    /// Whether the instance was made with `XR_KHR_visibility_mask`, which is how a runtime says which part of
    /// each eye's view is worth drawing. Fixed at `xrCreateInstance`, like the rest, and read by the capability
    /// bit and the one call.
    visibility_mask: bool,
    /// Whether the system foveates on its own, from `XR_VARJO_foveated_rendering`'s system property. Asked
    /// once at load because it is a fact about the runtime rather than about a session - the probe reports it
    /// and the session keeps it for [`wxr::Session::foveated_rendering`].
    foveated_rendering: bool,
    /// What this runtime can offer before a session exists, from the extensions the instance was made with
    /// and the system properties load asked. [`wxr::Backend::probe`] answers it; a session builds its own
    /// from the facilities that actually came up, which can be less.
    features: wxr::Features,
}

impl OpenXr {
    /// Load the runtime this machine has and take the first headset it offers.
    ///
    /// An `Entry` is the loader rather than a runtime: which runtime it is belongs to the machine, and a
    /// machine with none is [`wxr::Error::Unavailable`] rather than a panic.
    pub fn load() -> Result<Self, Error> {
        // SAFETY: the loader the dynamic loader finds must be an OpenXR one, which is what the runtime
        // the machine has configured is. On platforms with a different loader story this is where that
        // would be said; `()` is the "ask the system" answer everywhere but Android.
        let entry =
            unsafe { xr::Entry::load(&()) }.map_err(|error| Error::runtime("load", error))?;

        // A floor space is worth having and not worth failing over, so it is asked for only from a runtime
        // that lists it: `xrCreateInstance` refuses an extension the runtime does not have, and a session
        // that cannot be created at all is worse than one without a floor.
        let supported = entry
            .enumerate_extensions()
            .map_err(|error| Error::runtime("ask what the runtime supports", error))?;
        // Which of them this backend asks for, and why each one - see `crate::extensions`.
        let requested = extensions::requested(&supported);
        let extensions = &requested.extensions;
        let haptics = HapticExtensions {
            feedback: requested.haptic_feedback,
            pcm: extensions.fb_haptic_pcm,
        };
        let layers = LayerExtensions {
            cylinder: extensions.khr_composition_layer_cylinder,
            equirect: extensions.khr_composition_layer_equirect2,
            cube: extensions.khr_composition_layer_cube,
        };
        let spatial = SpatialExtensions {
            planes: extensions.ext_plane_detection,
            anchors: extensions.fb_spatial_entity,
            persistence: extensions.meta_spatial_entity_persistence
                && extensions.meta_spatial_entity_discovery,
            raycast: extensions.meta_environment_raycast,
            depth: extensions.meta_environment_depth,
        };
        // The loader validates this: an application with no name is not an application it will make an
        // instance for, and that is a real check rather than a formality - a runtime's logs are read by
        // whoever has to find out why the headset is not working.
        let app_info = xr::ApplicationInfo {
            application_name: "wxr",
            application_version: 1,
            engine_name: "wxr",
            engine_version: 1,
            ..Default::default()
        };
        let instance = entry
            .create_instance(&app_info, extensions, &[], &())
            .map_err(|error| Error::runtime("create the instance", error))?;

        // Before anything else is asked of the runtime: the calls below are the ones whose misuse a runtime
        // explains best, and a messenger installed afterwards would miss them.
        let debug = debug::install(&instance);

        // Which runtime answered, before anything is asked of it: the name and version are the first two things
        // a runtime's own bug report wants, and reading them costs one call at startup.
        if let Ok(properties) = instance.properties() {
            log::info!(
                "wxr-openxr: runtime {} {:?}",
                properties.runtime_name,
                properties.runtime_version
            );
        }

        let system = instance
            .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
            .map_err(|error| Error::runtime("find a headset", error))?;

        // The compositor's per-frame layer limit, which is one of the few answers the system properties carry
        // that the core has a word for. A runtime that does not answer is a session with no *published* limit,
        // not one that takes no layers, and zero is how a runtime spells "no answer" here.
        let max_layers = match instance.system_properties(system) {
            Ok(properties) => {
                Some(properties.graphics_properties.max_layer_count).filter(|count| *count > 0)
            }
            Err(error) => {
                log::debug!("wxr-openxr: no system properties: {error:?}");
                None
            }
        };

        // The configuration this backend draws, asked for rather than assumed: the specification has an app
        // enumerate what the runtime offers and choose one, and a runtime that offers no stereo pair is one
        // this backend has nothing to draw into.
        let configuration = xr::ViewConfigurationType::PRIMARY_STEREO;
        let configurations = instance
            .enumerate_view_configurations(system)
            .map_err(|error| Error::runtime("enumerate view configurations", error))?;
        if !configurations.contains(&configuration) {
            return Err(Error::Unsupported(format!(
                "the runtime offers {} view configuration(s) and not primary stereo",
                configurations.len()
            )));
        }
        // And what it says about that one. A mutable field of view is the runtime telling an app it may choose
        // one; this backend hands back the runtime's own views, so the answer goes in the log rather than into
        // a decision.
        match instance.view_configuration_properties(system, configuration) {
            Ok(properties) => log::debug!(
                "wxr-openxr: primary stereo, field of view {}",
                if properties.fov_mutable {
                    "mutable"
                } else {
                    "fixed"
                }
            ),
            Err(error) => log::debug!("wxr-openxr: no view configuration properties: {error:?}"),
        }

        let views = instance
            .enumerate_view_configuration_views(system, configuration)
            .map_err(|error| Error::runtime("enumerate the views", error))?;
        if views.len() != 2 {
            return Err(Error::Unsupported(format!(
                "the runtime offers {} views; this backend draws two",
                views.len()
            )));
        }

        // What the display can do, asked once here because a runtime with no answer at all is not a display
        // this backend can draw into. Which of them the app asks for each frame is decided at connect, where
        // the requested session mode exists - see `blend_for`.
        let blends = instance
            .enumerate_environment_blend_modes(system, configuration)
            .map_err(|error| Error::runtime("enumerate blend modes", error))?;
        if blends.is_empty() {
            return Err(Error::Unsupported(
                "the runtime offers no blend mode".into(),
            ));
        }

        // The input flags are built here rather than with the other three because one of them is not a
        // question about the instance at all: the eyes are the system's, so whether there are any to follow
        // is asked of the system, which exists only now.
        let input = InputExtensions {
            ext_hand: extensions.ext_hand_interaction,
            msft_hand: extensions.msft_hand_interaction,
            samsung_odyssey: extensions.ext_samsung_odyssey_controller,
            hp_mixed_reality: extensions.ext_hp_mixed_reality_controller,
            vive_cosmos: extensions.htc_vive_cosmos_controller_interaction,
            touch_plus: extensions.meta_touch_controller_plus,
            touch_pro: extensions.fb_touch_controller_pro,
            // The extension says the runtime can do this; the system says whether there are eyes to
            // follow, and a source that can never be tracked is not a source.
            eye_gaze: extensions.ext_eye_gaze_interaction
                && input::eye_gaze_supported(&instance, system),
            // The eyes one at a time: the extension says the runtime can, and the system says whether
            // there are eyes to track, which is the same pair the gaze source above is built from.
            eye_tracking: extensions.fb_eye_tracking_social
                && session::eye_tracking_supported(&instance, system),
        };

        // Presence is the system's answer too: the extension says the runtime has the event, and the
        // system property says whether this device has a way to detect a wearer.
        let user_presence =
            extensions.ext_user_presence && session::user_presence_supported(&instance, system);

        // Keyboard tracking is the same pair: the extension says the runtime has the calls, and the system
        // property says whether this device has a keyboard to find.
        let keyboard_tracking =
            extensions.fb_keyboard_tracking && session::keyboard_supported(&instance, system);

        // Whether the runtime foveates on its own, asked once here rather than per session: the system
        // property is a fact about the runtime, and both the probe and every session want it.
        let foveated_rendering = session::foveated_rendering_supported(&instance, system);

        // Hand tracking is a pair too: the extension the instance was made with, and the system property
        // that says this device has hands to track. A runtime can list the extension and have no hands on
        // the headset, and the session's own answer comes from the trackers it actually got.
        let hand_tracking = extensions.ext_hand_tracking
            && instance
                .supports_hand_tracking(system)
                .unwrap_or_else(|error| {
                    log::debug!("wxr-openxr: no hand tracking support: {error:?}");
                    false
                });

        // What a session from this runtime can offer, before there is one: the extensions enabled at
        // instance creation and the system properties asked above. A session answers from the facilities
        // that actually came up; when the runtime grants everything it was asked for the two are the same
        // set, and when it drops one the session is the truthful answer.
        let mut features = wxr::Features::LAYER_QUAD;
        for (enabled, bit) in [
            (layers.cylinder, wxr::Features::LAYER_CYLINDER),
            (layers.equirect, wxr::Features::LAYER_EQUIRECT),
            (layers.cube, wxr::Features::LAYER_CUBE),
            (
                extensions.fb_display_refresh_rate,
                wxr::Features::REFRESH_RATE,
            ),
            (haptics.feedback, wxr::Features::HAPTICS),
            (haptics.pcm, wxr::Features::HAPTIC_PCM),
            (extensions.varjo_quad_views, wxr::Features::QUAD_VIEWS),
            (foveated_rendering, wxr::Features::FOVEATED_RENDERING),
            (spatial.planes, wxr::Features::PLANES),
            (spatial.anchors, wxr::Features::ANCHORS),
            (spatial.raycast, wxr::Features::HIT_TEST),
            (spatial.depth, wxr::Features::DEPTH),
            (
                extensions.khr_visibility_mask,
                wxr::Features::VISIBILITY_MASK,
            ),
            (hand_tracking, wxr::Features::HAND_TRACKING),
        ] {
            if enabled {
                features = features.union(bit);
            }
        }

        Ok(Self {
            _debug: debug,
            instance,
            system,
            views,
            max_layers,
            blends,
            prefer_hdr: false,
            layers,
            depth_layer: extensions.khr_composition_layer_depth,
            space_warp: extensions.fb_space_warp,
            refresh_rate: extensions.fb_display_refresh_rate,
            quad_views: extensions.varjo_quad_views,
            haptics,
            spatial,
            input,
            user_presence,
            keyboard_tracking,
            visibility_mask: extensions.khr_visibility_mask,
            foveated_rendering,
            features,
        })
    }

    /// The Vulkan API version the runtime needs, as `(minimum, maximum)`.
    ///
    /// This has to be asked *before* a device is made: one below the minimum is a session that cannot be
    /// created, and the maximum is what the runtime can be handed. It is the first thing a renderer does,
    /// and the reason `load` and `connect` are two calls rather than one.
    ///
    /// A session cannot be created until it has been asked, so `connect` asks it too, for an app that did not.
    /// The answer is the same either way, and only an app can *act* on it - which is what this call is for.
    pub fn requirements(&self) -> Result<(xr::Version, xr::Version), Error> {
        let requirements = self
            .instance
            .graphics_requirements::<xr::Vulkan>(self.system)
            .map_err(|error| Error::runtime("ask the graphics requirements", error))?;
        Ok((
            requirements.min_api_version_supported,
            requirements.max_api_version_supported,
        ))
    }

    /// Ask for an HDR swapchain when the runtime offers one.
    ///
    /// Off by default, and it has to be asked for: an HDR image is drawn with values above one, so a scene that
    /// is not built for it clips where it would have looked brighter. Turning this on is half of that decision
    /// and the tone map is the other half, which is the app's - which is why it is a choice and not a default.
    ///
    /// It changes the format `images` reports, and a renderer builds its pipeline from that.
    pub fn prefer_hdr(&mut self, prefer: bool) {
        self.prefer_hdr = prefer;
    }

    /// The gamut the display itself was built for, which is `XrSystemColorSpacePropertiesFB` chained to
    /// `xrGetSystemProperties`.
    ///
    /// This is the gamut to author colours in when they have to land as authored; a frame is *labelled* with
    /// one through `set_color_space` on the session instead, and the two answers need not be the same. `None`
    /// when the runtime was not made with `XR_FB_color_space` or would not answer - a display whose gamut
    /// this crate cannot name is not a display without one.
    pub fn native_color_space(&self) -> Option<ColorSpace> {
        session::native_color_space(&self.instance, self.system)
    }

    /// The size the runtime recommends for each eye, which is what a swapchain is made at.
    pub fn recommended_extent(&self) -> wxr::Extent2d {
        wxr::Extent2d::new(
            self.views[0].recommended_image_rect_width,
            self.views[0].recommended_image_rect_height,
        )
    }
}

impl wxr::Backend for OpenXr {
    type Device = Device;
    type Session = OpenXrSession;

    /// The extensions the runtime listed and the system properties asked at load, as the capability bits a
    /// session would report. A provider the runtime refuses when the session is made can still leave the
    /// session with less, which is the caveat the trait's probe names.
    fn probe(&self) -> wxr::Features {
        self.features
    }

    /// The blend mode is the app's to choose each frame, and the mode it asked for decides which of the
    /// runtime's supported modes this backend puts in `xrEndFrame` - see `blend_for`. The mode is a
    /// preference and not a switch: a display that cannot be see-through still gets a session.
    fn connect(&self, device: Device, mode: wxr::SessionMode) -> Result<OpenXrSession, wxr::Error> {
        let blend = blend_for(&self.blends, mode);
        OpenXrSession::new(self, &device, blend).map_err(wxr::Error::from)
    }
}
