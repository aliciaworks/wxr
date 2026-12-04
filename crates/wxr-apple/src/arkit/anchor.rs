//! World anchors: the places ARKit keeps fixed, and the callbacks that add and remove them.
//!
//! Separate from `arkit`'s provider setup for the reason `plane` and `mesh` are: this is one answer about one
//! provider, with its own asynchronous completion, and the module that starts every provider was already the
//! longest of them.

use std::ffi::c_void;

use objc2::rc::Retained;
use objc2_ar_kit::{ar_error_t, ar_world_anchor_t, ar_world_tracking_provider_t};
use wxr::glam::Mat4;

use super::ArKit;
use crate::sys;

impl ArKit {
    /// Whether world anchors can be made: the world-tracking provider is up and the room's permission was
    /// not refused.
    pub fn has_anchors(&self) -> bool {
        self.world.is_some() && self.permits(wxr::Features::ANCHORS)
    }

    /// A world anchor at `origin_from_anchor`, a transform in the session's own origin.
    ///
    /// ARKit adds an anchor to the world-tracking provider *asynchronously* - the completion says whether
    /// it took - so the handle comes back now and the pose is read later, which is the shape the core asks
    /// for anyway: an anchor is a name to ask by, not a pose to cache.
    ///
    /// `None` when there is no world-tracking provider, because an anchor without one is a place nobody
    /// is keeping.
    pub fn add_anchor(&mut self, origin_from_anchor: Mat4) -> Option<wxr::Anchor> {
        self.world.as_ref()?;
        let name = self.next_slot();
        // SAFETY: the transform is ours, and a create returns a `+1` object that the `Retained` below
        // takes ownership of.
        let raw = unsafe {
            sys::ar_world_anchor_create_with_origin_from_anchor_transform(sys::Float4x4(
                origin_from_anchor.to_cols_array(),
            ))
        };
        // SAFETY: a `+1` object from ARKit, which is exactly what `Retained` owns.
        let world_anchor = unsafe { Retained::from_raw(raw.cast::<ar_world_anchor_t>()) }?;
        let world = self.world.as_ref()?;
        // SAFETY: the provider and the anchor are both live, and the completion is a no-op because the
        // anchor is already ours.
        unsafe {
            ar_world_tracking_provider_t::add_anchor_f(
                &world.provider,
                &world_anchor,
                std::ptr::null_mut(),
                anchor_added,
            );
        }
        self.anchors.insert(name, world_anchor);
        Some(wxr::Anchor::new(name))
    }

    /// A world anchor at `origin_from_anchor` that ARKit also offers to the other participants of a SharePlay
    /// session.
    ///
    /// The handle is the same kind [`ArKit::add_anchor`] returns and is released the same way; what differs is
    /// where ARKit puts it. A shared anchor is not persisted across reboots - the header gives it the
    /// SharePlay session's lifetime - so naming it with [`ArKit::anchor_id`] names a place only while that
    /// session lasts. Sharing needs visionOS 26 and has to be available when the anchor is made: an ordinary
    /// anchor does not become shared later, and a shared one made before a session starts is ARKit's to
    /// refuse.
    ///
    /// `None` when there is no world-tracking provider, when this system has no shared anchors, or when ARKit
    /// declines to make one.
    pub fn add_shared_anchor(&mut self, origin_from_anchor: Mat4) -> Option<wxr::Anchor> {
        self.world.as_ref()?;
        if !objc2::available!(visionos = 26.0) {
            return None;
        }
        let name = self.next_slot();
        // SAFETY: the transform is ours, and a create returns a `+1` object the `Retained` below owns.
        let raw = unsafe {
            sys::ar_world_anchor_shared_with_nearby_participants_create(sys::Float4x4(
                origin_from_anchor.to_cols_array(),
            ))
        };
        // SAFETY: a `+1` object from ARKit, which is exactly what `Retained` owns.
        let world_anchor = unsafe { Retained::from_raw(raw.cast::<ar_world_anchor_t>()) }?;
        let world = self.world.as_ref()?;
        // SAFETY: the provider and the anchor are both live, and the completion is a no-op because the
        // anchor is already ours.
        unsafe {
            ar_world_tracking_provider_t::add_anchor_f(
                &world.provider,
                &world_anchor,
                std::ptr::null_mut(),
                anchor_added,
            );
        }
        self.anchors.insert(name, world_anchor);
        Some(wxr::Anchor::new(name))
    }

