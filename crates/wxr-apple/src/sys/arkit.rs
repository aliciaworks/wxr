//! The ARKit half of the hand-written calls, split out to keep each file under the size limit.
//!
//! Everything here crosses `crates/wxr-apple/wxr_compositor_shim.c` for the reason [`super`] gives: a
//! `simd` vector is returned in SIMD registers and a stable Rust `extern` cannot say that. The module is
//! re-exported from `sys`, so the calls are still `crate::sys::ar_...` to the rest of the backend.

use std::ffi::c_void;

use super::{ArCameraRegionAnchor, ArWorldAnchor, Float2, Float3x3, Float4x4};

// The shim's ARKit half, declared once here rather than in the parent module's block.
unsafe extern "C" {
    /// Writes the transform from an anchor's space to the origin's into `out`.
    fn wxr_ar_anchor_get_origin_from_anchor_transform(anchor: *const c_void, out: *mut f32);
    /// Writes the transform from a plane extent's space to the plane anchor carrying it into `out`.
    fn wxr_ar_plane_extent_get_plane_anchor_from_plane_extent_transform(
        extent: *const c_void,
        out: *mut f32,
    );
    /// Writes where a hand anchor is into `out`.
    fn wxr_ar_hand_anchor_get_origin_from_anchor_transform(
        hand_anchor: *const c_void,
        out: *mut f32,
    );
    /// Writes where an environment probe anchor is into `out`.
    fn wxr_ar_environment_probe_anchor_get_origin_from_anchor_transform(
        anchor: *const c_void,
        out: *mut f32,
    );
    /// Writes the transform from a skeleton joint to the hand anchor holding it into `out`.
    fn wxr_ar_skeleton_joint_get_anchor_from_joint_transform(joint: *const c_void, out: *mut f32);
    /// Returns a world anchor the runtime will keep at the transform passed in `transform`.
    fn wxr_ar_world_anchor_create_with_origin_from_anchor_transform(
        transform: *const f32,
    ) -> ArWorldAnchor;
    /// Returns a world anchor marked to be shared with the other participants of a SharePlay session.
    fn wxr_ar_world_anchor_shared_with_nearby_participants_create(
        transform: *const f32,
    ) -> ArWorldAnchor;
    /// Writes where a world anchor is now into `out`.
    fn wxr_ar_world_anchor_get_origin_from_anchor_transform(anchor: *const c_void, out: *mut f32);
    /// Returns a camera region anchor watching the rectangle `transform` names, sized in metres.
    fn wxr_ar_camera_region_anchor_create_with_parameters(
        transform: *const f32,
        width: f32,
        height: f32,
        enhancement: isize,
    ) -> ArCameraRegionAnchor;

    /// Writes an accessory's estimated velocity, in metres per second, into `out`.
    fn wxr_ar_accessory_anchor_get_velocity(anchor: *const c_void, out: *mut f32);
    /// Writes an accessory's estimated angular velocity, in radians per second, into `out`.
    fn wxr_ar_accessory_anchor_get_angular_velocity(anchor: *const c_void, out: *mut f32);
    /// Writes an accessory anchor's transform into `out`, corrected the way `correction` asks.
    fn wxr_ar_accessory_anchor_get_origin_from_anchor_transform_with_correction(
        anchor: *const c_void,
        correction: isize,
        out: *mut f32,
    );
    /// Writes where one of an accessory's named locations sits inside its anchor into `out`.
    fn wxr_ar_accessory_anchor_get_anchor_from_location_transform_with_correction(
        anchor: *const c_void,
        location: *const std::ffi::c_char,
        correction: isize,
        out: *mut f32,
    );
    /// An accessory's name, or a null pointer when ARKit has none for it.
    fn wxr_ar_accessory_get_name(accessory: *const c_void) -> *const std::ffi::c_char;
    /// A reference object's name, or a null pointer when it has none.
    fn wxr_ar_reference_object_get_name(reference_object: *const c_void)
    -> *const std::ffi::c_char;
    /// Writes a barcode's physical size into `out`, width first.
    fn wxr_ar_barcode_anchor_get_extent(anchor: *const c_void, out: *mut f32);
    /// Writes a camera frame's intrinsics into `out`, columns padded to four floats.
    fn wxr_ar_camera_frame_parameters_get_intrinsics(parameters: *const c_void, out: *mut f32);
    /// Writes a camera frame's extrinsics into `out`.
    fn wxr_ar_camera_frame_parameters_get_extrinsics(parameters: *const c_void, out: *mut f32);
    /// Writes a scanned object's bounding box centre into `out`.
    fn wxr_ar_object_axis_aligned_bounding_box_get_center(
        bounding_box: *const c_void,
        out: *mut f32,
    );
    /// Writes a scanned object's bounding box extent into `out`.
    fn wxr_ar_object_axis_aligned_bounding_box_get_extent(
        bounding_box: *const c_void,
        out: *mut f32,
    );
    /// Writes where a room anchor is in ARKit's world into `out`.
    fn wxr_ar_room_anchor_get_origin_from_anchor_transform(anchor: *const c_void, out: *mut f32);
    /// Whether a room anchor contains the point `(x, y, z)`, which is in ARKit's world.
    fn wxr_ar_room_anchor_contains_point(anchor: *const c_void, x: f32, y: f32, z: f32) -> bool;
    /// Writes the device-from-left-viewpoint transform into `out`.
    fn wxr_ar_viewpoint_properties_get_device_from_left_viewpoint_transform(
        properties: *const c_void,
        out: *mut f32,
    );
    /// Writes the device-from-right-viewpoint transform into `out`.
    fn wxr_ar_viewpoint_properties_get_device_from_right_viewpoint_transform(
        properties: *const c_void,
        out: *mut f32,
    );
    /// Writes where a field-of-view anchor is in ARKit's world into `out`.
    fn wxr_ar_field_of_view_anchor_get_origin_from_anchor_transform(
        anchor: *const c_void,
        out: *mut f32,
    );
    /// Adds one point, given as its two tangents, to a polygon.
    fn wxr_ar_polygon_points_add_point(polygon_points: *mut c_void, u: f32, v: f32);
    /// Writes one polygon point into `out`, `u` first.
    fn wxr_ar_polygon_points_get_point_at_index(
        polygon_points: *const c_void,
        index: usize,
        out: *mut f32,
    );
}

