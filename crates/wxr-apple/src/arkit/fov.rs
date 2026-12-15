//! The field of view the visual fidelity monitor checks, and the boundary it finds.
//!
//! A medical or therapeutic app has to know that the part of the display it promised is actually visible.
//! `ar_field_of_view_t` is that promise: either one of Apple's four presets or a polygon of tangent-angle
//! points, chosen before the fidelity provider is made. The provider then reports, with the fit measurement,
//! whether the promised region was seen - and hands back an anchor whose two polygons are the boundary each
//! eye actually had. That anchor is what an app draws to show someone how to adjust the headset, and what a
//! test writes down.
//!
//! **A polygon is tangents, not degrees.** Each point is `(u, v)` where `u` is the tangent of the horizontal
//! angle and `v` the tangent of the vertical one: `(1, 0)` is 45 degrees to the temporal side, `(0, 1)` is
//! 45 degrees up, and `(0, 0)` is straight ahead. The sign of `u` is mirrored for the left eye, which is the
//! header's convention rather than this crate's. `ar_polygon_points_add_points` adds a whole boundary at
//! once and `ar_polygon_points_add_point` one vertex at a time; the batch is what this uses.
//!
//! **The anchor's polygons are in the anchor's own space.** [`FieldOfViewAnchor::pose`] is what puts them
//! in the room, and the left and right polygons need not be mirror images - a wearer's two eyes are not
//! placed symmetrically on every headset.

use objc2::rc::Retained;
use objc2_ar_kit::{ar_field_of_view_anchor_t, ar_field_of_view_t, ar_polygon_points_t};
use wxr::glam::Mat4;

use crate::sys::{self, Float2};

/// One of Apple's field-of-view presets.
///
/// The presets are the ones the system knows are worth checking; a polygon is for an app whose promised
/// region is not one of them. Which region each letter names is Apple's to document, not this crate's to
/// repeat - the provider is the only thing that needs to know, and it is told the object itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Apple's preset A; the region it names is defined by the platform.
    A,
    /// Apple's preset B; the region it names is defined by the platform.
    B,
    /// Apple's preset C; the region it names is defined by the platform.
    C,
    /// Apple's preset D; the region it names is defined by the platform.
    D,
}

/// The field of view an app promises to show, checked by the visual fidelity provider.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldOfView {
    /// One of Apple's presets.
    Preset(Preset),
    /// A boundary of tangent-angle points, in the order they form the polygon.
    Polygon(Vec<[f32; 2]>),
}

impl FieldOfView {
    /// One of Apple's presets.
    pub fn preset(preset: Preset) -> Self {
        Self::Preset(preset)
    }

    /// A custom boundary, from `(u, v)` tangent points.
    pub fn polygon<I>(points: I) -> Self
    where
        I: IntoIterator<Item = [f32; 2]>,
    {
        Self::Polygon(points.into_iter().collect())
    }

    /// The ARKit object the provider's configuration takes, or `None` when ARKit says it is not a valid
    /// field of view.
    ///
    /// # Safety
    ///
    /// The caller must keep the object alive until the configuration has been made with it; this returns
    /// the `+1` that owns it.
    pub(super) unsafe fn object(&self) -> Option<Retained<ar_field_of_view_t>> {
        // SAFETY: the calls create ARKit objects and the polygon is the caller's - every point is copied
        // into it before the field of view is made.
        unsafe {
            let field = match self {
                Self::Preset(Preset::A) => ar_field_of_view_t::new_preset_a(),
                Self::Preset(Preset::B) => ar_field_of_view_t::new_preset_b(),
                Self::Preset(Preset::C) => ar_field_of_view_t::new_preset_c(),
                Self::Preset(Preset::D) => ar_field_of_view_t::new_preset_d(),
                Self::Polygon(points) => {
                    let polygon = ar_polygon_points_t::new()?;
                    let points: Vec<Float2> = points.iter().copied().map(Float2).collect();
                    sys::ar_polygon_points_add_points(
                        Retained::as_ptr(&polygon).cast_mut().cast(),
                        &points,
                    );
                    ar_field_of_view_t::new_polygon(&polygon)
                }
            };
            // A field of view ARKit refuses is one the provider could only report as never valid, which is
            // worse than not configuring it at all.
            ar_field_of_view_t::is_valid(&field).then_some(field)
        }
    }
}

/// The boundary the visual fidelity provider last reported, in the anchor's own space.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldOfViewAnchor {
    /// ARKit's name for the anchor, the same sixteen bytes while the anchor exists.
    pub identifier: [u8; 16],
    /// When ARKit last updated it, on the session's clock.
    pub timestamp: f64,
    /// Where the boundary sits in ARKit's world, which is what places the two polygons in the room.
    pub pose: Mat4,
    /// The left eye's boundary, in tangent-angle points.
    pub left: Vec<[f32; 2]>,
    /// The right eye's boundary, in the same points.
    pub right: Vec<[f32; 2]>,
}

impl FieldOfViewAnchor {
    /// One anchor, copied out of ARKit's object.
    ///
    /// # Safety
    ///
    /// `anchor` must be a live `ar_field_of_view_anchor_t` from the generated crate.
    pub(super) unsafe fn of(anchor: &ar_field_of_view_anchor_t) -> Self {
        // SAFETY: the anchor is live for the call, and every collection it answers with is `+1` and held
        // by this function until it has been read.
        unsafe {
            let mut identifier = [0u8; 16];
            ar_field_of_view_anchor_t::identifier(anchor, &mut identifier);
            let timestamp = ar_field_of_view_anchor_t::timestamp(anchor);
            let transform = sys::ar_field_of_view_anchor_get_origin_from_anchor_transform(
                std::ptr::from_ref(anchor).cast(),
            );
            Self {
                identifier,
                timestamp,
                pose: Mat4::from_cols_array(&transform.0),
                left: points(&ar_field_of_view_anchor_t::left_polygon_points(anchor)),
                right: points(&ar_field_of_view_anchor_t::right_polygon_points(anchor)),
            }
        }
    }
}

/// Every point of one collection, in the order ARKit keeps them.
///
/// # Safety
///
/// `polygon_points` must be live for the call.
unsafe fn points(polygon_points: &ar_polygon_points_t) -> Vec<[f32; 2]> {
    // SAFETY: the collection is live, and every index asked for is below its own count.
    unsafe {
        let count = ar_polygon_points_t::count(polygon_points);
        (0..count)
            .map(|index| {
                sys::ar_polygon_points_get_point_at_index(
                    std::ptr::from_ref(polygon_points).cast(),
                    index,
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A polygon is the points in the order they were given, because the order is the boundary.
    #[test]
    fn a_polygon_keeps_its_boundary() {
        let promised = FieldOfView::polygon([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
        assert_eq!(
            promised,
            FieldOfView::Polygon(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]])
        );
    }

    /// A preset is a promise of its own, not the polygon the system happens to make of it.
    #[test]
    fn a_preset_is_named_as_the_preset_it_is() {
        assert_eq!(
            FieldOfView::preset(Preset::A),
            FieldOfView::Preset(Preset::A)
        );
        assert_ne!(
            FieldOfView::preset(Preset::A),
            FieldOfView::preset(Preset::B)
        );
    }
}
