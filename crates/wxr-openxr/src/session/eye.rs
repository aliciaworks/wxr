//! Each eye's own gaze, which is `XR_FB_eye_tracking_social`.
//!
//! `XR_EXT_eye_gaze_interaction` beside this is one combined ray: where the wearer is looking, as an
//! [`wxr::InputSource`] with [`wxr::TargetRayMode::Gaze`]. That is the shape WebXR has, and the shape a
//! pointer wants. It is not the shape an avatar, or a renderer that weights the two eyes separately, wants -
//! which is where this extension begins: `xrGetEyeGazesFB` answers with a pose, a confidence and a validity
//! per eye, and the two can differ.
//!
//! **The vocabulary is this backend's.** WebXR has one gaze ray and no per-eye pose; visionOS exposes no
//! gaze at all - ARKit has a device-fit status and nothing about where the eyes look - so a core type would
//! be one two of the three backends could never fill. [`EyeGaze`] and [`OpenXrSession::eye_gazes`] are
//! therefore inherent names here, beside [`wxr::Session::inputs`] rather than inside it.
//!
//! **A tracker is a session object, made once.** `xrCreateEyeTrackerFB` is called when the session is made
//! and `xrDestroyEyeTrackerFB` when it goes, and every frame asks the one tracker for both eyes. A runtime
//! that lists the extension but whose system says `supportsEyeTracking` is false - or that refuses the
//! tracker - is a session without per-eye gaze, and the method answers [`wxr::Error::Unsupported`].
//!
//! **Untracked is a value, not an error.** A runtime can have the extension and no permission for the
//! wearer's eyes, or can lose one eye for a frame; `xrGetEyeGazesFB` then says `isValid` false for that eye
//! and the call succeeds. [`EyeGaze::pose`] is `None` there, which is the honest answer - a pose the runtime
//! did not measure is not a place the app should draw. The call itself failing is the extension or the
//! session being wrong, and that is an error.
//!
//! **The pose is read in a space the caller names, at the frame's own time.** It goes through `baseSpace` the
//! way a hand's does, and the time is the frame's predicted display time - so it is meaningful after
//! [`wxr::Session::begin`] and not before. There is no separate convention to learn: the core's [`wxr::Pose`]
//! is the same transform a hand's aim is, and the eye that made it is [`wxr::Eye`].
//!
//! **Why not a `Session` method.** A per-eye pose is a fact only OpenXR's extension reports, and the core's
//! job is the intersection. Adding it to the trait would leave WebXR and visionOS answering `None` to a
//! question their APIs cannot ask, which is the shape the backend-only capabilities beside this one already
//! take.

use super::*;

/// One eye's gaze for the frame in progress.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EyeGaze {
    /// Which eye this is: [`wxr::Eye::Left`] or [`wxr::Eye::Right`].
    pub eye: wxr::Eye,
    /// Where the eye looks in the space the caller named, or `None` when the runtime did not track it.
    pub pose: Option<wxr::Pose>,
    /// How confident the runtime is, from 0 to 1.
    pub confidence: f32,
}

/// The runtime's eye tracker, and the table of calls that reads it.
///
/// The handle is the runtime's own and is destroyed once, in `Drop`; the table is the instance's, copied
/// here because the tracker outlives no borrow of it and `xrDestroyEyeTrackerFB` takes no instance.
pub(super) struct Tracker {
    tracker: openxr_sys::EyeTrackerFB,
    table: xr::raw::EyeTrackingSocialFB,
}

impl Tracker {
    /// Make the tracker, or say why the runtime would not.
    ///
    /// The caller has already asked the system whether it supports eye tracking; this is the object that
    /// turns that answer into a call. A runtime that lists the extension and refuses the tracker is a
    /// session without per-eye gaze, which is the same answer as a system with no eyes and not an error to
    /// stop a session over.
    pub(super) fn new(
        instance: &xr::Instance,
        session: &xr::Session<xr::Vulkan>,
    ) -> Result<Self, Error> {
        let table = *instance
            .exts()
            .fb_eye_tracking_social
            .as_ref()
            .ok_or_else(|| Error::Unsupported("per-eye gaze".into()))?;
        let info = openxr_sys::EyeTrackerCreateInfoFB {
            ty: openxr_sys::EyeTrackerCreateInfoFB::TYPE,
            next: std::ptr::null(),
        };
        let mut tracker = openxr_sys::EyeTrackerFB::default();
        // SAFETY: the session is live for this borrow, the info is a fully built input structure whose
        // header names its type, and the table was loaded for this instance.
        let result = unsafe { (table.create_eye_tracker)(session.as_raw(), &info, &mut tracker) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(Error::runtime("create the eye tracker", result));
        }
        Ok(Self { tracker, table })
    }