// One ARKit call whose singular form crosses the shim but whose plural form does not: a `simd_float2` is
// eight bytes with an eight-byte alignment, which is exactly `Float2`, so an array of them is a pointer
// whose pointee layout both sides already agree on.
unsafe extern "C" {
    #[link_name = "ar_polygon_points_add_points"]
    fn add_points(polygon_points: *mut c_void, points: *const Float2, point_count: usize);
}

/// Where a room anchor is in ARKit's world, which is the transform that places the room's own mesh.
///
/// # Safety
///
/// `anchor` must be a live `ar_room_anchor_t` from the generated crate.
pub unsafe fn ar_room_anchor_get_origin_from_anchor_transform(anchor: *const c_void) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_ar_room_anchor_get_origin_from_anchor_transform(anchor, out.as_mut_ptr()) };
    Float4x4(out)
}

/// Whether a room anchor contains a point in ARKit's world.
///
/// The room tests against its own traced surface, so the answer is ARKit's own reading of the shape it
/// built rather than a second one this crate could make from the same triangles.
///
/// # Safety
///
/// `anchor` must be a live `ar_room_anchor_t` from the generated crate.
pub unsafe fn ar_room_anchor_contains_point(anchor: *const c_void, x: f32, y: f32, z: f32) -> bool {
    // SAFETY: the caller's contract is the shim's.
    unsafe { wxr_ar_room_anchor_contains_point(anchor, x, y, z) }
}

/// The transform that takes a point in the left eye's space to the device's.
///
/// # Safety
///
/// `properties` must be a live `ar_viewpoint_properties_t` the stereo provider has filled.
pub unsafe fn ar_viewpoint_properties_get_device_from_left_viewpoint_transform(
    properties: *const c_void,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_viewpoint_properties_get_device_from_left_viewpoint_transform(
            properties,
            out.as_mut_ptr(),
        )
    };
    Float4x4(out)
}

/// The transform that takes a point in the right eye's space to the device's.
///
/// # Safety
///
/// `properties` must be a live `ar_viewpoint_properties_t` the stereo provider has filled.
pub unsafe fn ar_viewpoint_properties_get_device_from_right_viewpoint_transform(
    properties: *const c_void,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_viewpoint_properties_get_device_from_right_viewpoint_transform(
            properties,
            out.as_mut_ptr(),
        )
    };
    Float4x4(out)
}

/// The transform from an anchor's space to the origin's - for a device anchor, where the head is in the
/// world ARKit tracks.
///
/// # Safety
///
/// `anchor` must be a live anchor object from the generated crate.
pub unsafe fn ar_anchor_get_origin_from_anchor_transform(anchor: *const c_void) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_ar_anchor_get_origin_from_anchor_transform(anchor, out.as_mut_ptr()) };
    Float4x4(out)
}

