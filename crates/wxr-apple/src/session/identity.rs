//! Which device this is, when the platform has a name that outlives the session -
//! `ar_accessory_get_identifier`.
//!
//! The core names a source with [`wxr::InputId`], which is a slot this backend hands out and forgets when the
//! session ends. The accessory identifier is the other question - the platform's UUID for the physical
//! controller, the same in the next run - so an app that saves a binding by it finds the same pad again.
//!
//! Like [`AppleSession::accessory_model`] it is keyed by source because that is how a controller is named
//! everywhere else in the core: the source resolves to the `GCDevice`, and the accessory loaded from that
//! device carries the identifier. A hand, a controller with no loaded accessory, and a system without
//! accessory tracking all answer `None`, and those are different facts in the same way the model's absences
//! are: no hardware, not yet, and not this platform.

use crate::arkit::AccessoryId;

use super::*;

impl AppleSession {
    /// ARKit's identifier for the accessory behind one source, when the platform assigned one.
    ///
    /// Sixteen bytes as the UUID ARKit uses, the same value in every session for the same physical device. A
    /// source that is a hand or a controller with no loaded accessory answers `None`.
    pub fn accessory_identifier(&self, source: wxr::InputId) -> Option<AccessoryId> {
        let device = self.controllers.device_address(source)?;
        self.arkit.as_ref()?.accessory_identifier(device)
    }
}
