//! The input sources and the hand.
//!
//! Delegated from `wxr::Session`, which gets one implementation per type: the bodies live here.

use super::*;
use crate::sys::XrInputSource;

impl WebXrSession {
    pub(super) fn inputs_impl(
        &mut self,
        space: wxr::ReferenceSpace,
        out: &mut Vec<wxr::InputSource>,
    ) -> Result<(), wxr::Error> {
        // What is held now, not what was held last frame: the caller's vector is the one a frame loop
        // keeps, and every other list the session fills starts with the same line.
        out.clear();
        let Some(reference) = self.resolved_space(space)? else {
            return Ok(());
        };
        let Some(frame) = self.frame() else {
            return Ok(());
        };
        let Some(session) = self.inner.borrow().session.clone() else {
            return Ok(());
        };

        // A gamepad is the `xr-standard` mapping, which is a specification of its own and is what makes
        // the button order below mean anything: the trigger first, the squeeze second, the stick's click
        // fourth, and the stick's two axes after the touchpad's. A profile that does not follow it is a
        // profile this reads the wrong way - which is a thing the gamepad's own `mapping` says, and a thing
        // to handle the day one shows up.
        let held = session.input_sources();
        for index in 0..held.length() {
            let Some(source) = held.get(index) else {
                continue;
            };
            let handedness = match source.handedness() {
                XrHandedness::Left => wxr::Handedness::Left,
                XrHandedness::Right => wxr::Handedness::Right,
                XrHandedness::None | XrHandedness::__Invalid => wxr::Handedness::Unknown,
            };

            let grip = source
                .grip_space()
                .and_then(|space| frame.get_pose(&space, &reference));
            let aim = frame.get_pose(&source.target_ray_space(), &reference);
            // Whether that aim was measured or guessed, which is the one trust question a pose has that
            // `emulated_position` answers - and the target ray is the pose every source has, where a gaze
            // cursor has no grip at all.
            let emulated_position = grip
                .as_ref()
                .or(aim.as_ref())
                .is_some_and(|pose| pose.emulated_position());

            // The generated attribute names the DOM type and this backend leaves it to `web-sys`: a gamepad
            // is not WebXR's object, and mirroring it would be a second Rust type for one thing. It is read
            // once, and so are the two arrays below: each is a getter that hands back a fresh JS object, and
            // a frame asking a controller several questions should not make one object per question.
            let gamepad = haptics::gamepad(&source);
            let buttons = gamepad.as_ref().map(web_sys::Gamepad::buttons);
            let axes = gamepad.as_ref().map(web_sys::Gamepad::axes);
            let button = |index: u32| {
                buttons.as_ref().and_then(|buttons| {
                    buttons.get(index).dyn_into::<web_sys::GamepadButton>().ok()
                })
            };
            let axis = |index: u32| {
                axes.as_ref()
                    .and_then(|axes| axes.get(index).as_f64())
                    .unwrap_or(0.0) as f32
            };
            let (pad_x, pad_y) = (axis(0), axis(1));
            let (stick_x, stick_y) = (axis(2), axis(3));
            let (axis_x, axis_y) =
                if stick_x == 0.0 && stick_y == 0.0 && (pad_x != 0.0 || pad_y != 0.0) {
                    (pad_x, pad_y)
                } else {
                    (stick_x, stick_y)
                };
            // The trigger is one button with two answers - whether it is down and how far - so it is looked
            // up once, and the press and the value below both read that one answer.
            let trigger = button(0);

            // A source with no grip pose is an aim and nothing to hold - a gaze cursor - and it is not
            // untracked: it has a direction, and the direction is the whole of it.
            let tracked = grip.is_some() || aim.is_some();
            // How fast it is moving, from the grip - which is the part with a place, and the pose WebXR
            // reports a controller's speed on. A source with no grip pose has no speed to report either.
            let motion = grip.as_ref().and_then(motion);
            out.push(wxr::InputSource {
                // The same map the event handlers use, so a frame and an event name the same source the same
                // way - which is the whole reason the core has an id where WebXR has an object.
                id: self.sources.id(&source),
                handedness,
                target_ray_mode: input::target_ray_mode(&source),
                // A source with a `hand` is one with a skeleton to ask for, which is the whole of what WebXR
                // says about it: whether the fingers are tracked is `hand`'s answer, not this one's.
                hand: source.hand().is_some(),
                // And whether there is an actuator to send to, which is the gamepad's list being non-empty -
                // the one thing about a source that WebXR answers through the gamepad rather than through the
                // source itself.
                haptics: gamepad.as_ref().and_then(haptics::actuator_of).is_some(),
                // Whether the runtime draws this one itself, which a browser knows and the other two do not
                // have a way to say.
                skip_rendering: XrInputSource::skip_rendering(&source),
                emulated_position,
                motion,
                // No browser says whether a source is in a hand: `tracked` is the whole of what WebXR
                // reports about a controller's state.
                held: None,
                grip: grip
                    .map(|pose| transform(pose.transform()))
                    .unwrap_or(wxr::Pose::IDENTITY),
                aim: aim
                    .map(|pose| transform(pose.transform()))
                    .unwrap_or(wxr::Pose::IDENTITY),
                tracked,
                buttons: wxr::Buttons {
                    select: trigger.as_ref().is_some_and(|button| button.pressed()),
                    squeeze: button(1).is_some_and(|button| button.pressed()),
                    // The third reserved slot is the stick itself, pressed down. A controller whose stick
                    // is a touchpad has its click in the same slot, which is the core's one stick too.
                    thumbstick_click: button(3).is_some_and(|button| button.pressed()),
                    // No `xr-standard` slot is a menu: index 4 and up are the device's own buttons, and the
                    // platform's system button is reserved rather than exposed. Which of a controller's
                    // extra buttons opens a menu is a profile question this mapping cannot answer, so
                    // saying otherwise would report some other button as one the platform may keep.
                    menu: false,
                },
                axes: wxr::Axes {
                    trigger: trigger
                        .as_ref()
                        .map(|button| button.value() as f32)
                        .unwrap_or(0.0),
                    // The core has one pair of axes and `xr-standard` has two places they can come from:
                    // the touchpad in the first pair and the thumbstick in the second. A controller with
                    // only a pad - a Vive wand, a Daydream remote - reports it in the first pair and leaves
                    // the second at zero, so a nonzero first pair is the pad being used. A controller with
                    // a stick is bound the other way round, and a stick at rest reads the same zero a pad
                    // nobody is touching does.
                    //
                    // A gamepad's Y axis is positive down - the Gamepad specification calls -1 "forward" -
                    // and the core's is positive up.
                    thumbstick: wxr::glam::Vec2::new(axis_x, -axis_y),
                },
            });
        }
        Ok(())
    }
}