/// The transform from an environment probe anchor's space into the world ARKit tracks, which is where the
/// probe's own cube of the room sits - and therefore the space a light estimate read from it is in.
///
/// # Safety
///
/// `anchor` must be a live `ar_environment_probe_anchor_t` from the generated crate.
pub unsafe fn ar_environment_probe_anchor_get_origin_from_anchor_transform(
    anchor: *const c_void,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_environment_probe_anchor_get_origin_from_anchor_transform(anchor, out.as_mut_ptr())
    };
    Float4x4(out)
}

/// Where a plane anchor's rectangle sits inside the anchor - its centre and its turn on the normal.
///
/// The anchor's own transform is where ARKit first saw the plane, and it stays there while the rectangle
/// grows around it, so the two are not the same place. This is the missing half: composed after
/// [`ar_anchor_get_origin_from_anchor_transform`] it gives the transform of the rectangle itself, which is
/// the pose [`wxr::Plane::pose`] is defined to be.
///
/// # Safety
///
/// `extent` must be a live plane extent from `ar_plane_geometry_get_plane_extent`.
pub unsafe fn ar_plane_extent_get_plane_anchor_from_plane_extent_transform(
    extent: *const c_void,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_plane_extent_get_plane_anchor_from_plane_extent_transform(extent, out.as_mut_ptr())
    };
    Float4x4(out)
}

/// Where the hand is.
///
/// Apple's documentation has a page for
/// `ar_hand_anchor_get_origin_from_anchor_transform_with_correction`, and visionOS 26.5's ARKit has no
/// such symbol: the headers carry this one and nothing with "correction" in it, and a link against the SDK
/// says `symbol(s) not found`. What the correction was for is a transform moved so that content drawn at it
/// lands over the physical object in passthrough - input wants where the hand *is*, so the plain call is the
/// one this backend wanted all along.
///
/// # Safety
///
/// `hand_anchor` must be a live hand anchor object from the generated crate.
pub unsafe fn ar_hand_anchor_get_origin_from_anchor_transform(
    hand_anchor: *const c_void,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_ar_hand_anchor_get_origin_from_anchor_transform(hand_anchor, out.as_mut_ptr()) };
    Float4x4(out)
}

/// Where a joint is inside the hand that holds it - the transform from the joint's space to the hand
/// anchor's, which is the shape a skeleton is: a chain of joints each placed relative to its parent, with
/// the wrist at the root and the anchor at the wrist's own place in the world.
///
/// This is the call that decides whether hand tracking exists on this platform at all. ARKit's C API does
/// give the skeleton - `ar_hand_anchor_get_hand_skeleton` hands one over and `ar_hand_skeleton_get_joint_named`
/// hands back a joint of it - and what it does *not* give is a Rust-readable transform, because this getter
/// returns a `simd_float4x4` by value and that is the one signature `objc2` cannot express. So it crosses
/// the shim like the other three, and the skeleton that would otherwise be unreadable is readable.
///
/// Apple documents the plain form of this call as returning the *rendering-corrected* transform, equal to
/// the `_with_correction` form asked for `ar_transform_correction_rendered`. The hand anchor's own transform
/// above is corrected the same way, so the two compose: a joint placed by this and a hand placed by that are
/// in the same space, which is the property that has to hold or a drawn hand comes apart at the wrist.
///
/// # Safety
///
/// `joint` must be a live skeleton joint object from the generated crate.
pub unsafe fn ar_skeleton_joint_get_anchor_from_joint_transform(joint: *const c_void) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_ar_skeleton_joint_get_anchor_from_joint_transform(joint, out.as_mut_ptr()) };
    Float4x4(out)
}

/// A world anchor the runtime will keep at this place - the `origin from anchor` transform of the anchor's
/// own space, which is the same shape every space in the core is.
///
/// # Safety
///
/// `origin_from_anchor_transform` is used only for its sixteen floats, and the object it returns is `+1`
/// like every other `ar_*`.
pub unsafe fn ar_world_anchor_create_with_origin_from_anchor_transform(
    origin_from_anchor_transform: Float4x4,
) -> ArWorldAnchor {
    // SAFETY: the caller's contract is the shim's, and the array is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_world_anchor_create_with_origin_from_anchor_transform(
            origin_from_anchor_transform.0.as_ptr(),
        )
    }
}

