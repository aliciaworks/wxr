//! A hand's surface, which is `XR_FB_hand_tracking_mesh`.
//!
//! Hand tracking gives a skeleton: the joints, where they are, and how thick the finger is at each. A hand
//! drawn from that is a hand made of beads, and this is the skin over it - the vertices, the triangles, and
//! the four joints that move each vertex. The runtime computes the mesh once and hands it over; what changes
//! per frame is where the joints are, which is the `wxr::Hand` the core already reads.
//!
//! **The data is fetched, not tracked.** `xrGetHandMeshFB` is a two-call pull: the first call with every
//! capacity zero asks how big the arrays are, and the second fills them. This method does both, and the
//! specification promises the answer is constant for the life of the instance - so it is worth calling once
//! and keeping rather than once a frame.
//!
//! **The vocabulary is this backend's.** WebXR's hand input has joints and no mesh, and visionOS reports
//! joints and no skinned surface. A core [`wxr::Mesh`] is a patch of room with an identity and a clock, which
//! a hand is not, so [`HandMesh`] and [`OpenXrSession::hand_meshes`] are inherent names here.
//!
//! **The mesh is in the hand's own space.** The bind poses are where the joints sit before a frame moves them,
//! and the vertices are in that same space, so drawing it means taking each vertex from its joints' bind poses
//! to where those joints are now - which is what the blend indices and weights are for. Nothing here takes a
//! reference space: the mesh does not move, the skeleton does.

use super::*;

/// One hand's mesh: the surface, the triangles, and the skeleton that skins it.
#[derive(Clone, PartialEq, Debug)]
pub struct HandMesh {
    /// Which hand this is.
    pub hand: wxr::Handedness,
    /// The corners, in the hand's bind space, in metres.
    pub vertices: Vec<HandVertex>,
    /// Triangles into [`HandMesh::vertices`], three at a time.
    pub indices: Vec<u16>,
    /// The skeleton the vertices are bound to, indexed the way the blend indices are.
    pub joints: Vec<HandBone>,
}

/// One corner of a hand mesh, with the joints that move it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HandVertex {
    /// Where the corner is in the bind pose, in metres.
    pub position: wxr::glam::Vec3,
    /// Which way the surface faces there.
    pub normal: wxr::glam::Vec3,
    /// The texture coordinate for this corner.
    pub uv: wxr::glam::Vec2,
    /// The four joints that move this corner, as indices into [`HandMesh::joints`].
    pub joints: [u16; 4],
    /// How much each of the four joints moves it, from 0 to 1, summing to 1.
    pub weights: [f32; 4],
}

/// One joint of the mesh's skeleton, which is the hand's joints plus the palm.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HandBone {
    /// Which joint this is, or `None` for the palm - OpenXR has a joint there and the core has no name for
    /// it, because a palm is not a joint of anything.
    pub joint: Option<wxr::HandJoint>,
    /// Where the joint sits in the bind pose, in the hand's own space.
    pub bind_pose: wxr::Pose,
    /// How thick the finger is at the joint in the bind pose, in metres.
    pub radius: f32,
    /// The bone this one hangs from, as an index into [`HandMesh::joints`], or `None` for the root.
    pub parent: Option<u16>,
}

impl OpenXrSession {
    /// Both hands' meshes, in the order the hands were declared.
    ///
    /// The arrays are constant for the life of the instance, so this is worth calling once and keeping rather
    /// than once a frame. `Unsupported` is a runtime without `XR_FB_hand_tracking_mesh`, or a session with no
    /// hands at all; a hand the runtime gave no tracker, or no mesh for, is left out.
    pub fn hand_meshes(&self) -> Result<Vec<HandMesh>, wxr::Error> {
        let Some(table) = self.instance.exts().fb_hand_tracking_mesh.as_ref() else {
            return Err(wxr::Error::Unsupported("hand mesh".into()));
        };
        let table = *table;
        let Some(hands) = &self.hands else {
            return Err(wxr::Error::Unsupported("hand tracking".into()));
        };
        let mut out = Vec::new();
        for (hand, tracker) in hands.trackers() {
            let mesh = fetch(hand, tracker, &table)?;
            // A hand the runtime has no surface for is a hand with no mesh, not a mesh of nothing.
            if !mesh.vertices.is_empty() {
                out.push(mesh);
            }
        }
        Ok(out)
    }
}

