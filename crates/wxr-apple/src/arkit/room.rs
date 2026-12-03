//! Rooms: which one the wearer is in, what it is made of, and the mesh that encloses it.
//!
//! ARKit's room tracker is the only provider that answers about a *whole* room rather than a patch of one:
//! plane detection gives the surfaces and scene reconstruction gives the triangles, and this groups both into
//! the room they are in and adds the room's own closed mesh. The core has no word for a room - WebXR has no
//! room, and this is the only API here that can name one - so the capability is backend-inherent, beside
//! [`crate::AppleSession::barcodes`] rather than in [`wxr::Session`].
//!
//! **A pull, like planes and meshes.** `ar_room_tracking_provider_copy_all_room_anchors` answers with every
//! room ARKit knows now, and `..._copy_current_room_anchor` with the one the wearer is inside, so there is no
//! update handler and no mailbox: a frame asks and gets this frame's answer.
//!
//! **Membership is identifiers, not anchors.** A room names the plane and mesh anchors inside it by UUID, and
//! the core's [`wxr::Plane::id`] and [`wxr::Mesh::id`] are the first four bytes of exactly those UUIDs. The
//! fold is repeated here so a caller can join a room to the planes and meshes it already has without carrying
//! sixteen bytes around.
//!
//! **The room's mesh is the room's, not the anchors'.** [`wxr::Session::meshes`] is every triangle patch
//! ARKit is tracing; a room's geometry is the closed surface of that room, which is what a renderer wants to
//! draw a wall through or a collision solver wants to seal. It is `None` until ARKit has traced enough of
//! the room to close it, which is a real state and not a failure.

use std::ffi::c_void;
use std::time::Duration;

use objc2::rc::Retained;
use objc2_ar_kit::{
    ar_data_providers_t, ar_identifiers_t, ar_room_anchor_t, ar_room_anchors_t,
    ar_room_tracking_configuration_t, ar_room_tracking_provider_t,
};
use wxr::glam::Mat4;

use super::mesh::read_mesh;
use super::{ArKit, as_data_provider};
use crate::sys;

/// One room ARKit has traced.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    /// ARKit's identifier for the room, the same sixteen bytes for as long as the room exists.
    pub identifier: [u8; 16],
    /// Whether this is the room the wearer is inside now.
    pub current: bool,
    /// Where the room's anchor sits in ARKit's world, which is the core's [`wxr::SpaceKind::Local`].
    pub pose: wxr::Pose,
    /// When ARKit last changed the room, on the session's clock.
    pub last_changed: Duration,
    /// The [`wxr::Plane::id`]s of the plane anchors inside the room.
    pub planes: Vec<u32>,
    /// The [`wxr::Mesh::id`]s of the scene-reconstruction anchors inside the room.
    pub meshes: Vec<u32>,
    /// The room's own closed mesh, or `None` before ARKit has traced enough of it to close.
    pub geometry: Option<wxr::Mesh>,
}

/// Room tracking: the provider the rooms come from.
pub(super) struct Rooms {
    /// Held for the session's lifetime, like every other provider: dropping it is not how a provider is
    /// removed from a running session, and nothing here would want to.
    provider: Retained<ar_room_tracking_provider_t>,
}

impl Rooms {
    /// Start room tracking, or `None` on a device that does not support it.
    ///
    /// # Safety
    ///
    /// `providers` must be a live collection.
    pub(super) unsafe fn start(providers: &ar_data_providers_t) -> Option<Self> {
        // SAFETY: the calls build ARKit objects and hand the provider to the collection the session retains;
        // support is asked first, because a provider on a device that has none answers nothing.
        unsafe {
            if !ar_room_tracking_provider_t::is_supported() {
                return None;
            }
            let configuration = ar_room_tracking_configuration_t::new();
            let provider = ar_room_tracking_provider_t::new(&configuration);
            ar_data_providers_t::add_data_provider(providers, as_data_provider(&provider));
            Some(Self { provider })
        }
    }

    /// Every room ARKit knows, read fresh.
    pub(super) fn all(&self) -> Vec<Room> {
        // SAFETY: the provider is live, and the enumerator only reads the anchors it is handed.
        unsafe {
            let anchors = ar_room_tracking_provider_t::all_room_anchors(&self.provider);
            let mut out = Vec::new();
            ar_room_anchors_t::enumerate_anchors_f(
                &anchors,
                std::ptr::from_mut(&mut out).cast::<c_void>(),
                collect,
            );
            out
        }
    }

    /// The room the wearer is inside, or `None` when ARKit is not tracking one as current.
    pub(super) fn current(&self) -> Option<Room> {
        // SAFETY: the provider is live, and a non-null answer is a `+1` the `Retained` takes from here.
        unsafe {
            let anchor = ar_room_tracking_provider_t::current_room_anchor(&self.provider)?;
            Some(room_of(&anchor))
        }
    }
}