/// A world anchor the runtime will keep at this place and offer to the other participants of a SharePlay
/// session.
///
/// The transform is the anchor's own `origin from anchor`, in the session's origin. The anchor is shared for
/// as long as the SharePlay session lasts and is not persisted across reboots, which is the header's rule
/// for it rather than a choice here.
///
/// # Safety
///
/// `origin_from_anchor_transform` is used only for its sixteen floats, and the object it returns is `+1`
/// like every other `ar_*`. The call is a visionOS 26 symbol, so the caller must ask
/// [`objc2::available!`] first.
pub unsafe fn ar_world_anchor_shared_with_nearby_participants_create(
    origin_from_anchor_transform: Float4x4,
) -> ArWorldAnchor {
    // SAFETY: the caller's contract is the shim's, and the array is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_world_anchor_shared_with_nearby_participants_create(
            origin_from_anchor_transform.0.as_ptr(),
        )
    }
}

/// A camera region anchor watching a rectangle of the room.
///
/// The transform is the anchor's own `origin from anchor` - the rectangle's centre and turn - and the size
/// is in metres along the anchor's X and Y. The call is here rather than in the generated crate because it
/// takes a `simd_float4x4` by value, which is the one signature `objc2` cannot express.
///
/// # Safety
///
/// `origin_from_anchor_transform` is used only for its sixteen floats, and the object it returns is `+1`
/// like every other `ar_*`.
pub unsafe fn ar_camera_region_anchor_create_with_parameters(
    origin_from_anchor_transform: Float4x4,
    width: f32,
    height: f32,
    enhancement: isize,
) -> ArCameraRegionAnchor {
    // SAFETY: the caller's contract is the shim's, and the array is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_camera_region_anchor_create_with_parameters(
            origin_from_anchor_transform.0.as_ptr(),
            width,
            height,
            enhancement,
        )
    }
}

/// Where a world anchor is now.
///
/// The reason an anchor is a handle and not a pose: the runtime moves it as its understanding of the room
/// changes, and reading it is how an app finds out where its object ended up.
///
/// # Safety
///
/// `anchor` must be a live world anchor object from the generated crate.
pub unsafe fn ar_world_anchor_get_origin_from_anchor_transform(anchor: *const c_void) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_ar_world_anchor_get_origin_from_anchor_transform(anchor, out.as_mut_ptr()) };
    Float4x4(out)
}

/// How fast an accessory is moving through the room, in metres per second along ARKit's own axes.
///
/// An estimate rather than a difference: ARKit knows the accessory's motion from its own tracking, and
/// subtracting two frames here would be a derivative of a filtered pose - an answer that is both late and
/// noisy where the runtime's is neither.
///
/// # Safety
///
/// `anchor` must be a live accessory anchor object from the generated crate.
pub unsafe fn ar_accessory_anchor_get_velocity(anchor: *const c_void) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    // SAFETY: the caller's contract is the shim's, and `out` is three contiguous `f32`s.
    unsafe { wxr_ar_accessory_anchor_get_velocity(anchor, out.as_mut_ptr()) };
    out
}

/// How fast an accessory is turning, in radians per second about its own axes.
///
/// The same estimate as the velocity above, and the same shape: a `simd_float3` the shim reads into three
/// floats. Its axes are the accessory's, which is the frame the core's [`wxr::Motion::angular_velocity`]
/// asks about.
///
/// # Safety
///
/// `anchor` must be a live accessory anchor object from the generated crate.
pub unsafe fn ar_accessory_anchor_get_angular_velocity(anchor: *const c_void) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    // SAFETY: the caller's contract is the shim's, and `out` is three contiguous `f32`s.
    unsafe { wxr_ar_accessory_anchor_get_angular_velocity(anchor, out.as_mut_ptr()) };
    out
}

/// Where an accessory anchor is, with the caller's choice of correction.
///
/// ARKit offers two answers and the plain call is only one of them: the plain
/// `ar_accessory_anchor_get_origin_from_anchor_transform` is the *rendering* correction, moved so that
/// content drawn at it lands over the physical accessory in passthrough. A pose an app points a ray with is
/// the unaltered one - `crate::arkit::accessory` asks for `none` - and a pose an app draws a model at would
/// be the other. The two are millimetres apart, which is exactly the distance a crosshair cannot afford.
///
/// # Safety
///
/// `anchor` must be a live accessory anchor object from the generated crate, and `correction` one of the
/// values its type defines.
pub unsafe fn ar_accessory_anchor_get_origin_from_anchor_transform_with_correction(
    anchor: *const c_void,
    correction: isize,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_accessory_anchor_get_origin_from_anchor_transform_with_correction(
            anchor,
            correction,
            out.as_mut_ptr(),
        )
    };
    Float4x4(out)
}