/// One hand's mesh, in the two calls the extension asks for.
fn fetch(
    hand: wxr::Handedness,
    tracker: &xr::HandTracker,
    table: &xr::raw::HandTrackingMeshFB,
) -> Result<HandMesh, wxr::Error> {
    // The arrays, filled by the runtime. Each is kept beside the structure so its pointer stays valid for the
    // call that writes into it.
    let mut joints: Vec<openxr_sys::Posef> = Vec::new();
    let mut radii: Vec<f32> = Vec::new();
    let mut parents: Vec<openxr_sys::HandJointEXT> = Vec::new();
    let mut positions: Vec<openxr_sys::Vector3f> = Vec::new();
    let mut normals: Vec<openxr_sys::Vector3f> = Vec::new();
    let mut uvs: Vec<openxr_sys::Vector2f> = Vec::new();
    let mut blend_indices: Vec<openxr_sys::Vector4sFB> = Vec::new();
    let mut blend_weights: Vec<openxr_sys::Vector4f> = Vec::new();
    let mut indices: Vec<i16> = Vec::new();

    let mut info = openxr_sys::HandTrackingMeshFB {
        ty: openxr_sys::HandTrackingMeshFB::TYPE,
        next: std::ptr::null_mut(),
        joint_capacity_input: 0,
        joint_count_output: 0,
        joint_bind_poses: std::ptr::null_mut(),
        joint_radii: std::ptr::null_mut(),
        joint_parents: std::ptr::null_mut(),
        vertex_capacity_input: 0,
        vertex_count_output: 0,
        vertex_positions: std::ptr::null_mut(),
        vertex_normals: std::ptr::null_mut(),
        vertex_u_vs: std::ptr::null_mut(),
        vertex_blend_indices: std::ptr::null_mut(),
        vertex_blend_weights: std::ptr::null_mut(),
        index_capacity_input: 0,
        index_count_output: 0,
        indices: std::ptr::null_mut(),
    };

    // The size query: every capacity zero and every array null, which asks for the counts. The runtime may
    // answer with success and the counts, or refuse for a size that is too small - both mean the counts are
    // now what to allocate.
    // SAFETY: the tracker belongs to this session's live instance, and `info` is a fully built structure whose
    // arrays are null and capacities zero, which the specification allows for the query.
    let query = unsafe { (table.get_hand_mesh)(tracker.as_raw(), &mut info) };
    if query != openxr_sys::Result::SUCCESS && query != openxr_sys::Result::ERROR_SIZE_INSUFFICIENT
    {
        return Err(rejected("ask for a hand's mesh size", query));
    }

    let mut result = query;
    for attempt in 0..4 {
        // The counts from the last call are the capacities of this one. A count that grew between two calls is
        // what the retry is for, not something to trust the first answer about.
        joints.resize(
            info.joint_count_output as usize,
            openxr_sys::Posef::default(),
        );
        radii.resize(info.joint_count_output as usize, 0.0);
        parents.resize(
            info.joint_count_output as usize,
            openxr_sys::HandJointEXT::default(),
        );
        positions.resize(
            info.vertex_count_output as usize,
            openxr_sys::Vector3f::default(),
        );
        normals.resize(
            info.vertex_count_output as usize,
            openxr_sys::Vector3f::default(),
        );
        uvs.resize(
            info.vertex_count_output as usize,
            openxr_sys::Vector2f::default(),
        );
        blend_indices.resize(
            info.vertex_count_output as usize,
            openxr_sys::Vector4sFB::default(),
        );
        blend_weights.resize(
            info.vertex_count_output as usize,
            openxr_sys::Vector4f::default(),
        );
        indices.resize(info.index_count_output as usize, 0);

        info.joint_capacity_input = joints.len() as u32;
        info.joint_bind_poses = joints.as_mut_ptr();
        info.joint_radii = radii.as_mut_ptr();
        info.joint_parents = parents.as_mut_ptr();
        info.vertex_capacity_input = positions.len() as u32;
        info.vertex_positions = positions.as_mut_ptr();
        info.vertex_normals = normals.as_mut_ptr();
        info.vertex_u_vs = uvs.as_mut_ptr();
        info.vertex_blend_indices = blend_indices.as_mut_ptr();
        info.vertex_blend_weights = blend_weights.as_mut_ptr();
        info.index_capacity_input = indices.len() as u32;
        info.indices = indices.as_mut_ptr();

        // SAFETY: the tracker and the table are the ones the size query used, every pointer in `info` is the
        // start of a vector sized to the capacity beside it, and every vector outlives the call.
        result = unsafe { (table.get_hand_mesh)(tracker.as_raw(), &mut info) };
        if result == openxr_sys::Result::SUCCESS {
            break;
        }
        if result != openxr_sys::Result::ERROR_SIZE_INSUFFICIENT || attempt == 3 {
            return Err(rejected("read a hand's mesh", result));
        }
        // The runtime refused before writing, and left the counts it needs in the structure; the next pass
        // allocates them.
    }
    if result != openxr_sys::Result::SUCCESS {
        return Err(rejected("read a hand's mesh", result));
    }

    // On success the counts are what was written, which may be less than what was allocated.
    joints.truncate(info.joint_count_output as usize);
    radii.truncate(info.joint_count_output as usize);
    parents.truncate(info.joint_count_output as usize);
    positions.truncate(info.vertex_count_output as usize);
    normals.truncate(info.vertex_count_output as usize);
    uvs.truncate(info.vertex_count_output as usize);
    blend_indices.truncate(info.vertex_count_output as usize);
    blend_weights.truncate(info.vertex_count_output as usize);
    indices.truncate(info.index_count_output as usize);

    let count = joints.len();
    let bones = joints
        .iter()
        .enumerate()
        .map(|(index, pose)| bone(index, count, *pose, radii[index], parents[index]))
        .collect();
    let vertices = positions
        .iter()
        .enumerate()
        .map(|(index, position)| HandVertex {
            position: vec3(*position),
            normal: vec3(normals[index]),
            uv: vec2(uvs[index]),
            // The runtime writes the four joints as signed shorts, and a joint index is never negative.
            joints: [
                blend_indices[index].x as u16,
                blend_indices[index].y as u16,
                blend_indices[index].z as u16,
                blend_indices[index].w as u16,
            ],
            weights: [
                blend_weights[index].x,
                blend_weights[index].y,
                blend_weights[index].z,
                blend_weights[index].w,
            ],
        })
        .collect();
    Ok(HandMesh {
        hand,
        vertices,
        // The indices are signed in the structure for no reason a triangle cares about; a triangle index is
        // never negative.
        indices: indices.iter().map(|index| *index as u16).collect(),
        joints: bones,
    })
}

