//! ARKit's session, and the providers this leg asks it for.
//!
//! One session, because a session is what holds the authorization and the providers: world tracking for
//! where the head is, hand tracking for where the hands are, accessory tracking for where the controllers
//! are, and the two that describe the room - planes, which are the surfaces ARKit recognised, and scene
//! reconstruction, which is the triangles. The declarations come from the generated `objc2-ar-kit` crate -
//! ARKit read from the SDK that has its visionOS C module - and only the functions whose signature *carries*
//! a `simd` type stay hand-written in [`crate::sys`], because `objc2`'s translator cannot express one.
//! Everything else here is ownership: `Retained` is the `+1` every `create` returns and the `ar_release`
//! that used to be written out by hand.
//!
//! **World tracking** is what makes a pose mean somewhere. Without it every pose a compositor reports is
//! relative to the device and the scene follows the wearer instead of staying where it was put; with it
//! there is an origin fixed where the session began, which is exactly the core's [`wxr::SpaceKind::Local`].
//! What is *not* here is a floor: ARKit's origin is not a plane, so `LocalFloor` stays refused rather than a
//! scene being put at eye height.
//!
//! **Hand tracking** is the input on this platform, and it is a skeleton rather than a palm - which is worth
//! saying plainly, because this backend's own documentation once said the opposite. The C API does give
//! joint transforms: `ar_hand_anchor_get_hand_skeleton` hands over a skeleton, `ar_hand_skeleton_get_joint_named`
//! hands back a joint of it, and that joint's `ar_skeleton_joint_get_anchor_from_joint_transform` is where it
//! is. What made it look absent is that the transform returns a `simd_float4x4` by value, which `objc2`'s
//! translator cannot express, so the generated crate binds the joint's index and parent and leaves the
//! transform undeclared. The module `skeleton` is where that transform is read, through [`crate::sys`]'s
//! shim.
//!
//! A hand is therefore a place, an orientation and twenty-five joints - see [`ArKit::hand`]. The one
//! thing still absent is a *pinch*: ARKit's C surface reports joint poses and not the discrete pinch state
//! its Swift API has, so a game that wants one derives it from the thumb tip and index tip, which is what
//! those joints are there for.
//!
//! **The room comes in two resolutions, and both are here.** The plane provider is the surfaces ARKit
//! recognised - [`ArKit::planes`], with [`planes_are_supported`] as the question of whether the device can -
//! and scene reconstruction is the same provider shape one level down: [`ArKit::meshes`] is the triangles
//! themselves, each with what ARKit says it is. Two providers on the platform and two bits in the core, so a
//! session can have either without the other. [`wxr::Session::anchor`] is the world rather than the room: a
//! world anchor is made through the world-tracking provider, which is what [`ArKit::add_anchor`] does - and
//! [`ArKit::restore_anchor`] is the other half of that, a name from an earlier run found again or forgotten.
//!
//! **A ray is the room asked a different question.** ARKit's C surface has no raycast, but the room above is
//! the geometry a cast needs: [`ArKit::cast`] intersects a ray with the triangles and the rectangles and
//! answers with the nearest, which is [`wxr::Session::hit_test_source`] served without a provider - at the
//! cost of the room being as it was last traced rather than as it is this instant.
//!
//! **Three trackers read marks rather than shapes.** Barcodes read what a label says ([`ArKit::barcodes`]),
//! images find a printed picture by name ([`ArKit::tracked_images`]), and reference objects find a scanned
//! thing ([`ArKit::tracked_objects`]). The first two are providers made before the session runs, like the
//! room's; the third loads its references asynchronously and makes its provider on the first frame that can
//! name them. None of the three has a word in the core, so all are backend-inherent - and all three answer
//! where the thing is, not what it means.
//!
//! **The room's light is a third description of it, and the only one here that is not a shape.** ARKit's
//! environment probe photographs the room as a cubemap and pushes it over on a queue of its own; the core
//! asks for nine spherical harmonics and a brightest direction once a frame. [`ArKit::light`] is that
//! mismatch and everything under it - an adapter from push to pull, a projection from a cubemap to
//! order-two harmonics, and a conversion out of P3 - with the arithmetic kept apart from the API on
//! purpose, because none of it can be checked without deciding first which half is which.
//!
//! **Foveation is the layer's decision and the renderer's arithmetic.** The compositor does foveation -
//! `cp_layer_renderer_capabilities_supports_foveation` says whether,
//! `cp_layer_renderer_configuration_set_foveation_enabled` turns it on - but it is a *boolean chosen when the
//! layer is configured*, in Swift, before this session exists. The drawing it saves comes from the
//! `MTLRasterizationRateMap` a drawable hands over (`cp_drawable_get_rasterization_rate_map`), which every pass
//! drawn into that image has to carry: this backend hands the map to the renderer
//! ([`wxr_render::Import::target_rate_map`]) and wgpu's Metal backend sets it from the texture it wraps. So
//! [`wxr::Session::set_foveation`] says where the switch is rather than flipping it - the app configures the
//! layer, and the renderer draws into the image the compositor handed over.
//!
//! **The eyes are a measurement too.** The compositor knows where each eye's view is for the frame it is
//! about to show; ARKit knows how the two viewports sit on the head, and its stereo properties provider
//! answers with a transform per eye in the device's own space ([`ArKit::viewpoints`]). The frame's views
//! are the pose an app draws with and the viewpoints are the optics behind it, so the two are kept apart
//! rather than one being derived from the other.
//!
//! Tracking is allowed to fail. A refused provider - usually a missing `NSWorldSensingUsageDescription` -
//! leaves the scene head-locked and the hands absent, both of which still draw, so everything here comes
//! back as an `Option` rather than as an error to stop a frame over. A refusal and an absence are the same
//! `None` from up here, which is what `authorization` is for: ARKit says which of the two it is, and a
//! refused provider stops counting towards [`wxr::Session::features`] once it does.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_data_provider_t, ar_data_providers_t, ar_hand_anchor_t, ar_hand_tracking_configuration_t,
    ar_hand_tracking_provider_t, ar_plane_detection_configuration_t, ar_plane_detection_provider_t,
    ar_scene_reconstruction_configuration_t, ar_scene_reconstruction_provider_t, ar_session_t,
    ar_trackable_anchor_t, ar_world_anchor_t,
};

