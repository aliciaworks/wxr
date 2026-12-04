// The CompositorServices and ARKit calls whose C type is a `simd` vector, written in the one place that ABI
// can be expressed exactly.
//
// `simd_float4x4` is returned in four SIMD registers (q0-q3), `simd_float4` in one (q0), and `simd_float2`
// is passed in one (d0). Rust cannot name any of those in a stable `extern "C"` signature - `simd_ffi` is
// unstable - and a `[f32; N]` struct uses a different ABI: it is returned via `x8`/in `s0-s3` and passed in
// separate 32-bit registers, so a declaration written in `sys.rs` would compile, link, and read the wrong
// register - a zero or uninitialised memory, not an error. Clang, compiling against Apple's own headers,
// gets these right, and the plain `float`/`float[16]` signatures on either side of this shim are the ABI
// Rust can speak.

#include <ARKit/ARKit.h>
#include <CompositorServices/CompositorServices.h>
#include <simd/simd.h>
#include <string.h>

// MARK: - CompositorServices

// Writes the transform from a view's space to the device's into `out`.
void wxr_cp_view_get_transform(cp_view_t view, float out[16]) {
    simd_float4x4 transform = cp_view_get_transform(view);
    memcpy(out, &transform, sizeof(transform));
}

// Writes the projection matrix for one of a drawable's views into `out`.
void wxr_cp_drawable_compute_projection(cp_drawable_t drawable,
                                        cp_axis_direction_convention convention,
                                        size_t view_index,
                                        float out[16]) {
    simd_float4x4 projection = cp_drawable_compute_projection(drawable, convention, view_index);
    memcpy(out, &projection, sizeof(projection));
}

// Sets a drawable's reverse-Z depth range, far component first - the order its own getter reads.
void wxr_cp_drawable_set_depth_range(cp_drawable_t drawable, float far, float near) {
    cp_drawable_set_depth_range(drawable, simd_make_float2(far, near));
}

// Reads a drawable's depth range back, far component first - the pair the compositor is using, which is the
// layer configuration's until an app sets one.
void wxr_cp_drawable_get_depth_range(cp_drawable_t drawable, float out[2]) {
    simd_float2 range = cp_drawable_get_depth_range(drawable);
    memcpy(out, &range, sizeof(range));
}

// MARK: - ARKit

// Writes the transform from an anchor's space to the origin's into `out`.
void wxr_ar_anchor_get_origin_from_anchor_transform(ar_anchor_t anchor, float out[16]) {
    simd_float4x4 transform = ar_anchor_get_origin_from_anchor_transform(anchor);
    memcpy(out, &transform, sizeof(transform));
}

// Writes where a hand anchor is into `out`.
void wxr_ar_hand_anchor_get_origin_from_anchor_transform(ar_hand_anchor_t anchor, float out[16]) {
    simd_float4x4 transform = ar_hand_anchor_get_origin_from_anchor_transform(anchor);
    memcpy(out, &transform, sizeof(transform));
}

// Writes the transform from an environment probe anchor's space to ARKit's world origin into `out`.
//
// The probe's environment texture is a cube around this anchor, so the light estimate integrated from it is
// in the anchor's own space - which is what the core's `Session::light_probe_pose` hands to an app that wants
// the primary direction in its own frame.
void wxr_ar_environment_probe_anchor_get_origin_from_anchor_transform(
    ar_environment_probe_anchor_t anchor, float out[16]) {
    simd_float4x4 transform = ar_environment_probe_anchor_get_origin_from_anchor_transform(anchor);
    memcpy(out, &transform, sizeof(transform));
}

// Writes the transform that takes a point in one eye's space to the device's into `out`.
//
// A viewpoint's transform is a `simd_float4x4` returned by value, so it crosses here for the reason every
// other matrix does; the two calls are named apart because the header names them apart.
void wxr_ar_viewpoint_properties_get_device_from_left_viewpoint_transform(
    ar_viewpoint_properties_t properties, float out[16]) {
    simd_float4x4 transform =
        ar_viewpoint_properties_get_device_from_left_viewpoint_transform(properties);
    memcpy(out, &transform, sizeof(transform));
}

void wxr_ar_viewpoint_properties_get_device_from_right_viewpoint_transform(
    ar_viewpoint_properties_t properties, float out[16]) {
    simd_float4x4 transform =
        ar_viewpoint_properties_get_device_from_right_viewpoint_transform(properties);
    memcpy(out, &transform, sizeof(transform));
}

// Writes where a room anchor is in ARKit's world into `out`.
//
// A room answers its own transform as well as the generic anchor call does; the room-specific name is the
// one that says the anchor is a room, and the one a reader of this file can look up in room_tracking.h.
void wxr_ar_room_anchor_get_origin_from_anchor_transform(ar_room_anchor_t anchor, float out[16]) {
    simd_float4x4 transform = ar_room_anchor_get_origin_from_anchor_transform(anchor);
    memcpy(out, &transform, sizeof(transform));
}