impl WebXrSession {
    /// A source's profile names, which are fixed for as long as the browser hands the same object over.
    ///
    /// No frame is needed: `profiles` is an attribute of the source and not of the pose it has this frame, so
    /// a source found in the registry answers even between frames. A name the browser gives as something other
    /// than a string is skipped rather than made up - an empty list is the honest answer for a source it
    /// cannot name, and the same one a session that never handed the source out gives.
    pub(super) fn profiles_impl(
        &mut self,
        source: wxr::InputId,
        out: &mut Vec<String>,
    ) -> Result<(), wxr::Error> {
        out.clear();
        let Some(input) = self.sources.get(source) else {
            return Ok(());
        };
        for profile in XrInputSource::profiles(&input).iter() {
            if let Some(profile) = profile.as_string() {
                out.push(profile);
            }
        }
        Ok(())
    }

    pub(super) fn hand_impl(
        &mut self,
        source: wxr::InputId,
        space: wxr::ReferenceSpace,
        out: &mut wxr::Hand,
    ) -> Result<(), wxr::Error> {
        out.clear();
        // Before the source and the hand: a handle this session never handed out is refused whether or not
        // that source exists, which is the order the other two backends use.
        let Some(reference) = self.resolved_space(space)? else {
            return Ok(());
        };
        let Some(input) = self.sources.get(source) else {
            return Ok(());
        };
        let Some(hand) = input.hand() else {
            return Ok(());
        };
        let Some(frame) = self.frame() else {
            return Ok(());
        };
        // The bulk way first, on a browser that has it: `fillPoses` and `fillJointRadii` are the
        // specification's answer to a skeleton being fifty questions, and a frame that answers them both has
        // answered for all twenty-five joints in two calls.
        if self.hand_in_bulk(&frame, &hand, &reference, out) {
            return Ok(());
        }
        // The way every browser can be asked, a joint at a time - and the same answer over more calls. A joint
        // it will not answer for is a joint that is not tracked, which is what `None` in an empty `Hand` already
        // means.
        for joint in wxr::HandJoint::ALL {
            let space = hand.get(hand_joint(joint));
            if let Some(pose) = frame.get_joint_pose(&space, &reference) {
                out.joints_mut()[joint.index()] = Some(wxr::Joint {
                    pose: transform(pose.transform()),
                    radius: pose.radius(),
                });
            }
        }
        Ok(())
    }

