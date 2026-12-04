//! The regions the wearer's gaze can land on, and the texture that names them.
//!
//! A compositor layer that asked for tracking areas gets a second texture with every drawable, in which the
//! app writes a small integer per pixel instead of a colour. The app adds a tracking area for each thing the
//! gaze may select, writes that area's render value wherever the thing covers the view, and leaves zero
//! everywhere else; the compositor reads the texture, works out which area the gaze is over, and can draw a
//! hover effect over it. The app is never told where the eyes are - only which region, if any, was looked at.
//!
//! **An area is added to a frame, not to a session.** `cp_drawable_add_tracking_area` returns a handle that
//! belongs to that frame's drawable, and the compositor hands the drawable back at the end of the frame. So a
//! [`TrackingArea`] is a value that lives for one frame and is not kept anywhere; a thing on screen that
//! stays on screen adds a fresh area with the same identifier next frame, which is what makes the identifier
//! the app's name for the thing rather than the compositor's.
//!
//! **Zero is reserved and an identifier is not.** `cp_tracking_area_identifier_invalid` is zero, so
//! [`AppleSession::add_tracking_area`] refuses it rather than handing back an area the compositor cannot
//! tell from bare texture. Every other value is valid, and the render value is separate: the compositor
//! allocates one per area per frame because it is bounded by the texture's format, not by the identifier.
//!
//! **A hover effect is the compositor's, not a value here.** `cp_tracking_area_add_automatic_hover_effect`
//! asks it to draw its own highlight when the gaze is over the area; the returned object is the compositor's
//! and has no destroy call in the public header, so this module keeps no pointer to it and answers only
//! whether the request was accepted.

use objc2_compositor_services::{cp_drawable, cp_tracking_area, cp_tracking_area_t};

use super::AppleSession;

/// A region of one frame's view that the wearer's gaze can land on.
///
/// Made by [`AppleSession::add_tracking_area`], valid until that frame is given back, and gone after it.
/// The render value is the number to write into `FrameImage::tracking_areas`; the identifier is the one the
/// app asked for, repeated next frame so the compositor can tell the same thing across frames.
pub struct TrackingArea {
    area: cp_tracking_area_t,
    identifier: u64,
    render_value: u16,
    /// Whether this area already asked for its one automatic hover effect. The header allows one per area
    /// per frame and offers no destroy call, so a second request is refused here rather than made.
    hover: bool,
}

impl std::fmt::Debug for TrackingArea {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackingArea")
            .field("identifier", &self.identifier)
            .field("render_value", &self.render_value)
            .field("hover", &self.hover)
            .finish()
    }
}

impl TrackingArea {
    /// The name the app gave this region when it added it.
    pub fn identifier(&self) -> u64 {
        self.identifier
    }

    /// The value to write into this frame's tracking-areas texture under the region's pixels.
    ///
    /// One per area per frame, chosen by the compositor and bounded by the texture's format rather than by
    /// the identifier: an app that writes its identifier instead of this value is writing a number the
    /// compositor never assigned.
    pub fn render_value(&self) -> u16 {
        self.render_value
    }

    /// Ask the compositor to draw its automatic hover effect over this area when the gaze is on it.
    ///
    /// The header allows one effect per area per frame, and the effect is the compositor's - there is no
    /// public destroy call - so a second request on the same area answers `false` rather than making
    /// another. The effect appears after the app's render pass, over the pixels that hold this area's render
    /// value, which means the texture has to have been written for it to be found.
    pub fn add_automatic_hover_effect(&mut self) -> bool {
        if self.hover {
            return false;
        }
        // SAFETY: the area is this frame's and the drawable is still open, which is the window the header
        // gives a tracking-area handle. A null answer is the compositor declining, not invalid memory.
        let effect = unsafe { cp_tracking_area::add_automatic_hover_effect(self.area) };
        self.hover = !effect.is_null();
        self.hover
    }
}

impl AppleSession {
    /// Make a tracking area for this frame, or `None` when the frame has no drawable or the layer was not
    /// configured to write tracking areas.
    ///
    /// `identifier` is the app's name for the thing the area covers and must not be zero, which the header
    /// reserves for "no area". It is only meaningful between [`wxr::Session::begin`] and
    /// [`wxr::Session::end`]: the area is created on the frame's drawable, and the drawable is the
    /// compositor's again once the frame ends. The layer also has to have asked for tracking areas in its
    /// configuration; the texture is what says so - see `FrameImage::tracking_areas`.
    pub fn add_tracking_area(&mut self, identifier: u64) -> Option<TrackingArea> {
        if identifier == 0 || self.drawable.is_null() {
            return None;
        }
        // The tracking-area API is visionOS 26 and later; asking an older compositor for an area is a call
        // the symbol it never had rather than an answer it can give.
        if !objc2::available!(visionos = 26.0) {
            return None;
        }
        // SAFETY: the drawable is this frame's and is live until `end`, which is the window the header gives
        // the call. The identifier is non-zero, which is the one value it refuses.
        let area = unsafe { cp_drawable::add_tracking_area(self.drawable, identifier) };
        if area.is_null() {
            return None;
        }
        // SAFETY: `area` is the live handle the call above made, and the two getters read it - not memory
        // this crate owns.
        let (identifier, render_value) = unsafe {
            (
                cp_tracking_area::identifier(area),
                cp_tracking_area::render_value(area),
            )
        };
        Some(TrackingArea {
            area,
            identifier,
            render_value,
            hover: false,
        })
    }
}
