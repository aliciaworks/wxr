//! The frame's input sources, and the checks on what the stub gave them.
//!
//! Kept out of `tick` for the reason `tick` is kept out of `lib`: the file-size limit, with the seam in the
//! same place as the rest - one module per question a frame answers. This one is input, and the sources are
//! needed again below for the skeletons, so it answers with them rather than swallowing them.

use super::*;

/// Read this frame's sources and, once, check what the stub put in them.
pub(super) fn read(
    board: &mut Board,
    session: &mut wxr_webxr::WebXrSession,
    space: wxr::ReferenceSpace,
) -> Result<Vec<wxr::InputSource>, String> {
    // The sources, which are the frame's half of input: where the hands are and how they are aimed. What they
    // *do* arrives as events above, because that is where WebXR puts it.
    let mut sources = Vec::new();
    if let Err(error) = session.inputs(space, &mut sources) {
        say(&format!("inputs failed: {error}"));
    }
    if !board.input_said && !sources.is_empty() {
        board.input_said = true;
        for source in &sources {
            say(&format!(
                "  {:?} hand, {:?}, id {}, aiming from ({:.3}, {:.3}, {:.3})",
                source.handedness,
                source.target_ray_mode,
                source.id.get(),
                source.aim.position.x,
                source.aim.position.y,
                source.aim.position.z,
            ));
        }
        // The stub's controller has a pad where `xr-standard` puts one - the first pair of axes - and leaves
        // the stick pair at zero. The core has one pair of axes, so a backend that read only the stick would
        // call this controller centred; the pad at `(0.25, -0.5)` is the reading that says it did not.
        for source in &sources {
            let stick = source.axes.thumbstick;
            if (stick.x - 0.25).abs() > 1e-6 || (stick.y - 0.5).abs() > 1e-6 {
                return Err(format!(
                    "a pad at (0.25, -0.5) was read as ({}, {}): the stick pair is not the only one",
                    stick.x, stick.y
                ));
            }
        }
        // The stick's click is the fourth `xr-standard` button, and the stub presses it on the left only: a
        // mapping from the wrong index would come back as neither, or as both.
        let clicked: Vec<(wxr::Handedness, bool)> = sources
            .iter()
            .map(|source| (source.handedness, source.buttons.thumbstick_click))
            .collect();
        if clicked
            != [
                (wxr::Handedness::Left, true),
                (wxr::Handedness::Right, false),
            ]
        {
            return Err(format!(
                "the stick click was read as {clicked:?}, not left true and right false"
            ));
        }
        say("the left controller's stick was pressed and the right's was not");
        // And the names the stub gives each controller, in the order the browser has them: a list copied as
        // it stands, which is what `XRInputSource.profiles` is.
        for source in &sources {
            let mut profiles = Vec::new();
            if let Err(error) = session.profiles(source.id, &mut profiles) {
                return Err(format!("profiles failed: {error}"));
            }
            let names: Vec<&str> = profiles.iter().map(String::as_str).collect();
            if names != ["wxr-stub", "generic-trigger-squeeze"] {
                return Err(format!(
                    "the stub's profiles were read as {names:?}, not the two it gave"
                ));
            }
        }
        say("both controllers' profiles came through as the stub gave them");
        // Two answers the stub gives differently by hand: it draws the right model, and the left hand's
        // place is a guess. A run that lost either bit would report both hands the same.
        let said: Vec<(wxr::Handedness, bool, bool)> = sources
            .iter()
            .map(|s| (s.handedness, s.skip_rendering, s.emulated_position))
            .collect();
        if said
            != [
                (wxr::Handedness::Left, false, true),
                (wxr::Handedness::Right, true, false),
            ]
        {
            return Err(format!(
                "the two flags were read as {said:?}, not left (false, true) and right (true, false)"
            ));
        }
        say("the runtime drew the right model and called the left hand's place a guess");
        // And how fast each source is moving, which the stub reports on the grip pose: both halves here, so the
        // check that the head lost nothing is not the only shape the conversion is tried against.
        for source in &sources {
            match source.motion {
                Some(motion)
                    if motion.linear_velocity.is_some()
                        && motion.angular_velocity.is_some_and(|turn| {
                            (turn - wxr::glam::Vec3::new(0.0, 0.5, 0.0)).length() < 1e-6
                        }) => {}
                ref other => {
                    return Err(format!("a controller's motion came through as {other:?}"));
                }
            }
        }
        say("both controllers' speeds came through, half by half");
    }

    Ok(sources)
}
