//! The field of view the app promised, and the boundary the display actually gave.
//!
//! Device fit is a hint: it says the headset is sitting wrong, and the core has [`wxr::DeviceFit`] for it.
//! The other half of the visual fidelity provider is a promise - a region of the display an app told ARKit it
//! would show - and a report of whether the optics delivered it in full. That answer comes with an anchor
//! whose two polygons are the boundary each eye really had, which an app draws over its own content to show
//! someone where the edge is.
//!
//! **The promise is made before the session exists.** ARKit takes the field of view in the configuration the
//! fidelity provider is made from, so it is an [`AppleBackend`](crate::AppleBackend) choice, like the
//! reference images and the camera. Nothing here can add one afterwards, and a session that promised nothing
//! answers [`AppleSession::field_of_view_valid`] with `None` rather than `false`.
//!
//! **The boundary is in the anchor's own space.** [`FieldOfViewAnchor::pose`] places the polygons in the
//! room, and the two need not mirror each other: a wearer's eyes are not placed symmetrically on every
//! headset. The anchor is a copy, taken from the last one ARKit reported; the provider keeps the original
//! for as long as it is the current boundary.

use crate::arkit::FieldOfViewAnchor;

use super::AppleSession;

impl AppleSession {
    /// Whether the field of view this session promised was seen in full.
    ///
    /// `None` when the app promised nothing, or when this system has no visual fidelity provider - the two
    /// are the same absence from the caller's side, and neither is a promise that failed. `Some(false)` is
    /// ARKit's answer that part of the promised region is outside what the optics delivered, which is the
    /// case an app drawing at the edge has to know about.
    pub fn field_of_view_valid(&self) -> Option<bool> {
        self.arkit.as_ref()?.field_of_view_valid()
    }

    /// The boundary ARKit last reported for each eye, or `None` before it has an answer.
    ///
    /// The anchor's polygons are what an app draws to show where the display ends. `None` also covers a
    /// session that promised no field of view, because ARKit reports a boundary only for a promise it is
    /// checking.
    pub fn field_of_view_anchor(&self) -> Option<FieldOfViewAnchor> {
        self.arkit.as_ref()?.field_of_view_anchor()
    }
}
