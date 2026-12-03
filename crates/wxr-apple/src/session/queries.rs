//! The read-only answers a session gives that are not a `Session` method.
//!
//! The core has no word for "is the origin fixed" or for a barcode, so these are backend-inherent and live
//! here rather than in the trait. They are `&self` reads - questions a frame asks that change no state -
//! and they are in a file of their own because `session` is at the size limit, not because they are a layer.

use super::AppleSession;
use crate::arkit::{ArKit, Barcode};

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
}
