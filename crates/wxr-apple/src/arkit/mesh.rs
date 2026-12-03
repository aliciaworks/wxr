//! Reading ARKit's mesh anchors as the core's meshes.
//!
//! Separated from the provider that fetches them because they answer two questions: the provider is where the
//! triangles come from, and this is what a buffer of `float3` and a list of triangle indices are once they are
//! Rust's. Every reader hedges the same way - a format it does not know is an empty mesh rather than a mesh of
//! garbage - because the one thing worse than a room that is not drawn is a room drawn wrong.

use std::ffi::c_void;
use std::time::Duration;

use objc2_ar_kit::{
    ar_geometry_element_t, ar_geometry_primitive_type_t, ar_geometry_source_t, ar_mesh_anchor_t,
    ar_mesh_classification_t, ar_mesh_geometry_t, ar_scene_reconstruction_configuration_t,
    ar_scene_reconstruction_mode_t,
};
use objc2_metal_visionos::{MTLBuffer, MTLVertexFormat};
use wxr::glam::{Mat4, Vec3};

use crate::sys;

/// The enumerator `meshes` hands to ARKit: one mesh into the `Vec` the context points at.
///
/// # Safety
///
/// `context` must be the `*mut Vec<wxr::Mesh>` the caller passed, and `anchor` a live mesh anchor.
pub(super) unsafe extern "C-unwind" fn collect_mesh(
    context: *mut c_void,
    anchor: &ar_mesh_anchor_t,
) -> bool {
    // SAFETY: the caller guarantees both.
    unsafe {
        // A mesh anchor ARKit has lost is a copy of a room that is no longer where it was. Skip it for the
        // same reason a plane is skipped: the anchor list is not the set of things this frame can place.
        if !super::is_tracked(anchor) {
            return true;
        }
        (*context.cast::<Vec<wxr::Mesh>>()).push(mesh_of(anchor));
    }
    true
}

/// One mesh anchor, as the core's [`wxr::Mesh`].
///
/// # Safety
///
/// `anchor` must be a live mesh anchor.
unsafe fn mesh_of(anchor: &ar_mesh_anchor_t) -> wxr::Mesh {
    // SAFETY: the caller guarantees the anchor is live; the transform is where ARKit put it, the geometry is
    // the triangles it traced for it, and the identifier is a UUID it fills in.
    unsafe {
        let mut identifier = [0u8; 16];
        ar_mesh_anchor_t::identifier(anchor, &mut identifier);
        let transform = sys::ar_anchor_get_origin_from_anchor_transform(
            std::ptr::from_ref(anchor).cast::<c_void>(),
        );
        let (_, orientation, position) =
            Mat4::from_cols_array(&transform.0).to_scale_rotation_translation();
        read_mesh(
            &ar_mesh_anchor_t::geometry(anchor),
            wxr::Pose {
                position,
                orientation,
            },
            // The anchor's UUID folded to the name the core carries, the same fold `planes` makes: the same
            // 32 bits for as long as the anchor lives, which is what a stable id has to be.
            u32::from_le_bytes([identifier[0], identifier[1], identifier[2], identifier[3]]),
            // The runtime's own clock, in seconds - the same kind of number the draft's `lastChangedTime` is:
            // when this patch of the room last changed, as the runtime counts time.
            Duration::from_secs_f64(ar_mesh_anchor_t::timestamp(anchor).max(0.0)),
        )
    }
}

/// One mesh geometry, placed by `pose`, as the core's [`wxr::Mesh`].
///
/// Shared with the room reader, whose geometry is the same structure in the same buffers as a mesh anchor's -
/// the difference is where it comes from, not how it is read. The id and the clock are the caller's because
/// a room and a mesh anchor name and timestamp themselves differently.
///
/// # Safety
///
/// `geometry` must be a live mesh geometry whose buffers outlive the read.
pub(super) unsafe fn read_mesh(
    geometry: &ar_mesh_geometry_t,
    pose: wxr::Pose,
    id: u32,
    last_changed: Duration,
) -> wxr::Mesh {
    // SAFETY: the caller guarantees the geometry is live.
    unsafe {
        wxr::Mesh {
            id,
            pose,
            vertices: read_vectors(&ar_mesh_geometry_t::vertices(geometry)),
            indices: read_indices(&ar_mesh_geometry_t::faces(geometry)),
            kind: kind_of(geometry),
            last_changed,
        }
    }
}

