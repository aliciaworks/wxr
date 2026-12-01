//! What a device looks like, when the platform has a model for it - `ar_accessory_get_usdz_file_path`.
//!
//! The core's answer to "which controller is this" is a product category and an id, and both are words: a
//! renderer that draws one box for a pad and the same box for a stylus is drawing the same wrong thing twice.
//! The platform ships the shape as a USDZ file, and accessory tracking already gives this backend the two
//! facts needed to hand it out - which device a source is, and which accessory that device loaded.
//!
//! This is the Apple half of the question OpenXR answers with `XR_FB_render_model`: an app asks by source and
//! gets something to open. It is a path rather than the model's bytes because the file is already on disk and
//! reading it is a loader's job - RealityKit opens a USDZ by URL, and a renderer with its own loader wants the
//! file rather than a copy of it.
//!
//! A hand has no model, and neither has a controller whose accessory has not loaded yet. Both are `None`, and
//! they are different facts: the first is the platform's and the second is this frame's.

use std::path::Path;

use super::*;

impl AppleSession {
    /// The USDZ model of the device behind one source, when the platform has one for it.
    ///
    /// The file is ARKit's, shipped with the accessory rather than with this crate, so it is the hardware's
    /// own shape and cannot go stale here. A source that is a hand, a controller that has not loaded an
    /// accessory, and a system without accessory tracking all answer `None`.
    pub fn accessory_model(&self, source: wxr::InputId) -> Option<&Path> {
        let device = self.controllers.device_address(source)?;
        let model = self.arkit.as_ref()?.accessory_model(device)?;
        Some(model)
    }
}