    /// Every joint of one hand in two calls, and whether the browser answered for all of them.
    ///
    /// Both or neither, and never a mixture: a [`wxr::Joint`] is a pose *and* a radius, and one of the two
    /// half-answered is a joint the caller would have to guess the rest of. They also fail together - both
    /// answer `false` when any one space had no pose - so there is nothing to gain from taking one without the
    /// other.
    ///
    /// `false` is not a failure, it is the common case: a browser without these methods, or a hand half out of
    /// view. A hand with one joint untracked is a hand whose joints want telling apart, which is what the
    /// joint-at-a-time path above can do and a bulk answer cannot say.
    fn hand_in_bulk(
        &self,
        frame: &XrFrame,
        hand: &XrHand,
        reference: &XrSpace,
        out: &mut wxr::Hand,
    ) -> bool {
        let spaces = js_sys::Array::new_with_length(wxr::HandJoint::COUNT as u32);
        for (index, joint) in wxr::HandJoint::ALL.iter().enumerate() {
            spaces.set(index as u32, JsValue::from(hand.get(hand_joint(*joint))));
        }
        let matrices = js_sys::Float32Array::new_with_length((wxr::HandJoint::COUNT * 16) as u32);
        let radii = js_sys::Float32Array::new_with_length(wxr::HandJoint::COUNT as u32);
        // Both caught, because a method that is not there is the ordinary answer rather than the broken one -
        // `fillPoses` is in the same specification module as the hand, but not in every browser that has hands.
        let posed = frame
            .fill_poses_with_f32_array(&spaces, reference, &matrices)
            .unwrap_or(false);
        let measured = frame
            .fill_joint_radii_with_f32_array(&spaces, &radii)
            .unwrap_or(false);
        if !posed || !measured {
            // And the joint-at-a-time path is the one below, which is where a browser without these methods
            // ends up. Said at `debug` because it is the answer to "why is this hand slow", which is a
            // question asked while profiling rather than one a page needs every frame.
            log::debug!(
                "wxr-webxr: this hand has no bulk answer, so it is asked a joint at a time"
            );
            return false;
        }
        log::debug!("wxr-webxr: a whole hand in two calls");
        let (matrices, radii) = (matrices.to_vec(), radii.to_vec());
        for joint in wxr::HandJoint::ALL {
            let start = joint.index() * 16;
            let Some(pose) = wxr::Pose::from_matrix(&matrices[start..][..16]) else {
                // A slot the browser said it had filled and left as zeros, which is not a pose and so is a
                // joint that is not tracked - the same answer as an empty `Hand`.
                continue;
            };
            out.joints_mut()[joint.index()] = Some(wxr::Joint {
                pose,
                radius: radii[joint.index()],
            });
        }
        true
    }
}