/// Where one of an accessory's named locations sits, as a transform in the anchor's space.
///
/// The name is one the accessory reported in
/// [`ar_accessory_t::location_names`](objc2_ar_kit::ar_accessory_t::location_names): `aim` on every spatial
/// accessory, `grip` on a pad and not on a stylus. Apple's name reads right to left - the result is the
/// anchor's coordinate system *from* the location's - so a caller composes it after the anchor's own
/// transform, not before it.
///
/// # Safety
///
/// `anchor` must be a live accessory anchor, `location` a NUL-terminated name the accessory reported, and
/// `correction` one of the values its type defines.
pub unsafe fn ar_accessory_anchor_get_anchor_from_location_transform_with_correction(
    anchor: *const c_void,
    location: *const std::ffi::c_char,
    correction: isize,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_accessory_anchor_get_anchor_from_location_transform_with_correction(
            anchor,
            location,
            correction,
            out.as_mut_ptr(),
        )
    };
    Float4x4(out)
}

/// The name ARKit gives an accessory, or `None` when it has none.
///
/// The header says the pointer may be null, so this crosses the shim rather than calling
/// [`ar_accessory_t::name`](objc2_ar_kit::ar_accessory_t::name): the generated method was taught the answer
/// cannot be null and panics on the one the header documents. The string is copied out and belongs to the
/// caller; ARKit's own copy lives only as long as the accessory.
///
/// # Safety
///
/// `accessory` must be a live `ar_accessory_t`.
pub unsafe fn ar_accessory_get_name(accessory: *const c_void) -> Option<String> {
    // SAFETY: the caller's contract is the shim's.
    let name = unsafe { wxr_ar_accessory_get_name(accessory) };
    if name.is_null() {
        return None;
    }
    // SAFETY: a non-null answer is a NUL-terminated string living as long as the accessory, which the caller
    // promised is live, and it is copied before anything can drop it.
    Some(
        unsafe { std::ffi::CStr::from_ptr(name) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// The name ARKit gives a reference object, or `None` when it has none.
///
/// The header allows a null pointer - a reference loaded without a name has none - and the generated
/// [`ar_reference_object_t::name`](objc2_ar_kit::ar_reference_object_t::name) was taught the opposite and
/// panics on it. So the call crosses the shim for the same reason the accessory's does, and the string is
/// copied out while the reference is alive.
///
/// # Safety
///
/// `reference_object` must be a live `ar_reference_object_t`.
pub unsafe fn ar_reference_object_get_name(reference_object: *const c_void) -> Option<String> {
    // SAFETY: the caller's contract is the shim's.
    let name = unsafe { wxr_ar_reference_object_get_name(reference_object) };
    if name.is_null() {
        return None;
    }
    // SAFETY: a non-null answer is a NUL-terminated string living as long as the reference, which the caller
    // promised is live, and it is copied before anything can drop it.
    Some(
        unsafe { std::ffi::CStr::from_ptr(name) }
            .to_string_lossy()
            .into_owned(),
    )
}

/// How big a barcode is, in metres: its width, its height, and the depth of the surface it is printed on.
///
/// The same shape as the accessory velocities - a `simd_float3` read into three floats through the shim -
/// and the same reason it is here rather than in the generated crate.
///
/// # Safety
///
/// `anchor` must be a live barcode anchor object from the generated crate.
pub unsafe fn ar_barcode_anchor_get_extent(anchor: *const c_void) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    // SAFETY: the caller's contract is the shim's, and `out` is three contiguous `f32`s.
    unsafe { wxr_ar_barcode_anchor_get_extent(anchor, out.as_mut_ptr()) };
    out
}

/// A camera frame's intrinsics: the pixel-space matrix that maps a point in front of the lens onto the
/// image, with the focal lengths on the diagonal and the principal point in the last column.
///
/// # Safety
///
/// `parameters` must be a live `ar_camera_frame_parameters_t` from the generated crate.
pub unsafe fn ar_camera_frame_parameters_get_intrinsics(parameters: *const c_void) -> Float3x3 {
    let mut out = [0.0f32; 12];
    // SAFETY: the caller's contract is the shim's, and `out` is twelve contiguous `f32`s - the size the
    // padded `simd_float3x3` writes.
    unsafe { wxr_ar_camera_frame_parameters_get_intrinsics(parameters, out.as_mut_ptr()) };
    Float3x3(out)
}

/// A camera frame's extrinsics: the transform Apple reports beside the intrinsics, in ARKit's world.
///
/// # Safety
///
/// `parameters` must be a live `ar_camera_frame_parameters_t` from the generated crate.
pub unsafe fn ar_camera_frame_parameters_get_extrinsics(parameters: *const c_void) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe { wxr_ar_camera_frame_parameters_get_extrinsics(parameters, out.as_mut_ptr()) };
    Float4x4(out)
}

/// The centre of a scanned object's bounding box, in the anchor's frame and in metres.
///
/// # Safety
///
/// `bounding_box` must be a live `ar_object_axis_aligned_bounding_box_t` from the generated crate, which
/// is to say one an object anchor answered with while that anchor was alive.
pub unsafe fn ar_object_axis_aligned_bounding_box_get_center(
    bounding_box: *const c_void,
) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    // SAFETY: the caller's contract is the shim's, and `out` is three contiguous `f32`s - the size a
    // `simd_float3` writes.
    unsafe { wxr_ar_object_axis_aligned_bounding_box_get_center(bounding_box, out.as_mut_ptr()) };
    out
}

