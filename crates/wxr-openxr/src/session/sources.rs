//! The input sources and the hands.
//!
//! Delegated from `wxr::Session`, which gets one implementation per type: the bodies live here and the
//! trait is the list of what is answered.

use super::*;

impl OpenXrSession {
    pub(super) fn inputs_impl(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::InputSource>,
    ) -> Result<(), wxr::Error> {
        // Before the early return below: a session with no input extension has an empty list to report, not
        // whatever the caller was holding when it asked.
        out.clear();
        // The space before the input extension: a handle this session never made is refused whether or not
        // there are hands to read with it, which is the same answer `views` gives. A session with no hands
        // still has spaces of its own, and still answers with no sources for them.
        let Some(index) = self.space_index(space) else {
            return Err(wxr::Error::NoSpace(space.kind));
        };
        let reference = &self.spaces[index];
        let Some(hands) = self.hands.as_mut() else {
            return Ok(());
        };
        hands.read(&self.session, reference, self.predicted, out);
        Ok(())
    }
}

impl OpenXrSession {
    /// The profile names for one source: the eyes' fixed one, or what the runtime reports for a hand.
    ///
    /// OpenXR has one current interaction profile per user path rather than a list, and an unknown or absent
    /// profile is `Path::NULL` - a runtime that has none, which is the same empty answer a source this session
    /// did not hand out gets. The name is the runtime's own, the `/interaction_profiles/...` path that
    /// `xrPathToString` gives back, and not one of WebXR's short names.
    pub(super) fn profiles_impl(
        &mut self,
        source: wxr::InputId,
        out: &mut Vec<String>,
    ) -> Result<(), wxr::Error> {
        out.clear();
        let Some(hands) = self.hands.as_ref() else {
            return Ok(());
        };
        if let Some(profile) = hands.fixed_profile(source) {
            out.push(profile.to_owned());
            return Ok(());
        }
        let Some(user) = hands.user_path(source) else {
            return Ok(());
        };
        let profile = self
            .session
            .current_interaction_profile(user)
            .map_err(|error| wxr::Error::Present(format!("{error:?}").into()))?;
        if profile != xr::Path::NULL
            && let Ok(name) = self.instance.path_to_string(profile)
        {
            out.push(name);
        }
        Ok(())
    }

    /// The runtime's name for one source, in the user's language, from `xrGetInputSourceLocalizedName` -
    /// asked for the user path and the interaction profile together, which is the "left" and the "Oculus
    /// Touch Controller" halves in one string.
    ///
    /// A hand's user path comes from the hand and the eyes' from their own, because the eyes are not a hand.
    /// A source this session never handed out has neither, and a runtime with no name for the path is `None`
    /// rather than an error: this is a label, and a session that cannot label a controller can still draw one.
    pub(super) fn input_source_name_impl(&self, source: wxr::InputId) -> Option<String> {
        let hands = self.hands.as_ref()?;
        let user = hands
            .user_path(source)
            .or_else(|| hands.gaze_path(source))?;
        let flags = xr::InputSourceLocalizedNameFlags::USER_PATH
            | xr::InputSourceLocalizedNameFlags::INTERACTION_PROFILE;
        self.session
            .input_source_localized_name(user, flags)
            .ok()
            .filter(|name| !name.is_empty())
    }

    /// The rate a source's haptic device plays samples at, which is `xrGetDeviceSampleRateFB`.
    ///
    /// `XR_FB_haptic_pcm` resamples whatever rate it is handed, so this is not what
    /// [`play_pcm`](wxr::Session::play_pcm) requires - it is the rate that needs no resampling, which is the
    /// one an app authoring its own effect should use. A source with no output path, a session with no hands,
    /// and a runtime without the extension are all `Unsupported`: they are the same answer to the same
    /// question.
    pub fn haptic_sample_rate(&self, source: wxr::InputId) -> Result<f32, wxr::Error> {
        let Some(hands) = self.hands.as_ref() else {
            return Err(wxr::Error::Unsupported("haptics".into()));
        };
        hands
            .sample_rate(&self.session, source)
            .map_err(wxr::Error::from)
    }

    pub(super) fn hand_impl(
        &mut self,
        source: wxr::InputId,
        space: wxr::ReferenceSpace,
        out: &mut wxr::Hand,
    ) -> Result<(), wxr::Error> {
        // Before the space lookup, because that is the one path out of here that has no skeleton to write:
        // a hand refused for a space this session never made would otherwise leave the last frame's joints in
        // the caller's hand, which is a hand drawn where the runtime never said it was. `Hands::hand` clears
        // too, but only once it has been reached.
        out.clear();
        // The space first, for the reason `inputs` gives.
        let Some(index) = self.space_index(space) else {
            return Err(wxr::Error::NoSpace(space.kind));
        };
        let reference = &self.spaces[index];
        let Some(hands) = self.hands.as_ref() else {
            return Ok(());
        };
        hands.hand(source.get() as usize, reference, self.predicted, out);
        Ok(())
    }
}