/// Read a `float3` source as vectors, honouring the offset and the stride ARKit gives it with.
///
/// Shared with the plane reader, whose geometry is the same kind of source in the same kind of buffer: a
/// plane's mesh and a room's triangles are read the same way.
///
/// # Safety
///
/// `source` must be a live geometry source whose buffer outlives the read.
pub(super) unsafe fn read_vectors(source: &ar_geometry_source_t) -> Vec<Vec3> {
    // SAFETY: the source is live; its buffer is the runtime's and is read here rather than kept.
    unsafe {
        // The one format: ARKit's mesh positions are `float3`, and a format this does not know is a mesh left
        // empty rather than a mesh of garbage - the same trade the renderer makes about a colour format it has
        // not learned, and for the same reason.
        if ar_geometry_source_t::format(source) != MTLVertexFormat::Float3 {
            return Vec::new();
        }
        let count = ar_geometry_source_t::count(source);
        let stride = ar_geometry_source_t::stride(source);
        let offset = ar_geometry_source_t::offset(source);
        let buffer = ar_geometry_source_t::buffer(source);
        let base = buffer.contents().cast::<u8>();
        if base.is_null() {
            return Vec::new();
        }
        (0..count)
            .map(|i| {
                let at = base.add(offset + i * stride).cast::<f32>();
                // SAFETY: the runtime says there are `count` of these, `stride` apart, three floats each.
                Vec3::new(*at, *at.add(1), *at.add(2))
            })
            .collect()
    }
}

/// Read a face list as triangle indices.
///
/// Shared with the plane reader for the reason [`read_vectors`] is: a plane's mesh is a triangle list in the
/// same structure as a mesh anchor's.
///
/// # Safety
///
/// `faces` must be the live element of a mesh geometry whose buffer outlives the read.
pub(super) unsafe fn read_indices(faces: &ar_geometry_element_t) -> Vec<u32> {
    // SAFETY: as above.
    unsafe {
        // ARKit counts primitives and this core carries indices: a triangle is three of them. Apple also
        // says how many indices a primitive has, so a line list - two per primitive - is a mesh this cannot
        // turn into triangles and is left empty rather than read as overlapping ones.
        let Some(count) = index_count(
            ar_geometry_element_t::count(faces),
            ar_geometry_element_t::index_count_per_primitive(faces),
            ar_geometry_element_t::primitive_type(faces),
        ) else {
            return Vec::new();
        };
        let bytes = ar_geometry_element_t::bytes_per_index(faces);
        let buffer = ar_geometry_element_t::buffer(faces);
        let base = buffer.contents().cast::<u8>();
        if base.is_null() {
            return Vec::new();
        }
        // Two widths and no others: an index list is 16- or 32-bit, and a third is a mesh this cannot read -
        // and empty is the honest answer to that, as it is for a format above.
        let read: fn(*const u8) -> u32 = match bytes {
            2 => |at| u16::from_ne_bytes([*at, *at.add(1)]) as u32,
            4 => |at| u32::from_ne_bytes([*at, *at.add(1), *at.add(2), *at.add(3)]),
            _ => return Vec::new(),
        };
        (0..count).map(|i| read(base.add(i * bytes))).collect()
    }
}

/// How many indices a geometry element holds, when it is the triangle list a mesh is.
///
/// `primitives` is what `ar_geometry_element_get_count` returns, and it is not the index count: Apple's
/// header says "the number of primitives", so reading that many indices keeps one triangle in three and
/// drops the rest of the room. The per-primitive count is Apple's too, and a triangle list is the only shape
/// this core's [`wxr::Mesh`] can carry - a line list is not a triangle soup and reads as empty.
fn index_count(
    primitives: usize,
    per_primitive: usize,
    primitive_type: ar_geometry_primitive_type_t,
) -> Option<usize> {
    if primitive_type != ar_geometry_primitive_type_t::triangle || per_primitive != 3 {
        return None;
    }
    primitives.checked_mul(3)
}

/// Ask ARKit for a mesh that carries a label per face, which is the source [`kind_of`] reads.
///
/// A scene reconstruction configuration starts in `default` mode - the triangles and nothing said about what
/// they are - and in that mode `ar_mesh_geometry_get_classification` returns no source at all. So the mode is
/// asked for before the provider is made rather than assumed: without it every mesh arrives unlabelled, and a
/// reader that is perfectly correct has nothing to read.
///
/// # Safety
///
/// `configuration` must be a live configuration that has not yet been given to a provider.
pub(super) unsafe fn classify(configuration: &ar_scene_reconstruction_configuration_t) {
    // SAFETY: the caller guarantees the configuration is live, and setting its mode is not destructive - the
    // provider reads it when it is made, which is why this has to happen first.
    unsafe {
        ar_scene_reconstruction_configuration_t::set_scene_reconstruction_mode(
            configuration,
            ar_scene_reconstruction_mode_t::classification,
        );
    }
}

/// What ARKit says the mesh is, as the core's word.
///
/// ARKit classifies per *face* and the core's label is per mesh - the draft's `semanticLabel` is one per
/// `XRMesh` - so a per-face answer has to become a per-mesh one. It is the most common of the faces: asking
/// what this patch of room mostly is, which is the honest reading of the two, and not the first face, which
/// would make the label depend on which triangle the runtime happened to write down first.
///
/// # Safety
///
/// `geometry` must be a live mesh geometry.
unsafe fn kind_of(geometry: &ar_mesh_geometry_t) -> wxr::SurfaceKind {
    // SAFETY: the geometry is live, and the classification source is the runtime's.
    unsafe {
        let Some(source) = ar_mesh_geometry_t::classification(geometry) else {
            return wxr::SurfaceKind::None;
        };
        let mut counts: Vec<(i64, usize)> = Vec::new();
        for face in read_classifications(&source) {
            match counts.iter_mut().find(|(value, _)| *value == face) {
                Some((_, count)) => *count += 1,
                None => counts.push((face, 1)),
            }
        }
        // The most common; a tie is two labels that are both in the mesh, and either is as true as the other.
        counts
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .map(|(raw, _)| kind_from_raw(raw))
            .unwrap_or(wxr::SurfaceKind::None)
    }
}