    /// Both eyes for the frame at `time`, in `base`.
    ///
    /// The result is always two entries - the left eye, then the right - and an eye the runtime did not
    /// track carries no pose rather than a stale one. The call succeeds for a session without permission;
    /// `isValid` is how the runtime says so.
    pub(super) fn gazes(
        &self,
        base: &xr::Space,
        time: xr::Time,
    ) -> Result<[EyeGaze; 2], wxr::Error> {
        let info = openxr_sys::EyeGazesInfoFB {
            ty: openxr_sys::EyeGazesInfoFB::TYPE,
            next: std::ptr::null(),
            base_space: base.as_raw(),
            time,
        };
        let mut gazes = openxr_sys::EyeGazesFB::out(std::ptr::null_mut());
        // SAFETY: the tracker is live for this borrow, the info is a fully built input structure, and the
        // out-parameter is the structure the call fills. The runtime reads `base_space` and `time` and
        // writes `gaze` and `time`.
        let result = unsafe { (self.table.get_eye_gazes)(self.tracker, &info, gazes.as_mut_ptr()) };
        if result != openxr_sys::Result::SUCCESS {
            return Err(wxr::Error::Rejected(
                format!("reading the eyes: {result:?}").into(),
            ));
        }
        // SAFETY: success is the runtime's promise that it filled the structure it was given.
        Ok(pair(&unsafe { gazes.assume_init() }))
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        // SAFETY: the tracker came from this instance's table and is destroyed once; the call takes no
        // instance and no session, so nothing else has to be alive for it.
        unsafe { (self.table.destroy_eye_tracker)(self.tracker) };
    }
}

/// The runtime's two eyes in the order the core names them, which is not the order this array is in.
///
/// `XrEyeGazesFB::gaze` is indexed by `XrEyePositionFB`, so the left eye is slot `LEFT` and the right is
/// slot `RIGHT` - two constants whose values the specification sets and which the array's length is keyed
/// to. Reading through them rather than writing `0` and `1` keeps the pair right if the enumeration ever
/// grows, and it is the one thing about the call a test can check without a runtime.
fn pair(gazes: &openxr_sys::EyeGazesFB) -> [EyeGaze; 2] {
    [
        eye_gaze(
            wxr::Eye::Left,
            &gazes.gaze[openxr_sys::EyePositionFB::LEFT.into_raw() as usize],
        ),
        eye_gaze(
            wxr::Eye::Right,
            &gazes.gaze[openxr_sys::EyePositionFB::RIGHT.into_raw() as usize],
        ),
    ]
}

/// One runtime eye, as the core's word for it and the two values beside the pose.
fn eye_gaze(eye: wxr::Eye, gaze: &openxr_sys::EyeGazeFB) -> EyeGaze {
    EyeGaze {
        eye,
        pose: bool::from(gaze.is_valid).then(|| crate::pose(gaze.gaze_pose)),
        confidence: gaze.gaze_confidence,
    }
}

