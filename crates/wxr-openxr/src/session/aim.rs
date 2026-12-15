//! A hand's aim, which is `XR_FB_hand_tracking_aim`.
//!
//! Hand tracking says where the joints are; this says where the hand *points* and how hard each finger is
//! pinching. The runtime computes both from the skeleton - an aim is a ray through the index finger, not a
//! joint - and writes them into a `XrHandTrackingAimStateFB` chained into the joint locations of an
//! `xrLocateHandJointsEXT` call. That is why this lives here rather than beside the skeleton: the skeleton is
//! a pull the crate's safe wrapper already makes, and the aim is one more structure in the same call, which
//! the wrapper has no room to carry.
//!
//! **The vocabulary is this backend's.** WebXR's hand input has a joint space per finger and no aim; visionOS
//! reports joint poses and no discrete pinch. A core type would be one two of the three could never fill, so
//! [`HandAim`] and [`OpenXrSession::hand_aims`] are inherent names here.
//!
//! **The pose is read in a space the caller names, at the frame's own time.** It goes through `baseSpace` the
//! way a joint does, and the time is the frame's predicted display time - so it is meaningful after
//! [`wxr::Session::begin`] and not before. `VALID` is the runtime's own answer as to whether the pose is a
//! place it measured this frame; when it is false the pose is `None`, which is the honest answer rather than
//! the last place the hand was.
//!
//! **A hand the runtime is not tracking is left out.** `isActive` false is a hand with no skeleton this frame,
//! and an aim written for it would be a pose the runtime did not measure. The call itself failing is the
//! extension or the session being wrong, and that is an error.

use openxr_sys::HandTrackingAimFlagsFB;

use super::*;

/// One hand's aim for the frame in progress.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HandAim {
    /// Which hand this is.
    pub hand: wxr::Handedness,
    /// Whether the runtime computed an aim at all this frame, which is `COMPUTED`.
    pub computed: bool,
    /// Where the hand points in the space the caller named, or `None` when the runtime did not mark the
    /// pose valid.
    pub pose: Option<wxr::Pose>,
    /// Which fingers the runtime says are pinching.
    pub pinching: Pinching,
    /// How hard each finger pinches, index to little, from 0 to 1.
    pub pinch: [f32; 4],
    /// Whether the wearer is making the gesture the runtime reserves for the system.
    pub system_gesture: bool,
    /// Whether this is the wearer's dominant hand.
    pub dominant: bool,
    /// Whether the menu control is pressed, as the aim reports it.
    pub menu: bool,
}

/// Which of the four fingers are pinching, from the aim's per-finger flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Pinching {
    /// The index finger, which is the pinch a hand-interaction profile turns into a select.
    pub index: bool,
    /// The middle finger.
    pub middle: bool,
    /// The ring finger.
    pub ring: bool,
    /// The little finger.
    pub little: bool,
}

impl OpenXrSession {
    /// Both hands' aims, in the order the hands were declared.
    ///
    /// `Unsupported` is a runtime or a system without `XR_FB_hand_tracking_aim` or `XR_EXT_hand_tracking`,
    /// or a space this session did not hand out - the same refusals the other capabilities here answer with.
    /// A hand with no skeleton this frame is left out of the list rather than reported with no pose.
    pub fn hand_aims(&self, space: wxr::ReferenceSpace) -> Result<Vec<HandAim>, wxr::Error> {
        let Some(base) = self.reference(space) else {
            return Err(wxr::Error::NoSpace(space.kind));
        };
        if self.instance.exts().fb_hand_tracking_aim.is_none() {
            return Err(wxr::Error::Unsupported("hand aim".into()));
        }
        let Some(table) = self.instance.exts().ext_hand_tracking.as_ref() else {
            return Err(wxr::Error::Unsupported("hand tracking".into()));
        };
        let table = *table;
        let Some(hands) = &self.hands else {
            return Err(wxr::Error::Unsupported("hand tracking".into()));
        };

        let mut out = Vec::new();
        for (hand, tracker) in hands.trackers() {
            let locate = openxr_sys::HandJointsLocateInfoEXT {
                ty: openxr_sys::HandJointsLocateInfoEXT::TYPE,
                next: std::ptr::null(),
                base_space: base.as_raw(),
                time: self.predicted,
            };
            // The aim is the only structure this call wants back; the joints are the array the runtime has
            // to have somewhere to write while it fills it, and none of them are read.
            let mut aim = openxr_sys::HandTrackingAimStateFB::out(std::ptr::null_mut());
            let mut joints = std::mem::MaybeUninit::<
                [openxr_sys::HandJointLocationEXT; openxr_sys::HAND_JOINT_COUNT_EXT],
            >::uninit();
            let mut locations = openxr_sys::HandJointLocationsEXT {
                ty: openxr_sys::HandJointLocationsEXT::TYPE,
                next: aim.as_mut_ptr().cast(),
                is_active: false.into(),
                joint_count: openxr_sys::HAND_JOINT_COUNT_EXT as u32,
                joint_locations: joints.as_mut_ptr().cast(),
            };
            // SAFETY: the session is live, the tracker belongs to it, the locate info is fully initialised,
            // and the two out-parameters - the joint array and the chained aim - are writable and outlive the
            // call. The array is uninitialised on purpose: the runtime writes every entry it reports.
            let result =
                unsafe { (table.locate_hand_joints)(tracker.as_raw(), &locate, &mut locations) };
            if result != openxr_sys::Result::SUCCESS || !bool::from(locations.is_active) {
                continue;
            }
            // SAFETY: success is the runtime's promise that it wrote the chained structure it was handed.
            out.push(read(hand, unsafe { aim.assume_init() }));
        }
        Ok(out)
    }
}

