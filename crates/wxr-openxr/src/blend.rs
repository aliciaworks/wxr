//! Which environment blend mode the compositor is asked for, given the mode the app asked for.
//!
//! OpenXR's blend mode is not a session setting: `xrEnumerateEnvironmentBlendModes` lists what the display can
//! do, highest runtime preference first, and the application chooses one of those modes per frame in
//! `xrEndFrame`. So the core's `SessionMode` is a preference among that list rather than a switch, and this is
//! where the preference is turned into one of the runtime's own answers.
//!
//! An AR session wants see-through, alpha blending before additive because a camera underlay is the common
//! case; a VR or inline one wants the picture to replace the world. A runtime that offers none of the preferred
//! kind still gets a session, with its own first choice and a line in the log, because a display that cannot do
//! what was asked is not a reason to refuse one.

use openxr as xr;

/// The blend mode to put in `xrEndFrame`, for a display that offers `supported`.
///
/// `supported` is the runtime's list, so it is never empty: [`crate::OpenXr::load`] refuses a runtime that
/// offers no mode at all. The first entry is the runtime's own preference and is the fallback.
pub(crate) fn blend_for(
    supported: &[xr::EnvironmentBlendMode],
    mode: wxr::SessionMode,
) -> xr::EnvironmentBlendMode {
    let preferred: &[xr::EnvironmentBlendMode] = match mode {
        wxr::SessionMode::ImmersiveAr => &[
            xr::EnvironmentBlendMode::ALPHA_BLEND,
            xr::EnvironmentBlendMode::ADDITIVE,
        ],
        wxr::SessionMode::ImmersiveVr | wxr::SessionMode::Inline => {
            &[xr::EnvironmentBlendMode::OPAQUE]
        }
    };
    if let Some(blend) = preferred.iter().find(|blend| supported.contains(blend)) {
        return *blend;
    }
    let fallback = supported[0];
    log::info!(
        "wxr-openxr: a {mode:?} session asked for {preferred:?}, which this display does not offer; using {fallback:?}"
    );
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPAQUE: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::OPAQUE;
    const ADDITIVE: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::ADDITIVE;
    const ALPHA: xr::EnvironmentBlendMode = xr::EnvironmentBlendMode::ALPHA_BLEND;

    #[test]
    fn an_ar_session_takes_alpha_before_additive() {
        // The list is the runtime's preference order, not the app's: additive is earlier, and alpha is still
        // what an AR session asks for.
        assert_eq!(
            blend_for(&[OPAQUE, ADDITIVE, ALPHA], wxr::SessionMode::ImmersiveAr),
            ALPHA
        );
    }

    #[test]
    fn an_ar_session_without_alpha_takes_additive() {
        assert_eq!(
            blend_for(&[OPAQUE, ADDITIVE], wxr::SessionMode::ImmersiveAr),
            ADDITIVE
        );
    }

    #[test]
    fn a_vr_session_takes_opaque_even_when_the_runtime_prefers_otherwise() {
        assert_eq!(
            blend_for(&[ALPHA, OPAQUE], wxr::SessionMode::ImmersiveVr),
            OPAQUE
        );
    }

    #[test]
    fn a_display_with_none_of_the_preferred_modes_still_answers() {
        // A see-through display asked for a VR session: the runtime's first choice is the session's, rather
        // than a refusal the app would have no way to act on.
        assert_eq!(
            blend_for(&[ALPHA, ADDITIVE], wxr::SessionMode::ImmersiveVr),
            ALPHA
        );
        assert_eq!(blend_for(&[OPAQUE], wxr::SessionMode::ImmersiveAr), OPAQUE);
    }
}