/// One mesh joint as the core's answer, given the runtime's arrays for it.
fn bone(
    index: usize,
    count: usize,
    pose: openxr_sys::Posef,
    radius: f32,
    parent: openxr_sys::HandJointEXT,
) -> HandBone {
    HandBone {
        // OpenXR's list is the core's with a palm in front, so index 0 is the palm - which the core has no name
        // for, because a palm is not a joint of anything - and every other joint is one further along.
        joint: index
            .checked_sub(1)
            .and_then(|joint| wxr::HandJoint::ALL.get(joint).copied()),
        bind_pose: crate::pose(pose),
        radius,
        // A parent that is not one of the mesh's own joints, or the joint itself, is the root: OpenXR leaves
        // the root's parent as a value outside the array, and which value is not something to rely on.
        parent: u16::try_from(parent.into_raw())
            .ok()
            .filter(|parent| (*parent as usize) < count && *parent as usize != index),
    }
}

fn vec3(v: openxr_sys::Vector3f) -> wxr::glam::Vec3 {
    wxr::glam::Vec3::new(v.x, v.y, v.z)
}

fn vec2(v: openxr_sys::Vector2f) -> wxr::glam::Vec2 {
    wxr::glam::Vec2::new(v.x, v.y)
}

/// Turn the runtime's answer into the core's, with the error text a call that the runtime refused gets.
fn rejected(what: &str, result: openxr_sys::Result) -> wxr::Error {
    wxr::Error::Rejected(format!("could not {what}: {result:?}").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pose() -> openxr_sys::Posef {
        openxr_sys::Posef {
            orientation: openxr_sys::Quaternionf {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                w: 1.0,
            },
            position: openxr_sys::Vector3f {
                x: 1.0,
                y: 2.0,
                z: 3.0,
            },
        }
    }

    /// The mesh's joints are OpenXR's, palm first, and the core's are the same list without the palm - so
    /// index 1 is the wrist and index 25 is the tip of the little finger.
    #[test]
    fn a_mesh_joint_is_the_core_joint_one_along() {
        let palm = bone(0, 26, pose(), 0.01, openxr_sys::HandJointEXT::from_raw(-1));
        assert_eq!(palm.joint, None);
        assert_eq!(palm.bind_pose.position, wxr::glam::Vec3::new(1.0, 2.0, 3.0));
        let wrist = bone(1, 26, pose(), 0.01, openxr_sys::HandJointEXT::from_raw(-1));
        assert_eq!(wrist.joint, Some(wxr::HandJoint::Wrist));
        let tip = bone(25, 26, pose(), 0.01, openxr_sys::HandJointEXT::from_raw(24));
        assert_eq!(tip.joint, Some(wxr::HandJoint::PinkyFingerTip));
    }

    /// A parent outside the array is the root; so is a joint that names itself. The runtime's choice of
    /// sentinel for the root is not part of the contract, so neither is relied on.
    #[test]
    fn a_parent_outside_the_skeleton_is_the_root() {
        let outside = bone(3, 26, pose(), 0.01, openxr_sys::HandJointEXT::from_raw(-1));
        assert_eq!(outside.parent, None);
        let itself = bone(3, 26, pose(), 0.01, openxr_sys::HandJointEXT::from_raw(3));
        assert_eq!(itself.parent, None);
        let wrist = bone(3, 26, pose(), 0.01, openxr_sys::HandJointEXT::from_raw(1));
        assert_eq!(wrist.parent, Some(1));
    }
}
