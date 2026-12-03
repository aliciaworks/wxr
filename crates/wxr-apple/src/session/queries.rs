//! The read-only answers a session gives that are not a `Session` method.
//!
//! The core has no word for "is the origin fixed", for a barcode or for a room, so these are
//! backend-inherent and live here rather than in the trait. They are `&self` reads - questions a frame asks that change no state -
//! and they are in a file of their own because `session` is at the size limit, not because they are a layer.

use super::AppleSession;
use crate::arkit::{ArKit, Barcode, CameraFormat, CameraFrame, Room, TrackedImage, TrackedObject};

impl AppleSession {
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

    /// Whether the object tracker's provider exists, which is a frame or two after the session if reference
    /// objects were named: their loads answer asynchronously.
    pub fn has_object_tracking(&self) -> bool {
        self.arkit.as_ref().is_some_and(ArKit::has_object_tracking)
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
