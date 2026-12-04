//! What ARKit says about the room and its contents, read on demand.
//!
//! Everything here is a pull: a caller asks, this session asks ARKit, and the answer is that call's. None of
//! it is cached, because ARKit re-traces a room as it learns more about it - a stale copy of a wall that
//! moved is the one thing the core's `Plane` and `Mesh` are meant not to be. The modules beside this one
//! hold the providers and their handlers; this holds the questions a frame puts to them, kept apart so that
//! the module that starts every provider does not also have to be the one that reads every answer.

use std::ffi::c_void;

use objc2_ar_kit::{
    ar_mesh_anchors_t, ar_plane_anchors_t, ar_plane_detection_provider_t,
    ar_scene_reconstruction_provider_t,
};

use super::mesh::collect_mesh;
use super::plane::collect_plane;
use super::region::Regions;
use super::{
    ArKit, Barcode, Barcodes, Camera, CameraFormat, CameraFrame, CameraRegion, CameraRegionError,
    Fidelity, FieldOfViewAnchor, Images, Objects, TrackedImage, TrackedObject,
};

impl ArKit {
    /// Whether a plane provider came up and the room's permission was not refused, which is what `features`
    /// asks.
    pub fn has_planes(&self) -> bool {
        self.planes.is_some() && self.permits(wxr::Features::PLANES)
    }

    /// The surfaces ARKit is tracking, which is where `planes` gets them.
    ///
    /// A copy and not a cache: the anchors are read fresh each call, because a plane is re-tracked as ARKit
    /// learns more about the room and a stale copy is the one thing the core's `Plane` is meant not to be.
    pub fn planes(&self) -> Vec<wxr::Plane> {
        let Some(planes) = &self.planes else {
            return Vec::new();
        };
        // SAFETY: the provider is live, and the enumerator only reads the anchors it is handed.
        unsafe {
            let anchors = ar_plane_detection_provider_t::all_plane_anchors(&planes.provider);
            let mut out = Vec::new();
            let context = std::ptr::from_mut(&mut out).cast::<c_void>();
            ar_plane_anchors_t::enumerate_anchors_f(&anchors, context, collect_plane);
            out
        }
    }

    /// Whether scene reconstruction came up and the room's permission was not refused, which is what
    /// `features` asks and what `meshes` answers with.
    pub fn has_meshes(&self) -> bool {
        self.meshes.is_some() && self.permits(wxr::Features::MESH)
    }

    /// The room's triangles, which is where `meshes` gets them.
    ///
    /// A copy and not a cache, for the same reason `planes` is one: ARKit re-traces a room as it learns more
    /// about it, and a stale copy of a wall that moved is the one thing a mesh is meant not to be.
    pub fn meshes(&self) -> Vec<wxr::Mesh> {
        let Some(meshes) = &self.meshes else {
            return Vec::new();
        };
        // SAFETY: the provider is live, and the enumerator only reads the anchors it is handed.
        unsafe {
            let anchors = ar_scene_reconstruction_provider_t::all_mesh_anchors(&meshes.provider);
            let mut out = Vec::new();
            let context = std::ptr::from_mut(&mut out).cast::<c_void>();
            ar_mesh_anchors_t::enumerate_anchors_f(&anchors, context, collect_mesh);
            out
        }
    }

    /// Whether the room's light can be estimated: the provider is up, its permission was not refused, and
    /// it is not a promise of a photograph - a room ARKit cannot see well enough to light answers with no
    /// intensity and zero harmonics.
    pub fn has_light(&self) -> bool {
        self.lights.is_some() && self.permits(wxr::Features::LIGHT_ESTIMATION)
    }

    /// What the room's light is, or `None` for the frames before ARKit has seen a lit one.
    ///
    /// A copy, like every other read here, and the cheapest thing in this file to call: the projection
    /// happened on ARKit's queue when the photograph arrived, and all this does is take a lock.
    pub fn light(&self) -> Option<wxr::LightEstimate> {
        self.lights.as_ref()?.estimate()
    }

    /// Where the probe that produced that estimate is, in ARKit's world, or `None` when there is no estimate.
    ///
    /// The space the light is in, and not an extra reading: [`ArKit::light`] and this are two halves of one
    /// photograph, so a session that has one has the other. A caller turns the direction with it, which is
    /// what makes a directional light usable in a scene ARKit's world origin is not the frame of.
    pub fn light_probe_pose(&self) -> Option<wxr::Pose> {
        self.lights.as_ref()?.probe_pose()
    }

    /// Whether the provider for device fit came up, which is what `features` asks and what `device_fit`
    /// answers.
    ///
    /// No permission is consulted, and this is the one bit here that is not: the provider has a required
    /// authorization type of its own, but asking for it is another visionOS 27 call that a system without
    /// the provider would not survive - and a refused provider reports nothing, which the core's `Unknown`
    /// already means.
    pub fn has_device_fit(&self) -> bool {
        self.fidelity.is_some()
    }

    /// Where the wearer's eyes sit in the display's range, or `Unknown` for a system that cannot say.
    pub fn device_fit(&self) -> wxr::DeviceFit {
        self.fidelity
            .as_ref()
            .map_or(wxr::DeviceFit::Unknown, Fidelity::fit)
    }

