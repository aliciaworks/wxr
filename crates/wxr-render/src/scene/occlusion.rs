//! The room's depth, as the scene tests against it: what a depth value means, and which slice an eye reads.
//!
//! Split out of `mod.rs` for the size rule, and it is the half that is about a *number* rather than about
//! drawing: [`Occlusion`] is the core's `DepthInfo` in the shader's terms, and [`OcclusionUniform`] is the
//! same thing laid out for the uniform buffer. The two are together because one is the other's source, and a
//! reader who changes the layout should see the meaning it has to match.

use wxr::glam::Mat4;

/// The room's depth, in the terms the shader tests against it: where the buffer is, and what its values are.
///
/// Kept as a tag plus all three numbers rather than as one, because the two encodings do not share their
/// arguments: a linear buffer has a scale and no planes, a window one has planes and no scale. Carrying both
/// is not redundancy, it is the shape the uniform is - and a reader who sees `near_z` filled in on a linear
/// buffer can see at once that this is the unused half rather than a second meaning.
#[derive(Clone, Copy, Debug)]
pub struct Occlusion {
    norm_depth_from_view: Mat4,
    /// What the shader's `kind` is: 1 linear, 2 window, 3 unknown.
    kind: u32,
    linear_scale: f32,
    near_z: f32,
    far_z: f32,
    /// Which array slice of the room's depth is this eye's, when the buffer has one per eye - zero for a
    /// buffer that is one picture.
    layer: u32,
}

impl Occlusion {
    /// The room as a session measured it.
    ///
    /// The transform is `DepthInfo`'s: normalized view coordinates into the depth buffer's own, which is where
    /// a fragment's place on the screen becomes a place in the buffer. The rest is [`wxr::DepthEncoding`],
    /// translated rather than interpreted - what the encoding says goes in, and the arithmetic is the
    /// shader's, once, in `metres`, rather than split between here and there.
    pub fn from(info: wxr::DepthInfo) -> Self {
        let (kind, linear_scale, near_z, far_z) = match info.encoding {
            wxr::DepthEncoding::Linear { to_meters } => (1, to_meters, 0.0, 0.0),
            wxr::DepthEncoding::Window { near_z, far_z } => (2, 0.0, near_z, far_z),
            wxr::DepthEncoding::Unknown => (3, 0.0, 0.0, 0.0),
        };
        Self {
            norm_depth_from_view: Mat4::from(info.norm_depth_buffer_from_norm_view.transform()),
            kind,
            linear_scale,
            near_z,
            far_z,
            layer: 0,
        }
    }

    /// Read this eye's slice of a depth buffer that has one per eye.
    ///
    /// OpenXR's environment depth is two array layers, and a right eye tested against the left eye's map is
    /// an occlusion shifted by an interpupillary distance - visible at every edge in the room. A buffer with
    /// one slice keeps the zero. The slice becomes a texture view of one layer, not an index in the shader:
    /// `textureLoad`'s index on a depth texture is a mip level.
    pub(crate) fn at_layer(self, layer: u32) -> Self {
        Self { layer, ..self }
    }

    /// The slice this eye reads, as a texture view's base array layer.
    pub(super) fn layer(&self) -> u32 {
        self.layer
    }
}

/// The same, as the uniform the shader reads. Laid out by hand, because a uniform's layout is the shader's
/// and a mismatch is a picture that is wrong rather than a build that fails.
///
/// The field order is the shader's and not this file's taste: `kind` and `enabled` come first because they
/// are what the shader branches on, the three numbers follow as the arguments whichever branch takes, and the
/// padding is there because a uniform buffer is laid out in 16-byte blocks and this comes to 96 with it and
/// 92 without.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct OcclusionUniform {
    norm_depth_from_view: [[f32; 4]; 4],
    kind: u32,
    enabled: u32,
    linear_scale: f32,
    near_z: f32,
    far_z: f32,
    /// 1 when [`super::Scene`]'s typed depth binding holds the room, 0 when its float binding does.
    depth_is_depth: u32,
    _pad: [u32; 2],
}

impl OcclusionUniform {
    /// The uniform for a room measured into a texture, and whether that texture binds as a depth one.
    pub(super) fn on(occlusion: &Occlusion, typed: bool) -> Self {
        Self {
            norm_depth_from_view: occlusion.norm_depth_from_view.to_cols_array_2d(),
            kind: occlusion.kind,
            enabled: 1,
            linear_scale: occlusion.linear_scale,
            near_z: occlusion.near_z,
            far_z: occlusion.far_z,
            depth_is_depth: typed as u32,
            _pad: [0; 2],
        }
    }

    /// The uniform for a session with no measured room, which is what the stand-in texture is bound beside.
    ///
    /// `enabled` 0 is the whole answer, and the three numbers are set anyway rather than left as whatever
    /// memory the struct was built from - a uniform that reads a stale `near_z` on a path that does not use
    /// it is still a uniform that read it.
    pub(super) fn off() -> Self {
        Self {
            norm_depth_from_view: Mat4::IDENTITY.to_cols_array_2d(),
            kind: 0,
            enabled: 0,
            linear_scale: 1.0,
            near_z: 0.0,
            far_z: 0.0,
            depth_is_depth: 0,
            _pad: [0; 2],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's `Occlusion` is 64 bytes of matrix, then `kind` and `enabled` and the three numbers the
    /// two encodings take - six 4-byte fields - and a spare plus a two-uint pad to carry it to the next
    /// 16-byte block. A mismatch is a picture that is wrong rather than a build that fails, so it is pinned
    /// here, and the field *order* is the shader's too: `kind` before the numbers it selects.
    #[test]
    fn the_uniform_is_what_the_shader_says_it_is() {
        assert_eq!(std::mem::size_of::<OcclusionUniform>(), 64 + 6 * 4 + 8);
        assert_eq!(
            std::mem::offset_of!(OcclusionUniform, kind),
            64,
            "the shader branches on `kind` immediately after the matrix"
        );
        assert_eq!(
            std::mem::offset_of!(OcclusionUniform, _pad),
            88,
            "the pad starts on an 8-byte boundary, which is what a vec2 needs"
        );
    }
}