/// The aim state as this backend's answer, flag by flag.
fn read(hand: wxr::Handedness, aim: openxr_sys::HandTrackingAimStateFB) -> HandAim {
    let status = aim.status;
    let has = |flag| status.contains(flag);
    HandAim {
        hand,
        computed: has(HandTrackingAimFlagsFB::COMPUTED),
        // A pose the runtime did not mark valid is not one it measured this frame, so it is absent rather
        // than the last place the hand pointed.
        pose: has(HandTrackingAimFlagsFB::VALID).then(|| crate::pose(aim.aim_pose)),
        pinching: Pinching {
            index: has(HandTrackingAimFlagsFB::INDEX_PINCHING),
            middle: has(HandTrackingAimFlagsFB::MIDDLE_PINCHING),
            ring: has(HandTrackingAimFlagsFB::RING_PINCHING),
            little: has(HandTrackingAimFlagsFB::LITTLE_PINCHING),
        },
        pinch: [
            aim.pinch_strength_index,
            aim.pinch_strength_middle,
            aim.pinch_strength_ring,
            aim.pinch_strength_little,
        ],
        system_gesture: has(HandTrackingAimFlagsFB::SYSTEM_GESTURE),
        dominant: has(HandTrackingAimFlagsFB::DOMINANT_HAND),
        menu: has(HandTrackingAimFlagsFB::MENU_PRESSED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An aim state with one position and one strength set, so a test can vary only the flags.
    fn state(status: HandTrackingAimFlagsFB) -> openxr_sys::HandTrackingAimStateFB {
        openxr_sys::HandTrackingAimStateFB {
            ty: openxr_sys::HandTrackingAimStateFB::TYPE,
            next: std::ptr::null_mut(),
            status,
            aim_pose: openxr_sys::Posef {
                position: openxr_sys::Vector3f {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                },
                ..Default::default()
            },
            pinch_strength_index: 0.5,
            pinch_strength_middle: 0.0,
            pinch_strength_ring: 0.0,
            pinch_strength_little: 0.0,
        }
    }

    /// The runtime's `VALID` flag is what makes a pose an answer: without it the aim is a computed ray the
    /// runtime did not measure this frame, and the last place the hand pointed is not where it is now.
    #[test]
    fn an_aim_without_the_valid_flag_has_no_pose() {
        let aim = read(
            wxr::Handedness::Left,
            state(HandTrackingAimFlagsFB::COMPUTED),
        );
        assert!(aim.computed);
        assert_eq!(aim.pose, None);
    }

    /// A valid aim keeps its pose, and the per-finger flags are read one at a time rather than as a set.
    #[test]
    fn a_valid_aim_keeps_its_pose_and_its_flags() {
        let status = HandTrackingAimFlagsFB::COMPUTED
            | HandTrackingAimFlagsFB::VALID
            | HandTrackingAimFlagsFB::INDEX_PINCHING
            | HandTrackingAimFlagsFB::DOMINANT_HAND;
        let aim = read(wxr::Handedness::Right, state(status));
        assert_eq!(aim.hand, wxr::Handedness::Right);
        assert_eq!(
            aim.pose.map(|pose| pose.position),
            Some(wxr::glam::Vec3::new(1.0, 2.0, 3.0))
        );
        assert!(aim.pinching.index);
        assert!(!aim.pinching.middle);
        assert_eq!(aim.pinch[0], 0.5);
        assert!(aim.dominant);
        assert!(!aim.menu);
    }
}