pub(crate) mod accessory;
mod anchor;
mod authorization;
mod barcode;
mod camera;
mod fidelity;
mod fov;
mod hit;
mod image;
mod light;
mod mesh;
mod object;
mod persistence;
mod plane;
mod queries;
mod region;
mod room;
mod skeleton;
mod stereo;
mod world;

use accessory::Accessories;
pub use accessory::AccessoryId;
use authorization::Permissions;
use barcode::Barcodes;
use camera::Camera;
pub use fov::{FieldOfView, FieldOfViewAnchor, Preset};

use fidelity::Fidelity;
use image::Images;
use light::Lights;
use object::Objects;
use persistence::{Listing, Waiting};
use region::Regions;
use room::Rooms;
use stereo::Stereo;
pub use stereo::Viewpoints;
pub use world::Device;
use world::World;

pub use barcode::{Barcode, Symbologies};
pub use camera::{
    CameraFormat, CameraFrame, CameraPosition, CameraSample, CameraType, Rectification,
};
pub use image::TrackedImage;
pub use object::TrackedObject;
pub use region::{CameraEnhancement, CameraRegion, CameraRegionError, CameraRegionImage};
pub use room::{Room, RoomSurface};
pub use skeleton::HandFidelity;

/// Reinterpret a concrete provider as the `ar_data_provider_t` a collection takes.
///
/// `objc2`'s generator gives every opaque ARKit handle its own type and does not model which is a subtype of
/// which, but the C header declares the concrete providers as `ar_data_provider_t` subclasses and hands over
/// the same pointer. This is that declaration, made explicit rather than assumed.
///
/// # Safety
///
/// `provider` must be one of ARKit's provider objects, all of which begin with an `ar_data_provider_t`.
unsafe fn as_data_provider<T>(provider: &Retained<T>) -> &ar_data_provider_t {
    // The pointer to hand over is the object the `Retained` holds, not the address of the `Retained`
    // variable that holds it - ARKit retains the object, so a handle's address is not its object. The
    // deref goes through `Retained` to the object, and the address of that is the object pointer.
    // SAFETY: the caller guarantees the object begins with an `ar_data_provider_t`.
    unsafe { &*std::ptr::from_ref(&**provider).cast::<ar_data_provider_t>() }
}

