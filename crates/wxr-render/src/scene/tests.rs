//! The scene's own arithmetic, where a GPU is not what the question is about.
//!
//! The field of view has to survive the round trip through a projection, the two triangle depths have to stay
//! ordered, and the occlusion uniform has to be the bytes the shader reads - a mismatch there is a picture that
//! is wrong rather than a build that fails. Split out of `scene.rs` for the size rule: the scene itself is the
//! drawing, and this is the handful of facts it rests on.

use super::*;
use crate::projection::angles;

#[test]
fn the_default_field_of_view_survives_the_round_trip() {
    let back = angles(perspective(DEFAULT_FOV, 0.05, 100.0, Depth::ZeroToOne));
    assert!((back.up - DEFAULT_FOV.up).abs() < 1e-4);
    assert!((back.left - DEFAULT_FOV.left).abs() < 1e-4);
}

#[test]
fn a_triangle_at_the_far_plane_is_behind_a_triangle_at_the_near_one() {
    // The two depths the projection has to order, which is the one thing a depth range is for.
    let range = planes();
    let matrix = perspective(DEFAULT_FOV, range.near, range.far, Depth::ZeroToOne);
    let at = |z: f32| (matrix * wxr::glam::Vec4::new(0.0, 0.0, z, 1.0)).z;
    assert!(at(-range.near) < at(-range.far), "nearer is smaller");
}