/// The classification of each face, as the number ARKit stored for it.
///
/// # Safety
///
/// `source` must be a live geometry source whose buffer outlives the read.
unsafe fn read_classifications(source: &ar_geometry_source_t) -> Vec<i64> {
    // SAFETY: the source is live; its buffer is the runtime's and is read here rather than kept.
    unsafe {
        let count = ar_geometry_source_t::count(source);
        let stride = ar_geometry_source_t::stride(source);
        let offset = ar_geometry_source_t::offset(source);
        let format = ar_geometry_source_t::format(source);
        let buffer = ar_geometry_source_t::buffer(source);
        let base = buffer.contents().cast::<u8>();
        if base.is_null() {
            return Vec::new();
        }
        // `ar_mesh_classification_t` is an integer enum, and which width the runtime wrote is what its format
        // says - so each of the integer formats is read as itself and widened, and a float or a vector is a
        // source this cannot read.
        let read: fn(*const u8) -> i64 = match format {
            f if f == MTLVertexFormat::UChar => |at| *at as i64,
            f if f == MTLVertexFormat::Char => |at| *at.cast::<i8>() as i64,
            f if f == MTLVertexFormat::UShort => |at| u16::from_ne_bytes([*at, *at.add(1)]) as i64,
            f if f == MTLVertexFormat::Short => |at| i16::from_ne_bytes([*at, *at.add(1)]) as i64,
            f if f == MTLVertexFormat::UInt => {
                |at| u32::from_ne_bytes([*at, *at.add(1), *at.add(2), *at.add(3)]) as i64
            }
            f if f == MTLVertexFormat::Int => {
                |at| i32::from_ne_bytes([*at, *at.add(1), *at.add(2), *at.add(3)]) as i64
            }
            _ => return Vec::new(),
        };
        (0..count)
            .map(|i| read(base.add(offset + i * stride)))
            .collect()
    }
}

/// ARKit's classification number as the core's word.
///
/// The numbers come from ARKit's own constants rather than being written out here, so a runtime that
/// renumbered them - which it will not - would still be read correctly.
fn kind_from_raw(raw: i64) -> wxr::SurfaceKind {
    let value = raw as isize;
    match value {
        v if v == ar_mesh_classification_t::wall.0 => wxr::SurfaceKind::Wall,
        v if v == ar_mesh_classification_t::floor.0 => wxr::SurfaceKind::Floor,
        v if v == ar_mesh_classification_t::ceiling.0 => wxr::SurfaceKind::Ceiling,
        v if v == ar_mesh_classification_t::table.0 => wxr::SurfaceKind::Table,
        v if v == ar_mesh_classification_t::seat.0 => wxr::SurfaceKind::Seat,
        v if v == ar_mesh_classification_t::door.0 => wxr::SurfaceKind::Door,
        v if v == ar_mesh_classification_t::window.0 => wxr::SurfaceKind::Window,
        v if v == ar_mesh_classification_t::cabinet.0 => wxr::SurfaceKind::Cabinet,
        v if v == ar_mesh_classification_t::bed.0 => wxr::SurfaceKind::Bed,
        v if v == ar_mesh_classification_t::plant.0 => wxr::SurfaceKind::Plant,
        v if v == ar_mesh_classification_t::stairs.0 => wxr::SurfaceKind::Stairs,
        v if v == ar_mesh_classification_t::tv.0 => wxr::SurfaceKind::Tv,
        v if v == ar_mesh_classification_t::home_appliance.0 => wxr::SurfaceKind::HomeAppliance,
        // `ar_mesh_classification_t::none`, and anything a newer runtime adds: a mesh with no label, which is
        // a room to collide with all the same.
        _ => wxr::SurfaceKind::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ARKit counts primitives, so four triangles are twelve indices and not four.
    #[test]
    fn a_triangle_list_is_three_indices_a_primitive() {
        assert_eq!(
            index_count(4, 3, ar_geometry_primitive_type_t::triangle),
            Some(12)
        );
    }

    /// A line list is not a triangle soup, however many indices it has.
    #[test]
    fn a_line_list_is_not_a_triangle_mesh() {
        assert_eq!(index_count(4, 2, ar_geometry_primitive_type_t::line), None);
    }

    /// And a triangle list whose indices do not come three at a time is a shape this cannot read.
    #[test]
    fn a_triangle_list_with_the_wrong_stride_is_not_read() {
        assert_eq!(
            index_count(4, 4, ar_geometry_primitive_type_t::triangle),
            None
        );
    }
}