impl ArKit {
    /// Whether room tracking came up, which is a property of the device and not of a frame.
    pub fn has_rooms(&self) -> bool {
        self.rooms.is_some()
    }

    /// Every room ARKit knows, read fresh.
    ///
    /// A copy like [`ArKit::planes`] and [`ArKit::meshes`]: ARKit re-traces a room as it learns more about
    /// it, and a stale copy of a wall that moved is the one thing a room is meant not to be.
    pub fn rooms(&self) -> Vec<Room> {
        self.rooms.as_ref().map_or_else(Vec::new, Rooms::all)
    }

    /// The room the wearer is inside, or `None` when ARKit is not tracking one as current.
    pub fn current_room(&self) -> Option<Room> {
        self.rooms.as_ref()?.current()
    }
}

/// ARKit's enumerator: one room into the vector the caller made.
///
/// # Safety
///
/// Called by ARKit with the context of the `Vec<Room>` the caller passed, and a live anchor.
unsafe extern "C-unwind" fn collect(context: *mut c_void, anchor: &ar_room_anchor_t) -> bool {
    // SAFETY: the context is the vector `all` made for this enumeration, and the anchor is live.
    unsafe { (*context.cast::<Vec<Room>>()).push(room_of(anchor)) };
    true
}

/// One room anchor, copied out of it.
///
/// # Safety
///
/// `anchor` must be a live room anchor.
unsafe fn room_of(anchor: &ar_room_anchor_t) -> Room {
    // SAFETY: the anchor is live; every getter below reads only it, and each collection it returns is `+1`
    // and dropped before this function returns.
    unsafe {
        let transform = sys::ar_anchor_get_origin_from_anchor_transform(
            std::ptr::from_ref(anchor).cast::<c_void>(),
        );
        let (_, orientation, position) =
            Mat4::from_cols_array(&transform.0).to_scale_rotation_translation();
        let mut identifier = [0u8; 16];
        ar_room_anchor_t::identifier(anchor, &mut identifier);
        let last_changed = Duration::from_secs_f64(ar_room_anchor_t::timestamp(anchor).max(0.0));
        let pose = wxr::Pose {
            position,
            orientation,
        };
        let mesh = read_mesh(
            &ar_room_anchor_t::geometry(anchor),
            pose,
            fold(identifier),
            last_changed,
        );
        Room {
            identifier,
            current: ar_room_anchor_t::is_current_room(anchor),
            pose,
            last_changed,
            planes: ids(&ar_room_anchor_t::plane_anchor_identifiers(anchor)),
            meshes: ids(&ar_room_anchor_t::mesh_anchor_identifiers(anchor)),
            // A geometry ARKit has not traced has no vertices, and an empty mesh is not one a caller can
            // draw or collide with - so the absence is `None` rather than a mesh of nothing.
            geometry: (!mesh.vertices.is_empty() && !mesh.indices.is_empty()).then_some(mesh),
        }
    }
}

/// The identifiers in a collection, folded to the names the core carries.
///
/// # Safety
///
/// `identifiers` must be a live collection.
unsafe fn ids(identifiers: &ar_identifiers_t) -> Vec<u32> {
    let mut out: Vec<[u8; 16]> = Vec::new();
    // SAFETY: the collection is live, and the enumerator only reads the identifiers it is handed.
    unsafe {
        ar_identifiers_t::enumerate_identifiers_f(
            identifiers,
            std::ptr::from_mut(&mut out).cast::<c_void>(),
            collect_identifier,
        );
    }
    out.into_iter().map(fold).collect()
}

/// ARKit's enumerator: one identifier into the vector `ids` made.
///
/// # Safety
///
/// Called by ARKit with the context of the `Vec<[u8; 16]>` the caller made, and a live identifier.
unsafe extern "C-unwind" fn collect_identifier(
    context: *mut c_void,
    identifier: &mut [u8; 16],
) -> bool {
    // SAFETY: the context is the vector `ids` made for this enumeration.
    unsafe { (*context.cast::<Vec<[u8; 16]>>()).push(*identifier) };
    true
}

/// The 32-bit name the core carries, from the first four bytes of ARKit's UUID.
///
/// The same fold `planes` and `meshes` make, so a room's membership joins to those lists by value.
fn fold(identifier: [u8; 16]) -> u32 {
    u32::from_le_bytes([identifier[0], identifier[1], identifier[2], identifier[3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room's identifier folds to the same 32 bits a plane's and a mesh's do - the first four bytes, little
    /// endian - which is what lets a caller join a room's membership to the anchors it already has.
    #[test]
    fn an_identifier_folds_to_the_name_the_core_carries() {
        let identifier = [
            0x12, 0x34, 0x56, 0x78, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20,
        ];
        assert_eq!(fold(identifier), 0x7856_3412);
    }
}