/// How big a scanned object's bounding box is along the anchor's three axes, in metres.
///
/// # Safety
///
/// `bounding_box` must be a live `ar_object_axis_aligned_bounding_box_t` from the generated crate.
pub unsafe fn ar_object_axis_aligned_bounding_box_get_extent(
    bounding_box: *const c_void,
) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    // SAFETY: the caller's contract is the shim's, and `out` is three contiguous `f32`s.
    unsafe { wxr_ar_object_axis_aligned_bounding_box_get_extent(bounding_box, out.as_mut_ptr()) };
    out
}

/// Where a field-of-view anchor's boundary polygon sits in ARKit's world.
///
/// The polygon points a field-of-view anchor answers with are expressed in this anchor's own frame, so this
/// is what places them in the room. It is the plain call, which is the rendering-corrected answer the rest
/// of this crate reads; the `_with_correction` sibling is not bound, and a boundary drawn where it looks
/// right is what a boundary is for.
///
/// # Safety
///
/// `anchor` must be a live `ar_field_of_view_anchor_t` from the generated crate.
pub unsafe fn ar_field_of_view_anchor_get_origin_from_anchor_transform(
    anchor: *const c_void,
) -> Float4x4 {
    let mut out = [0.0f32; 16];
    // SAFETY: the caller's contract is the shim's, and `out` is sixteen contiguous `f32`s.
    unsafe {
        wxr_ar_field_of_view_anchor_get_origin_from_anchor_transform(anchor, out.as_mut_ptr())
    };
    Float4x4(out)
}

/// Add one point to a polygon, as the two tangents ARKit's header defines.
///
/// The coordinates are tangents of the field angles rather than degrees: `1.0` is 45 degrees to the side,
/// and `(0, 0)` is straight ahead. The header's own frame, so this adds no convention of its own.
///
/// # Safety
///
/// `polygon_points` must be a live `ar_polygon_points_t` from the generated crate.
pub unsafe fn ar_polygon_points_add_point(polygon_points: *mut c_void, u: f32, v: f32) {
    // SAFETY: the caller's contract is the shim's.
    unsafe { wxr_ar_polygon_points_add_point(polygon_points, u, v) }
}

/// Add a slice of points to a polygon in one call.
///
/// # Safety
///
/// `polygon_points` must be a live `ar_polygon_points_t` from the generated crate.
pub unsafe fn ar_polygon_points_add_points(polygon_points: *mut c_void, points: &[Float2]) {
    // SAFETY: the caller's contract is the declaration's, and the slice is its length.
    unsafe { add_points(polygon_points, points.as_ptr(), points.len()) }
}

/// One point of a polygon, as `u` then `v`.
///
/// # Safety
///
/// `polygon_points` must be a live `ar_polygon_points_t` from the generated crate, and `index` less than
/// its count.
pub unsafe fn ar_polygon_points_get_point_at_index(
    polygon_points: *const c_void,
    index: usize,
) -> [f32; 2] {
    let mut out = [0.0f32; 2];
    // SAFETY: the caller's contract is the shim's, and `out` is two contiguous `f32`s.
    unsafe { wxr_ar_polygon_points_get_point_at_index(polygon_points, index, out.as_mut_ptr()) };
    out
}