// Whether a room anchor contains the point passed as three floats, which is in ARKit's world.
//
// The point is a `simd_float3`, passed in one register that a stable Rust `extern` cannot name, so it crosses
// here as three `float`s and is built into the vector on this side.
bool wxr_ar_room_anchor_contains_point(ar_room_anchor_t anchor, float x, float y, float z) {
    return ar_room_anchor_contains_point(anchor, simd_make_float3(x, y, z));
}

// Writes the transform from a plane extent's space to the plane anchor carrying it into `out`.
//
// A plane anchor's own transform puts the origin where ARKit first saw the plane; as the plane grows, the
// rectangle moves and turns under that origin. The extent's transform is where the rectangle now sits in the
// anchor's space, so the anchor's transform composed with this one is the rectangle's centre - which is the
// pose the core calls a plane's.
void wxr_ar_plane_extent_get_plane_anchor_from_plane_extent_transform(ar_plane_extent_t extent,
                                                                      float out[16]) {
    simd_float4x4 transform = ar_plane_extent_get_plane_anchor_from_plane_extent_transform(extent);
    memcpy(out, &transform, sizeof(transform));
}

// Writes the transform from a skeleton joint to the hand anchor that holds it into `out`.
//
// The same shape as the hand anchor's own transform above, and the same reason it is here: the function
// returns a `simd_float4x4` by value. It is also the call that decides whether this backend can offer hand
// tracking at all - the joint transforms ARKit's *C* API hands over are what a skeleton is made of, and
// without them the anchors would be a palm and nothing else.
void wxr_ar_skeleton_joint_get_anchor_from_joint_transform(ar_skeleton_joint_t joint, float out[16]) {
    simd_float4x4 transform = ar_skeleton_joint_get_anchor_from_joint_transform(joint);
    memcpy(out, &transform, sizeof(transform));
}

// Returns a world anchor the runtime will keep at the transform passed in `in`.
ar_world_anchor_t wxr_ar_world_anchor_create_with_origin_from_anchor_transform(const float in[16]) {
    simd_float4x4 transform;
    memcpy(&transform, in, sizeof(transform));
    return ar_world_anchor_create_with_origin_from_anchor_transform(transform);
}

// Returns a camera region anchor watching the rectangle the transform names, sized in metres.
ar_camera_region_anchor_t wxr_ar_camera_region_anchor_create_with_parameters(const float in[16],
                                                                             float width,
                                                                             float height,
                                                                             intptr_t enhancement) {
    simd_float4x4 transform;
    memcpy(&transform, in, sizeof(transform));
    return ar_camera_region_anchor_create_with_parameters(
        transform, width, height, (ar_camera_region_camera_enhancement_t)enhancement);
}

// Writes where a world anchor is now into `out`.
void wxr_ar_world_anchor_get_origin_from_anchor_transform(ar_world_anchor_t anchor, float out[16]) {
    simd_float4x4 transform = ar_world_anchor_get_origin_from_anchor_transform(anchor);
    memcpy(out, &transform, sizeof(transform));
}

// Writes an accessory's estimated velocity, in metres per second, into `out`.
//
// Three floats, not `sizeof(simd_float3)`: the SIMD type is sixteen bytes wide with a fourth lane that is
// padding, and copying the whole of it into a `float[3]` would write past the end.
void wxr_ar_accessory_anchor_get_velocity(ar_accessory_anchor_t anchor, float out[3]) {
    simd_float3 velocity = ar_accessory_anchor_get_velocity(anchor);
    memcpy(out, &velocity, 3 * sizeof(float));
}

// Writes an accessory's estimated angular velocity, in radians per second, into `out`.
void wxr_ar_accessory_anchor_get_angular_velocity(ar_accessory_anchor_t anchor, float out[3]) {
    simd_float3 velocity = ar_accessory_anchor_get_angular_velocity(anchor);
    memcpy(out, &velocity, 3 * sizeof(float));
}

// Writes the transform from an accessory anchor's space to the origin's into `out`, corrected the way the
// caller asked: `none` is where the accessory actually is, and `rendered` is where to draw it so it lands
// over the physical object in passthrough.
void wxr_ar_accessory_anchor_get_origin_from_anchor_transform_with_correction(
    ar_accessory_anchor_t anchor, ar_transform_correction_t correction, float out[16]) {
    simd_float4x4 transform =
        ar_accessory_anchor_get_origin_from_anchor_transform_with_correction(anchor, correction);
    memcpy(out, &transform, sizeof(transform));
}

// Writes where one of an accessory's named locations is, in the anchor's space, into `out`.
void wxr_ar_accessory_anchor_get_anchor_from_location_transform_with_correction(
    ar_accessory_anchor_t anchor, const char *location_name, ar_transform_correction_t correction,
    float out[16]) {
    simd_float4x4 transform =
        ar_accessory_anchor_get_anchor_from_location_transform_with_correction(anchor, location_name,
                                                                              correction);
    memcpy(out, &transform, sizeof(transform));
}