/// Reinterpret an anchor as the `ar_trackable_anchor_t` the tracked query takes, by the same rule.
///
/// # Safety
///
/// `anchor` must be an ARKit anchor that conforms to `OS_ar_trackable_anchor`.
unsafe fn as_trackable_anchor<T>(anchor: &Retained<T>) -> &ar_trackable_anchor_t {
    // As above: the object the `Retained` holds, not the address of the handle.
    // SAFETY: the caller guarantees the object begins with an `ar_trackable_anchor_t`.
    unsafe { as_trackable(&**anchor) }
}

/// The same for an anchor the runtime hands over as a borrow, which is how the enumerators carry a plane or a
/// mesh.
///
/// # Safety
///
/// `anchor` must be an ARKit anchor that conforms to `OS_ar_trackable_anchor`.
pub(super) unsafe fn as_trackable<T>(anchor: &T) -> &ar_trackable_anchor_t {
    // SAFETY: the caller guarantees the object begins with an `ar_trackable_anchor_t`.
    unsafe { &*std::ptr::from_ref(anchor).cast::<ar_trackable_anchor_t>() }
}

/// Whether an anchor the runtime is enumerating is tracked this frame.
///
/// # Safety
///
/// `anchor` must be a live ARKit anchor that conforms to `OS_ar_trackable_anchor`.
pub(super) unsafe fn is_tracked<T>(anchor: &T) -> bool {
    // SAFETY: the caller guarantees both the live anchor and its conformance.
    unsafe { ar_trackable_anchor_t::is_tracked(as_trackable(anchor)) }
}

/// Hand tracking: the provider and an anchor for each hand.
struct Hands {
    provider: Retained<ar_hand_tracking_provider_t>,
    left: Retained<ar_hand_anchor_t>,
    right: Retained<ar_hand_anchor_t>,
}

/// Plane detection: the provider whose anchors are the surfaces, read fresh each time they are asked for.
struct Planes {
    provider: Retained<ar_plane_detection_provider_t>,
}

/// Scene reconstruction: the provider whose anchors are the room's triangles.
///
/// The third provider, and the reason the core has [`wxr::Session::meshes`] as well as `planes`: a plane is a
/// surface ARKit recognised and a mesh is the surface itself. The shape is the plane provider's exactly - ask
/// for the anchors, read them - which is what makes this a leg rather than a rework.
struct Meshes {
    provider: Retained<ar_scene_reconstruction_provider_t>,
}