    /// Whether the field of view the app promised was seen in full, or `None` when it promised none.
    ///
    /// Separate from [`ArKit::device_fit`] because it answers a different question: the fit is where the eyes
    /// are, and this is whether the region the app said it would draw was actually shown. Both come from the
    /// same provider and the same measurement.
    pub fn field_of_view_valid(&self) -> Option<bool> {
        self.fidelity.as_ref()?.field_of_view_valid()
    }

    /// The boundary each eye had, or `None` before ARKit reports one.
    ///
    /// A promise that was never made has no boundary, so this is also `None` for a session that configured no
    /// field of view - which is the same shape as the fit being asked of a device with no provider.
    pub fn field_of_view_anchor(&self) -> Option<FieldOfViewAnchor> {
        self.fidelity.as_ref()?.field_of_view_anchor()
    }

    /// Whether barcode detection came up, which is a question about the device rather than about a frame:
    /// the provider is made once and stays.
    pub fn has_barcodes(&self) -> bool {
        self.barcodes.is_some()
    }

    /// The barcodes ARKit can see, read fresh each call.
    ///
    /// A copy like [`planes`](ArKit::planes) and [`meshes`](ArKit::meshes), but from a set this backend keeps
    /// rather than a provider it asks: barcode detection pushes its anchors through an update handler and has
    /// no "all anchors" call, so the handler is where the set comes from and this is the frame's copy of it.
    pub fn barcodes(&self) -> Vec<Barcode> {
        self.barcodes.as_ref().map_or_else(Vec::new, Barcodes::all)
    }

    /// Whether image tracking came up, which is a question about the device and the app's resource group
    /// rather than about a frame: the provider is made once and stays.
    pub fn has_image_tracking(&self) -> bool {
        self.images.is_some()
    }

    /// Whether the camera stream came up, which is a question about the device and the app's entitlement.
    pub fn has_camera(&self) -> bool {
        self.camera.is_some()
    }

    /// The format the camera provider was set up with, or `None` when the camera did not come up.
    ///
    /// The format is chosen from the device's own list, so this is the only way an app can know the size and
    /// rate it will get: asking for a particular one is not something this backend offers.
    pub fn camera_format(&self) -> Option<CameraFormat> {
        self.camera.as_ref().map(Camera::format)
    }

    /// The newest camera frame, or `None` when none has arrived since the last call.
    ///
    /// A take rather than a copy: the buffer is handed to the caller, and a frame nobody read is dropped
    /// when the next one arrives rather than kept.
    pub fn camera_frame(&self) -> Option<CameraFrame> {
        self.camera.as_ref()?.frame()
    }

    /// Whether the camera region provider came up, which is a question about the device and the app's
    /// entitlement rather than about a frame.
    pub fn has_camera_regions(&self) -> bool {
        self.regions.is_some()
    }

    /// The rectangles the camera is watching, with whatever picture has arrived, in id order.
    ///
    /// A take like [`ArKit::camera_frame`]: a picture handed out here is one the next call does not answer
    /// again, and a picture nobody read is released when the next one arrives. A region whose add ARKit
    /// refused is left out; [`ArKit::camera_region_error`] is where its reason is.
    pub fn camera_regions(&self) -> Vec<CameraRegion> {
        self.regions.as_ref().map_or_else(Vec::new, Regions::all)
    }

    /// Why ARKit refused a region, or `None` when it did not.
    pub fn camera_region_error(&self, id: u32) -> Option<CameraRegionError> {
        self.regions.as_ref()?.error(id)
    }

    /// Whether the object tracker's provider has been made, which happens after the asynchronous reference
    /// loads have all answered.
    pub fn has_object_tracking(&self) -> bool {
        self.objects.as_ref().is_some_and(Objects::is_running)
    }

    /// Whether ARKit accepted the display-rate request for the session's reference objects.
    ///
    /// False for a session that tracks no objects, one that did not ask - the default rate is ARKit's own -
    /// and one too old to have the option. It is ARKit's answer to the configuration it was given, not the
    /// request repeated, which is why it is asked rather than remembered as this crate's flag.
    pub fn objects_high_frame_rate(&self) -> bool {
        self.objects.as_ref().is_some_and(Objects::high_frame_rate)
    }

    /// The reference objects ARKit recognises, read fresh each call.
    ///
    /// `&mut self` because the provider is made here: a configuration names its references at creation, so
    /// the first call after the loads finish builds it and runs the session with it.
    pub fn tracked_objects(&mut self) -> Vec<TrackedObject> {
        let Some(objects) = &mut self.objects else {
            return Vec::new();
        };
        let Some(provider) = objects.provider(&self._session, &self._providers) else {
            return Vec::new();
        };
        Objects::all(provider)
    }

    /// The images ARKit recognises, read fresh each call.
    ///
    /// A copy like [`barcodes`](ArKit::barcodes), but from a provider that has an "all anchors" call rather
    /// than from a set this backend keeps: the provider is asked and the answer is this frame's.
    pub fn tracked_images(&self) -> Vec<TrackedImage> {
        self.images.as_ref().map_or_else(Vec::new, Images::all)
    }
}