impl OpenXrSession {
    /// Each eye's own gaze this frame, which is `xrGetEyeGazesFB`.
    ///
    /// The pair is left then right, and each carries [`wxr::Eye`] so a caller that maps over the array keeps
    /// the two apart. An eye the runtime did not track has no pose: `XR_FB_eye_tracking_social` reports
    /// `isValid` per eye, and a pose that was not measured is not one to draw with.
    ///
    /// `space` is a handle this session handed out, and the pose is read in it at the frame's predicted
    /// display time - so call this after [`wxr::Session::begin`]. A handle this session did not make is
    /// [`wxr::Error::NoSpace`], and a runtime without the extension, or without a system that tracks eyes,
    /// is [`wxr::Error::Unsupported`]. Neither is a frame to fail over: a renderer draws the head, and the
    /// eyes are an extra.
    pub fn eye_gazes(&self, space: wxr::ReferenceSpace) -> Result<[EyeGaze; 2], wxr::Error> {
        let Some(tracker) = self.eye_tracking.as_ref() else {
            return Err(wxr::Error::Unsupported("per-eye gaze".into()));
        };
        let Some(base) = self.reference(space) else {
            return Err(wxr::Error::NoSpace(space.kind));
        };
        tracker.gazes(base, self.predicted)
    }
}

/// Whether the runtime's system has eyes to track, from `XrSystemEyeTrackingPropertiesFB`.
///
/// The extension is an instance fact and the eyes are the system's, so both have to be asked: a runtime
/// built for headsets with eye tracking can be running one without. `false` when the extension was not
/// enabled, the system would not answer, or answered no - the three cases where there is nothing to read.
pub(crate) fn supported(instance: &xr::Instance, system: xr::SystemId) -> bool {
    if instance.exts().fb_eye_tracking_social.is_none() {
        return false;
    }
    let mut properties = openxr_sys::SystemEyeTrackingPropertiesFB::out(std::ptr::null_mut());
    let mut system_properties = openxr_sys::SystemProperties::out(properties.as_mut_ptr().cast());
    // SAFETY: both structures are live out-parameters with their headers filled in, and the instance and
    // system are the runtime's own and outlive the call.
    let result = unsafe {
        (instance.fp().get_system_properties)(
            instance.as_raw(),
            system,
            system_properties.as_mut_ptr(),
        )
    };
    if result != openxr_sys::Result::SUCCESS {
        log::debug!("wxr-openxr: no eye tracking support: {result:?}");
        return false;
    }
    // SAFETY: success is the runtime's promise that it filled in every structure in the chain.
    let properties = unsafe { properties.assume_init() };
    properties.supports_eye_tracking.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slot the specification puts each eye in, which is the one this reads it from.
    ///
    /// `XrEyePositionFB` is an enumeration of two and `LEFT` is the first value, so a pair read through
    /// the constants is only right while that holds. No runtime on this machine can say whether it does,
    /// so the assumption is written down and checked here rather than left to a headset.
    #[test]
    fn the_left_eye_is_the_first_slot() {
        assert_eq!(openxr_sys::EyePositionFB::LEFT.into_raw(), 0);
        assert_eq!(openxr_sys::EyePositionFB::RIGHT.into_raw(), 1);
    }

    /// A valid eye keeps its pose and its confidence; an invalid one has no pose to draw with.
    ///
    /// Validity is per eye, so one eye can be tracked while the other is not - the case a single combined
    /// gaze ray cannot express, and the reason this extension is here beside it.
    #[test]
    fn the_pair_reads_each_eyes_validity_separately() {
        let mut left_pose = openxr_sys::Posef::IDENTITY;
        left_pose.position.x = 0.031;
        let gazes = openxr_sys::EyeGazesFB {
            ty: openxr_sys::EyeGazesFB::TYPE,
            next: std::ptr::null_mut(),
            gaze: [
                openxr_sys::EyeGazeFB {
                    is_valid: true.into(),
                    gaze_pose: left_pose,
                    gaze_confidence: 0.75,
                },
                openxr_sys::EyeGazeFB {
                    is_valid: false.into(),
                    gaze_pose: openxr_sys::Posef::IDENTITY,
                    gaze_confidence: 0.0,
                },
            ],
            time: openxr_sys::Time::from_nanos(0),
        };

        let [left, right] = pair(&gazes);

        assert_eq!(left.eye, wxr::Eye::Left);
        assert_eq!(right.eye, wxr::Eye::Right);
        assert_eq!(
            left.pose.expect("the left eye was tracked").position.x,
            0.031
        );
        assert_eq!(left.confidence, 0.75);
        assert!(right.pose.is_none());
    }
}