/// ARKit, with whichever providers came up.
pub struct ArKit {
    /// Kept for its lifetime: stopping the session would stop the providers with it.
    _session: Retained<ar_session_t>,
    /// The collection the session was run with. The session retains it; this holds it so that the providers
    /// cannot be released before the session has been told.
    _providers: Retained<ar_data_providers_t>,
    world: Option<World>,
    hands: Option<Hands>,
    planes: Option<Planes>,
    meshes: Option<Meshes>,
    /// Light estimation, and the one provider here that describes the room by its light rather than its
    /// shape. Separate from the two above for the same reason they are separate from each other: a session
    /// can trace a room as triangles without ever being able to photograph it.
    lights: Option<Lights>,
    /// Where the wearer's eyes sit in the display's range, and the only provider here that describes the
    /// wearer rather than the room. Absent on every system before visionOS 27, and on a device whose
    /// provider says it is not supported.
    fidelity: Option<Fidelity>,
    /// Where the controllers are. Unlike every other provider this one is made once a controller has
    /// loaded, because its configuration names the accessories it tracks.
    accessories: Option<Accessories>,
    /// What the room's barcodes say and where they are. Unlike the accessories this one is made before the
    /// session runs and never grows afterwards: a configuration names the symbologies to look for, and the
    /// answer is every one the binding knows.
    barcodes: Option<Barcodes>,
    /// The rooms ARKit has traced, which group the planes and meshes above by the room they are in. Made
    /// before the session runs like the barcodes, and read on demand rather than pushed.
    rooms: Option<Rooms>,
    /// The reference images ARKit recognises, when the app named the resource group they are shipped in. Made
    /// before the session runs like the barcodes and the rooms, and read on demand rather than pushed.
    images: Option<Images>,
    /// The scanned objects ARKit recognises, when the app named the reference objects it ships. The loads are
    /// asynchronous, so the provider is made on the first query after the last one answers.
    objects: Option<Objects>,
    /// Where the two eyes are on the head, when the device describes its optics. A pull, like the rooms:
    /// nothing here is pushed and nothing has to be kept in step with a frame.
    stereo: Option<Stereo>,
    /// The camera, when the app asked for it. A push provider, read through the mailbox its handler fills.
    camera: Option<Camera>,
    /// The rectangles of the room the camera is watching. Made beside the camera and on the same request,
    /// because they share its entitlement and because a region does nothing until one is added.
    regions: Option<Regions>,
    /// What ARKit says this app is allowed to see, which is not the same question as which providers came
    /// up: a wearer who refused the room's permission leaves a provider in place that never answers.
    permissions: Permissions,
    /// The world anchors this session made, by the name the core carries: an anchor is a handle, and
    /// the handle has to be able to find the object again.
    anchors: HashMap<u32, Retained<ar_world_anchor_t>>,
    next_anchor: u32,
    /// The runtime names this session has been asked about, which is what makes a place one to keep: an
    /// anchor the app never asked the name of is removed when its handle goes, and one it did is left where
    /// ARKit persists it. The core says as much of [`wxr::Session::release_anchor`] - it gives the handle
    /// back and leaves the name - and this is the set that says which names there are.
    named: HashSet<wxr::AnchorId>,
    /// Names asked for from an earlier run whose copy completion has not answered yet, by slot. A slot here
    /// is a handle that exists and has no anchor behind it - the same state a just-created anchor is in.
    waiting: HashMap<u32, Waiting>,
    /// The mailbox a copy completion fills, which is leaked because the completion may run after this
    /// session is gone.
    listing: &'static Mutex<Listing>,
}

