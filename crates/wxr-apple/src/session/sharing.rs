//! Anchors the other people in a SharePlay call can see.
//!
//! A shared world anchor is the same place for everyone in the call: ARKit matches the anchors each
//! participant's device makes and keeps them together, so a spot one person points at is a spot everyone can
//! put something on. The core's [`wxr::Anchor`] is a handle, and sharing needs no second kind of it - only a
//! way to make one shared and a way to ask whether it is.
//!
//! **Availability is a session state, not a capability.** The world-tracking provider is told when a SharePlay
//! call starts and ends; an anchor made in between is shared, and one made outside is only local. That is why
//! there is no [`wxr::Features`] bit for this: the answer can turn from false to true without a new session,
//! so it is asked each time rather than remembered as a capability.
//!
//! **The place is given in a space, like every other anchor.** `Session::anchor` takes a reference space and
//! a pose in it, and so does [`AppleSession::add_shared_anchor`]; the world-space arithmetic is the same and
//! belongs to the session rather than to the promise that the anchor will be shared.

use wxr::glam::Mat4;

use super::AppleSession;

impl AppleSession {
    /// A world anchor at `pose` in `space` that the other participants of a SharePlay session can see.
    ///
    /// The handle is released with [`wxr::Session::release_anchor`] like any other. It is not persisted
    /// across reboots: the header gives a shared anchor the SharePlay session's lifetime, so a name asked
    /// for with [`wxr::Session::anchor_id`] names a place only while the call lasts.
    ///
    /// Fails with [`wxr::Error::NoSpace`] for a space this session did not hand out, and
    /// [`wxr::Error::Unsupported`] when there is no world-tracking provider, when the system is older than
    /// visionOS 26, or when ARKit declines to make the anchor - including a call that is not under way, for
    /// which there is nothing to share with.
    pub fn add_shared_anchor(
        &mut self,
        space: wxr::ReferenceSpace,
        pose: wxr::Pose,
    ) -> Result<wxr::Anchor, wxr::Error> {
        if !self.has_space(space) {
            return Err(wxr::Error::NoSpace(space.kind));
        }
        let world_from_anchor = self.world_from_space(space) * Mat4::from(pose.transform());
        self.arkit
            .as_mut()
            .and_then(|arkit| arkit.add_shared_anchor(world_from_anchor))
            .ok_or_else(|| wxr::Error::Unsupported("shared anchors".into()))
    }

    /// Whether this anchor is marked for the other participants of a SharePlay session to see.
    ///
    /// `None` for a handle this session did not hand out. `Some(false)` is a local anchor, and also every
    /// anchor on a system where sharing does not exist.
    pub fn anchor_is_shared(&mut self, anchor: wxr::Anchor) -> Option<bool> {
        self.arkit.as_mut()?.anchor_is_shared(anchor)
    }

    /// Whether an anchor made now would be shared with the other participants of a SharePlay session.
    ///
    /// False when there is no call under way, when the call ended, and on a system older than visionOS 26.
    /// The answer is ARKit's latest, so a call starting or ending is seen without a new session.
    pub fn anchor_sharing_available(&self) -> bool {
        self.arkit
            .as_ref()
            .is_some_and(|arkit| arkit.anchor_sharing_available())
    }
}
