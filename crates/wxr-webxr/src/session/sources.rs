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

        crate::sampler::sample_inputs(&session, &frame, &reference, &self.sources, out, |_, _| {});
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
