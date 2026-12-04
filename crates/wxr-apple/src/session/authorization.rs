//! Asking the wearer for the permissions ARKit reports on, which is the other half of `authorization`.
//!
//! The core's [`wxr::Session::authorization`] says what the platform has decided. This is how an app gets
//! the question asked when the answer is [`wxr::Authorization::NotDetermined`]: a prompt is a thing the
//! platform owns and only some platforms have, so it is an Apple method rather than a `Session` one - a
//! runtime with no permission model has already answered, and there is nothing for the core to say.
//!
//! **The answer does not come back here.** ARKit puts the prompt up and calls its handler on a queue of its
//! own, so this returns at once and the answer appears where it always does, in
//! [`wxr::Session::authorization`]. That is deliberate: a frame loop should not
//! block on a person deciding, and the same slot answers a query, a request and a change of mind in the
//! settings app, so there is one place to read rather than three.
//!
//! **What can be asked about is what a provider names.** The features whose providers carry a permission are
//! the ones this maps: hand tracking, planes, meshes, anchors and the light, with hit testing asking the
//! room's permission because it reads the room's providers. Everything else - the layer's shape, the
//! display's rate, haptics - is not something the wearer is asked about, so a request for it asks nothing
//! rather than opening an empty prompt.

use super::AppleSession;

impl AppleSession {
    /// Ask ARKit to put the permission question up for `feature`, if the wearer has not answered it yet.
    ///
    /// Returns at once: the answer arrives on ARKit's queue and is read from [`wxr::Session::authorization`]
    /// afterwards, which is also where a refusal already given is reported - a denied capability does not
    /// prompt again. Nothing happens for a feature no provider gates, or on a session whose providers never
    /// came up at all.
    pub fn request_authorization(&mut self, feature: wxr::Features) {
        if let Some(arkit) = &self.arkit {
            arkit.request_authorization(feature);
        }
    }
}