    /// What ARKit calls this anchor, which is the name that outlives this session.
    ///
    /// The identifier is filled in when ARKit makes the anchor rather than when it first tracks it, so this
    /// answers as soon as there is an anchor to ask about - including one a restore has just found, which is
    /// why the mailbox is read first. Asking is also what makes a place one to keep: see
    /// [`ArKit::release_anchor`].
    pub fn anchor_id(&mut self, anchor: wxr::Anchor) -> Option<wxr::AnchorId> {
        self.drain();
        let id = self
            .anchors
            .get(&anchor.id())
            .map(|anchor| Self::identifier(anchor))?;
        self.named.insert(id);
        Some(id)
    }

    /// Whether this anchor is marked for the other participants of a SharePlay session to see.
    ///
    /// ARKit's own answer rather than a flag remembered beside the handle: the marker is part of the anchor,
    /// and a handle this session did not hand out has no anchor to ask about. `Some(false)` on a system
    /// without sharing, because an anchor there is never shared.
    pub fn anchor_is_shared(&mut self, anchor: wxr::Anchor) -> Option<bool> {
        self.drain();
        let world_anchor = self.anchors.get(&anchor.id())?;
        if !objc2::available!(visionos = 26.0) {
            return Some(false);
        }
        // SAFETY: the anchor is live, and asking what it is marked with does not consume it.
        Some(unsafe { ar_world_anchor_t::is_shared_with_nearby_participants(world_anchor) })
    }

    /// Where an anchor is now, in the session's own origin.
    ///
    /// `None` until the provider has tracked it and while it has lost it, which is what the core's
    /// `anchor_pose` means by a place that is not there. An anchor that was never added, or whose add failed,
    /// is never tracked and so never answers with its creation transform.
    pub fn anchor_pose(&mut self, anchor: wxr::Anchor) -> Option<Mat4> {
        self.drain();
        let world_anchor = self.anchors.get(&anchor.id())?;
        // SAFETY: the anchor is live, and asking whether it is tracked does not consume it.
        if !unsafe { ar_world_anchor_t::is_tracked(world_anchor) } {
            return None;
        }
        // SAFETY: the anchor is live, and reading a transform from one does not consume it.
        let transform = unsafe {
            sys::ar_world_anchor_get_origin_from_anchor_transform(
                std::ptr::from_ref(world_anchor).cast::<c_void>(),
            )
        };
        Some(Mat4::from_cols_array(&transform.0))
    }

    /// Gives a handle back, and the place with it unless it has a name.
    ///
    /// A world anchor the provider accepted is persisted across device restarts until it is explicitly
    /// removed, so what happens here depends on whether the app asked for the name: an anchor it never named
    /// is removed - there is no way to ask for it again, and leaving it would fill the room with places
    /// nobody can reach - while one it did name is only dropped, because the core's release gives back the
    /// handle and leaves the name for [`wxr::Session::restore_anchor`] or
    /// [`wxr::Session::delete_persistent_anchor`] to deal with.
    ///
    /// Two handles can name one place, because `restore_anchor` answers a name this session already holds
    /// with a second handle on the same object; such a name is one the app asked for, so the provider is
    /// never told to remove it and the second handle keeps working after the first goes.
    pub fn release_anchor(&mut self, anchor: wxr::Anchor) {
        let Some(world_anchor) = self.anchors.remove(&anchor.id()) else {
            // A handle that is still waiting for a copy names no object yet. Dropping the wait is enough:
            // the completion finds no slot for it and gives the anchor back.
            self.waiting.remove(&anchor.id());
            return;
        };
        if self.named.contains(&Self::identifier(&world_anchor)) {
            return;
        }
        let Some(world) = &self.world else {
            return;
        };
        // SAFETY: the provider and the anchor are both live. The completion is a no-op: the anchor has been
        // given back, and the provider holds it until the removal finishes.
        unsafe {
            ar_world_tracking_provider_t::remove_anchor_f(
                &world.provider,
                &world_anchor,
                std::ptr::null_mut(),
                anchor_removed,
            );
        }
    }
}

/// The completion `anchor` hands ARKit: the add is asynchronous, and the anchor is already in the map, so
/// there is nothing here but to not be surprised by the answer.
///
/// # Safety
///
/// Called by ARKit with the context the caller passed.
unsafe extern "C-unwind" fn anchor_added(
    _context: *mut c_void,
    _anchor: &ar_world_anchor_t,
    _success: bool,
    _error: Option<&ar_error_t>,
) {
}

/// The completion for a released anchor, which has nothing left to do: the handle is out of the map and the
/// provider owns the object until it has finished removing it.
///
/// # Safety
///
/// Called by ARKit with the context the caller passed.
unsafe extern "C-unwind" fn anchor_removed(
    _context: *mut c_void,
    _anchor: &ar_world_anchor_t,
    _success: bool,
    _error: Option<&ar_error_t>,
) {
}
