//! The picture of the accessory itself, which is `ar_accessory_get_usdz_file_path`.
//!
//! A controller is a shape before it is buttons, and the two things this platform calls it - a product
//! category from GameController and the accessory's own name from ARKit - are both words. The shape is a
//! USDZ file the system already has for the device, and this module reads its path once, when the accessory
//! loads.
//!
//! Once, and not once a frame: the path is a property of the accessory rather than of a frame, and the URL
//! ARKit answers with is only good for as long as the accessory is - so the path is copied out here while
//! the accessory is live, and a frame reads a string.
//!
//! An accessory that shipped no model is `None` rather than an error, which is the same answer an accessory
//! that has not loaded yet gives: a caller draws what it has, and a stand-in box is still a box.

use std::collections::HashMap;
use std::path::PathBuf;

use objc2_ar_kit::ar_accessory_t;

/// The model path each loaded accessory gave, by the address a source is handed out under.
#[derive(Default)]
pub(crate) struct Models(HashMap<usize, PathBuf>);

impl Models {
    /// Read one accessory's model path, while the accessory is still live.
    pub(crate) fn insert(&mut self, device: usize, accessory: &ar_accessory_t) {
        // SAFETY: the accessory is live for this call. The URL ARKit answers with is only good for as long
        // as the accessory is, which is why the path is copied out here rather than the URL being kept.
        let path = unsafe { ar_accessory_t::usdz_file_path(accessory) }
            .and_then(|url| url.path())
            .map(|path| PathBuf::from(path.to_string()));
        if let Some(path) = path {
            self.0.insert(device, path);
        }
    }

    /// The model one accessory gave, when it gave one.
    pub(crate) fn get(&self, device: usize) -> Option<&PathBuf> {
        self.0.get(&device)
    }
}