impl ArKit {
    /// Start a session with the providers this device supports, or `None` if it gave none of them.
    ///
    /// `image_group` is the resource group the app's reference images are in, or `None` for a session that
    /// does not track images. There is no default: a group name is the app's to choose. `objects` is the
    /// names of the reference objects to load, or an empty slice for a session that tracks none, and
    /// `high_frame_rate_objects` asks those references for the display's rate where the system has that
    /// option. `camera` asks for the camera frame provider, which needs an enterprise entitlement to deliver
    /// anything, and brings up the region provider on the same entitlement - it watches rectangles of the
    /// room on request and does nothing until one is added. `field_of_view` is the region the app promises its display shows, which
    /// the fidelity provider checks against the optics; `None` promises nothing and asks only about the fit.
    pub fn new(
        image_group: Option<&str>,
        objects: &[String],
        high_frame_rate_objects: bool,
        camera: bool,
        field_of_view: Option<&FieldOfView>,
    ) -> Option<Self> {
        // SAFETY: each `new` returns a `Retained` - ARKit's creators are non-null by the header - and the
        // providers are handed to the session, which retains them.
        unsafe {
            let session = ar_session_t::new();
            let providers = ar_data_providers_t::new();

            let world = Self::start_world(&providers);
            let hands = Self::start_hands(&providers);
            let planes = Self::start_planes(&providers);
            let meshes = Self::start_meshes(&providers);
            let lights = Lights::start(&providers);
            let fidelity = Fidelity::start(&providers, field_of_view);
            let accessories = Accessories::start();
            let barcodes = Barcodes::start(&providers);
            let rooms = Rooms::start(&providers);
            let images = image_group.and_then(|group| Images::start(&providers, group));
            let objects = Objects::start(objects, high_frame_rate_objects);
            let stereo = Stereo::start(&providers);
            let (camera, regions) = if camera {
                (Camera::start(&providers), Regions::start(&providers))
            } else {
                (None, None)
            };
            // None of the fourteen is the only way there is no session. A device that can see the room or its
            // light but not track a head still has something to describe, and dropping the session because
            // the two providers this backend happens to need for a pose failed would throw that away too.
            if world.is_none()
                && hands.is_none()
                && planes.is_none()
                && meshes.is_none()
                && lights.is_none()
                && fidelity.is_none()
                && accessories.is_none()
                && barcodes.is_none()
                && rooms.is_none()
                && images.is_none()
                && objects.is_none()
                && stereo.is_none()
                && camera.is_none()
                && regions.is_none()
            {
                return None;
            }

            // The session retains the collection, so this is the last this code has to think about it.
            ar_session_t::run(&session, &providers);
            // Asked of a session that is going rather than one about to: ARKit answers on a queue of its
            // own either way, so this only decides whether the question is put to a session that ran.
            let permissions = Permissions::start(&session);
            Some(Self {
                _session: session,
                _providers: providers,
                world,
                hands,
                planes,
                meshes,
                lights,
                fidelity,
                accessories,
                barcodes,
                rooms,
                images,
                objects,
                stereo,
                camera,
                regions,
                permissions,
                anchors: HashMap::new(),
                next_anchor: 0,
                named: HashSet::new(),
                waiting: HashMap::new(),
                // Leaked for the reason every handler context here is: a copy completion can run after this
                // session has been dropped, and there is no point at which ARKit says it is finished with a
                // callback. The mailbox is the one thing the callback touches, so it has to outlive it.
                listing: Box::leak(Box::new(Mutex::new(Listing::default()))),
            })
        }
    }

    /// # Safety
    ///
    /// `providers` must be a live collection.
    unsafe fn start_hands(providers: &ar_data_providers_t) -> Option<Hands> {
        // SAFETY: as above. Support is asked first, because a provider on a device that has none is a
        // provider whose every query fails.
        unsafe {
            if !ar_hand_tracking_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_hand_tracking_configuration_t::new();
            let provider = ar_hand_tracking_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            let left = ar_hand_anchor_t::new();
            let right = ar_hand_anchor_t::new();
            Some(Hands {
                provider,
                left,
                right,
            })
        }
    }

    /// # Safety
    ///
    /// `providers` must be a live collection.
    unsafe fn start_planes(providers: &ar_data_providers_t) -> Option<Planes> {
        // SAFETY: as above. Support is asked first, because a provider on a device that has none is a
        // provider whose every query fails.
        unsafe {
            if !ar_plane_detection_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_plane_detection_configuration_t::new();
            plane::align(&configuration);
            let provider = ar_plane_detection_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            Some(Planes { provider })
        }
    }

    /// # Safety
    ///
    /// `providers` must be a live collection.
    unsafe fn start_meshes(providers: &ar_data_providers_t) -> Option<Meshes> {
        // SAFETY: as above. Support is asked first, because a provider on a device that has none is a
        // provider whose every query fails.
        unsafe {
            if !ar_scene_reconstruction_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_scene_reconstruction_configuration_t::new();
            mesh::classify(&configuration);
            let provider = ar_scene_reconstruction_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            Some(Meshes { provider })
        }
    }

