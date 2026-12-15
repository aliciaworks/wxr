//! The read-only answers a session gives that are not a `Session` method.
//!
//! The core has no word for "is the origin fixed", for a barcode or for a room, so these are
//! backend-inherent and live here rather than in the trait. They are `&self` reads - questions a frame asks that change no state -
//! and they are in a file of their own because `session` is at the size limit, not because they are a layer.

use wxr::glam::Vec2;

use super::AppleSession;
use crate::arkit::{
    ArKit, Barcode, CameraEnhancement, CameraFormat, CameraFrame, CameraRegion, CameraRegionError,
    HandFidelity, Room, TrackedImage, TrackedObject,
};

impl AppleSession {
    /// How finely ARKit is tracking one hand, when the platform has an answer.
    ///
    /// `None` is a session with no hand provider, an [`wxr::Handedness::Unknown`] source, a system older
    /// than visionOS 26, or a provider whose latest anchors cannot be read yet. The answer is ARKit's
    /// readback rather than a request, so a hand the runtime is tracking at the baseline reads as
    /// [`HandFidelity::Nominal`] even on a device that can do better.
    pub fn hand_fidelity(&self, handedness: wxr::Handedness) -> Option<HandFidelity> {
        self.arkit.as_ref()?.hand_fidelity(handedness)
    }

    /// Whether ARKit gave this session a world to put things in, as opposed to one that follows the wearer.
    pub fn is_world_tracked(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::is_world_tracked)
    }

    /// Whether barcode detection came up, which is a property of the device and not of a frame.
    pub fn has_barcodes(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_barcodes)
    }

    /// The barcodes ARKit can see this frame, or an empty list on a device without barcode detection.
    ///
    /// A copy, like every other anchor read here: the pose moves with the head, and a stale copy of a label
    /// is a rectangle drawn where the label used to be.
    pub fn barcodes(&self) -> Vec<Barcode> {
        self.arkit.as_ref().map_or_else(Vec::new, ArKit::barcodes)
    }

    /// Whether image tracking came up, which is a property of the device and of the app's resource group
    /// rather than of a frame.
    pub fn has_image_tracking(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_image_tracking)
    }

    /// The images ARKit recognises this frame, or an empty list on a session that tracks none.
    ///
    /// A copy like [`Self::barcodes`]: the pose moves with the head, and a stale copy of a poster is a model
    /// drawn where the poster used to be.
    pub fn tracked_images(&self) -> Vec<TrackedImage> {
        self.arkit
            .as_ref()
            .map_or_else(Vec::new, ArKit::tracked_images)
    }

    /// Whether the camera stream came up, which is a property of the device and the app's entitlement.
    pub fn has_camera(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_camera)
    }

    /// The format the camera provider was set up with, or `None` when the camera did not come up.
    ///
    /// Read once at start and copied since: the device's list is what chose it, so this is how an app learns
    /// the size, rate and pixel format it is being handed.
    pub fn camera_format(&self) -> Option<CameraFormat> {
        self.arkit.as_ref()?.camera_format()
    }

    /// The newest camera frame, or `None` when none has arrived since the last call.
    ///
    /// A take, not a copy: the caller owns the pixel buffer, and an unread frame is dropped when a newer one
    /// arrives.
    pub fn camera_frame(&self) -> Option<CameraFrame> {
        self.arkit.as_ref()?.camera_frame()
    }

    /// Whether the camera region provider came up, which is a property of the device and the app's
    /// entitlement rather than of a frame.
    pub fn has_camera_regions(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_camera_regions)
    }

    /// The rectangles the camera is watching, with whatever picture has arrived.
    ///
    /// A take like [`Self::camera_frame`]: a picture handed out here is one the next call does not answer
    /// again, and one nobody read is released when the next arrives.
    pub fn camera_regions(&self) -> Vec<CameraRegion> {
        self.arkit
            .as_ref()
            .map_or_else(Vec::new, ArKit::camera_regions)
    }

    /// Why ARKit refused a camera region, or `None` when it did not.
    pub fn camera_region_error(&self, id: u32) -> Option<CameraRegionError> {
        self.arkit.as_ref()?.camera_region_error(id)
    }

    /// Ask the camera to watch a rectangle of the room, or `None` when this session has no region provider.
    ///
    /// `pose` is the rectangle's centre and turn, `extent` its width and height in metres along the
    /// anchor's X and Y, and `enhancement` what ARKit should do to the picture. The add is asynchronous:
    /// the id is returned before ARKit has answered, and a refusal is what [`Self::camera_region_error`]
    /// reports for it.
    pub fn add_camera_region(
        &mut self,
        pose: wxr::Pose,
        extent: Vec2,
        enhancement: CameraEnhancement,
    ) -> Option<u32> {
        self.arkit
            .as_mut()?
            .add_camera_region(pose, extent, enhancement)
    }

    /// Stop watching a camera region. An id that is not watching anything is ignored.
    pub fn remove_camera_region(&mut self, id: u32) {
        if let Some(arkit) = &mut self.arkit {
            arkit.remove_camera_region(id);
        }
    }

    /// Whether the object tracker's provider exists, which is a frame or two after the session if reference
    /// objects were named: their loads answer asynchronously.
    pub fn has_object_tracking(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_object_tracking)
    }

    /// Whether ARKit is tracking the session's reference objects at the display's rate.
    ///
    /// False when the session tracks no objects, asked for the default rate, or ran on a system older than
    /// visionOS 27, where the per-reference option does not exist. ARKit's own answer rather than the
    /// request, so a `with_high_frame_rate_object_tracking` that a device declined reads as false.
    pub fn objects_high_frame_rate(&self) -> bool {
        self.arkit
            .as_ref()
            .is_some_and(ArKit::objects_high_frame_rate)
    }

    /// The reference objects ARKit recognises this frame, or an empty list on a session that tracks none.
    ///
    /// Takes `&mut self` because this is where a provider whose loads have finished is made. A copy like
    /// [`Self::tracked_images`]: the pose moves with the head, and a stale copy of a scanned object is a model
    /// drawn where the object used to be.
    pub fn tracked_objects(&mut self) -> Vec<TrackedObject> {
        self.arkit
            .as_mut()
            .map_or_else(Vec::new, ArKit::tracked_objects)
    }

    /// Whether room tracking came up, which is a property of the device and not of a frame.
    pub fn has_rooms(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_rooms)
    }

    /// Every room ARKit has traced, or an empty list on a device without room tracking.
    ///
    /// A copy like [`Self::barcodes`]: a room is re-traced as ARKit learns more about it, and a stale copy
    /// of a wall that moved is a room drawn where it is not.
    pub fn rooms(&self) -> Vec<Room> {
        self.arkit.as_ref().map_or_else(Vec::new, ArKit::rooms)
    }

    /// The room the wearer is inside, or `None` when ARKit is not tracking one as current.
    pub fn current_room(&self) -> Option<Room> {
        self.arkit.as_ref().and_then(ArKit::current_room)
    }
}