// An accessory's name as ARKit gives it, or NULL when it has none - the header allows that, where the
// generated binding was taught the pointer is never null and would panic on the answer it documents.
const char *wxr_ar_accessory_get_name(ar_accessory_t accessory) {
    return ar_accessory_get_name(accessory);
}

// A reference object's name, which ARKit documents as nullable for the same reason: a reference loaded
// without a name has none, and the generated getter would panic on the answer its own header allows.
const char *wxr_ar_reference_object_get_name(ar_reference_object_t reference_object) {
    return ar_reference_object_get_name(reference_object);
}

// Writes a barcode's physical size in metres into `out`: width first, then height, then the depth of the
// surface it is printed on.
//
// Three floats and not `sizeof(simd_float3)`, for the same reason as the accessory velocities above: the
// SIMD type is sixteen bytes wide with a fourth lane that is padding.
void wxr_ar_barcode_anchor_get_extent(ar_barcode_anchor_t anchor, float out[3]) {
    simd_float3 extent = ar_barcode_anchor_get_extent(anchor);
    memcpy(out, &extent, 3 * sizeof(float));
}

// Writes a camera frame's intrinsics into `out`.
//
// Twelve floats, not nine: `simd_float3x3` stores each three-float column in a four-float lane, so the
// padding is part of the value the caller must leave room for.
void wxr_ar_camera_frame_parameters_get_intrinsics(
    ar_camera_frame_parameters_t parameters, float out[12]) {
    simd_float3x3 intrinsics = ar_camera_frame_parameters_get_intrinsics(parameters);
    memcpy(out, &intrinsics, sizeof(intrinsics));
}

// Writes a camera frame's extrinsics into `out`.
void wxr_ar_camera_frame_parameters_get_extrinsics(
    ar_camera_frame_parameters_t parameters, float out[16]) {
    simd_float4x4 extrinsics = ar_camera_frame_parameters_get_extrinsics(parameters);
    memcpy(out, &extrinsics, sizeof(extrinsics));
}

// Writes a scanned object's bounding box centre into `out`.
//
// The box is axis-aligned in the anchor's own frame - the frame whose centre and axes the reference was
// scanned around - so the centre and extent below are what a caller needs to size and place a model, and
// the corners are centre plus or minus half the extent.
void wxr_ar_object_axis_aligned_bounding_box_get_center(
    ar_object_axis_aligned_bounding_box_t box, float out[3]) {
    simd_float3 center = ar_object_axis_aligned_bounding_box_get_center(box);
    memcpy(out, &center, sizeof(center));
}

// Writes a scanned object's bounding box extent into `out`, in metres along the anchor's three axes.
void wxr_ar_object_axis_aligned_bounding_box_get_extent(
    ar_object_axis_aligned_bounding_box_t box, float out[3]) {
    simd_float3 extent = ar_object_axis_aligned_bounding_box_get_extent(box);
    memcpy(out, &extent, sizeof(extent));
}

// Writes a field-of-view anchor's transform into `out`: where the boundary polygon sits in ARKit's world.
void wxr_ar_field_of_view_anchor_get_origin_from_anchor_transform(
    ar_field_of_view_anchor_t anchor, float out[16]) {
    simd_float4x4 transform = ar_field_of_view_anchor_get_origin_from_anchor_transform(anchor);
    memcpy(out, &transform, sizeof(transform));
}

// Adds one point to a polygon, given as the two tangent coordinates ARKit's header defines.
//
// `simd_float2` is passed in one register (`d0`), which a Rust `[f32; 2]` is not, so the pair goes through
// here rather than through a declaration in `sys`.
void wxr_ar_polygon_points_add_point(ar_polygon_points_t polygon_points, float u, float v) {
    ar_polygon_points_add_point(polygon_points, simd_make_float2(u, v));
}

// Writes one polygon point into `out`: its `u` tangent first, then its `v`.
void wxr_ar_polygon_points_get_point_at_index(ar_polygon_points_t polygon_points, size_t index,
                                              float out[2]) {
    simd_float2 point = ar_polygon_points_get_point_at_index(polygon_points, index);
    memcpy(out, &point, sizeof(point));
}

// Creates a world anchor marked to be shared with the other participants of a SharePlay session.
//
// The transform is a `simd_float4x4`, passed by value in four SIMD registers, so the same copy-and-call
// shape as `wxr_ar_world_anchor_create_with_origin_from_anchor_transform` above.
ar_world_anchor_t wxr_ar_world_anchor_shared_with_nearby_participants_create(const float in[16]) {
    simd_float4x4 transform;
    memcpy(&transform, in, sizeof(transform));
    return ar_world_anchor_shared_with_nearby_participants_create(transform);
}