    /// Stop the data providers, which is `ar_session_stop`: an app that is finished should not leave the
    /// camera and the sensors running until its process exits. The session and its providers stay alive until
    /// this value is dropped - stopping is not releasing - so every query still answers, with no new data.
    pub fn stop(&mut self) {
        // SAFETY: the session is the one this value holds. Stopping it twice is avoided by the session's own
        // `stopped` flag rather than here, because this is also the only way to say "no more frames".
        unsafe { ar_session_t::stop(&self._session) };
    }

    /// What ARKit has decided about `feature`'s permission - see [`wxr::Authorization`].
    ///
    /// A capability this session serves is `NotDetermined` until the query answers, which is a frame or two
    /// of "nobody has said no yet" rather than a refusal.
    pub fn authorization(&self, feature: wxr::Features) -> wxr::Authorization {
        self.permissions.of(feature)
    }

    /// Ask ARKit to put its permission question up for `feature`, which is what an app does when
    /// [`ArKit::authorization`] says `NotDetermined` and it needs the capability now.
    ///
    /// The answer is not returned: it arrives on a queue of ARKit's own and lands in the slot
    /// [`ArKit::authorization`] reads, so a frame loop sees the change without waiting. A feature no
    /// provider gates asks nothing, and an answer the wearer already gave is reported again without a
    /// second prompt.
    pub fn request_authorization(&self, feature: wxr::Features) {
        self.permissions.request(&self._session, feature);
    }

    /// Whether this session's providers for `feature` are worth counting: they came up and the wearer has
    /// not refused them.
    ///
    /// `NotDetermined` counts as permitted, which is deliberate - the question is the platform's to put,
    /// and a capability that dropped out of [`wxr::Session::features`] because nobody had answered yet
    /// would make an app that reads the set once watch it flicker.
    fn permits(&self, feature: wxr::Features) -> bool {
        self.authorization(feature) != wxr::Authorization::Denied
    }
}

/// Whether the platform reports that plane detection is supported.
pub fn planes_are_supported() -> bool {
    unsafe { objc2_ar_kit::ar_plane_detection_provider_t::is_supported() }
}

/// The capabilities this device's ARKit reports it can provide, asked without a session and without a
/// permission.
///
/// One bit per provider that [`ArKit::new`] would start on this device: planes, meshes, hit testing (either
/// shape), light estimation, hand tracking, world anchors and device fit. It is what
/// [`wxr::Backend::probe`](wxr::Backend::probe) turns into a backend's answer for the room's half; what it
/// cannot say is whether the wearer will allow a provider or whether a provider comes up on a session, and
/// only a session's [`wxr::Authorization`] and [`wxr::Session::features`] can answer that.
pub fn supported_features() -> wxr::Features {
    // SAFETY: each question takes no arguments and has no preconditions.
    let (planes, meshes) = unsafe {
        (
            ar_plane_detection_provider_t::is_supported(),
            ar_scene_reconstruction_provider_t::is_supported(),
        )
    };
    let mut features = wxr::Features::NONE;
    if planes {
        features = features.union(wxr::Features::PLANES);
    }
    if meshes {
        features = features.union(wxr::Features::MESH);
    }
    if planes || meshes {
        features = features.union(wxr::Features::HIT_TEST);
    }
    if Lights::is_supported() {
        features = features.union(wxr::Features::LIGHT_ESTIMATION);
    }
    // SAFETY: the question takes no arguments and has no preconditions.
    if unsafe { ar_hand_tracking_provider_t::is_supported() } {
        features = features.union(wxr::Features::HAND_TRACKING);
    }
    // SAFETY: the question takes no arguments and has no preconditions.
    if unsafe { objc2_ar_kit::ar_world_tracking_provider_t::is_supported() } {
        features = features.union(wxr::Features::ANCHORS);
    }
    if Fidelity::is_supported() {
        features = features.union(wxr::Features::DEVICE_FIT);
    }
    features
}
