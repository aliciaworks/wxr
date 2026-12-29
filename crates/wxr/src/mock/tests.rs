//! What a session is, exercised on the mock one - which is the point of having it.

use super::*;
use crate::{Downcast, should_render};

mod anchors;
mod display;
mod frames;
mod haptics;
mod inputs;
mod layers;
mod probe;
mod spaces;

/// Drive the mock the way an app would: poll to `Visible`, then run frames.
fn running() -> MockSession {
    let mut session = MockBackend::default()
        .connect((), SessionMode::ImmersiveVr)
        .expect("the mock connects");
    while let Some(event) = session.poll() {
        if let Event::VisibilityChanged(Visibility::Visible) = event {
            break;
        }
    }
    session
}

#[test]
fn the_lifecycle_and_the_visibility_are_two_ladders() {
    let mut session = MockBackend::default()
        .connect((), SessionMode::ImmersiveVr)
        .unwrap();
    assert_eq!(session.state(), State::Connecting);
    assert_eq!(session.visibility(), Visibility::Hidden);

    // The session arrives, which is the whole of the lifecycle ladder in WebXR's terms...
    session.poll();
    assert_eq!(session.state(), State::Ready);
    assert!(!session.state().is_connecting());
    assert!(session.state().is_alive());

    // ...and then it is shown, in rungs of its own.
    session.poll();
    assert_eq!(session.visibility(), Visibility::Hidden);
    session.poll();
    assert_eq!(session.visibility(), Visibility::Visible);
    assert!(session.visibility().can_render());
    session.poll();
    assert_eq!(session.visibility(), Visibility::VisibleBlurred);
    assert!(
        session.visibility().can_render(),
        "blurred is still on a display, and a frame not drawn is a hole in it"
    );
    assert!(session.poll().is_none());
}

#[test]
fn an_ended_session_is_not_one_to_draw_into() {
    let mut session = MockBackend {
        states: vec![State::Ready, State::Ended],
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .unwrap();
    while session.poll().is_some() {}
    assert_eq!(session.state(), State::Ended);
    assert!(
        session.visibility().can_render(),
        "the last visibility rung is still one a display shows"
    );
    assert!(
        !crate::should_render(&session),
        "but the session it belonged to is over"
    );
}

#[test]
fn the_escape_hatch_hands_back_the_backends_own_type() {
    let mut session = MockBackend::default()
        .connect((), SessionMode::ImmersiveVr)
        .unwrap();

    // The core's type says one thing...
    assert_eq!(session.state(), State::Connecting);
    // ...and the backend's own type is reachable through the seam, for what the core did not say.
    let same: &MockSession = session
        .as_backend::<MockSession>()
        .expect("the mock is this backend");
    assert_eq!(same.state(), State::Connecting);

    // A different backend's type is `None` - not a panic, and not a lie.
    assert!(session.as_backend::<MockBackend>().is_none());

    // And the mutable half, which is how an app sets the platform's own knobs.
    let mutable: &mut MockSession = session
        .as_backend_mut::<MockSession>()
        .expect("the mock is this backend");
    mutable.poll();
    assert_eq!(session.state(), State::Ready);
}

#[test]
fn the_core_can_be_erased_and_the_hatch_is_what_cannot() {
    // `Session` is object-safe, which lets `should_render` take one unsized. `as_backend` is not, and a program
    // holding an erased session has not lost the hatch - it knows its platform from the associated types.
    let session = running();
    let erased: &dyn Session<Image = u32, EnvironmentDepth = ()> = &session;
    assert!(should_render(erased));
    assert_eq!(erased.state(), State::Ready);
    // And the concrete type still reaches the platform, because it is the same session.
    assert!(session.as_backend::<MockSession>().is_some());
}

#[test]
fn inputs_replace_the_last_frame_rather_than_pile_up() {
    // The vector is the caller's, kept across frames: what `inputs` leaves in it is this frame's sources only.
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut sources = Vec::new();
    session.inputs(space, &mut sources).unwrap();
    let first = sources.clone();
    session.inputs(space, &mut sources).unwrap();
    assert_eq!(sources, first, "the second frame's two, not four");
}

#[test]
fn a_press_is_a_start_an_end_and_a_selection() {
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut sources = Vec::new();
    session.inputs(space, &mut sources).unwrap();
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].id, InputId::new(0));
    assert_eq!(sources[0].handedness, Handedness::Left);
    assert_eq!(sources[1].id, InputId::new(1));
    assert_eq!(sources[0].target_ray_mode, TargetRayMode::TrackedPointer);

    let id = sources[1].id;
    // Nothing else is news, so the three below are the press and only the press.
    while session.poll().is_some() {}
    session.press(id);
    assert_eq!(session.poll(), Some(Event::SelectStart(id)));
    assert_eq!(session.poll(), Some(Event::SelectEnd(id)));
    assert_eq!(session.poll(), Some(Event::Select(id)));
    assert_eq!(session.poll(), None);
}

#[test]
fn the_mock_room_has_triangles_in_it() {
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut meshes = Vec::new();
    session.meshes(space, &mut meshes).unwrap();
    assert!(session.features().contains(crate::Features::MESH));
    assert_eq!(meshes.len(), 1);
    let mesh = &meshes[0];
    assert_eq!(mesh.kind, crate::SurfaceKind::Table);
    // Three at a time, and every one names a corner: the shape a mesh has to have to be worth anything.
    assert_eq!(mesh.indices.len() % 3, 0);
    assert!(
        mesh.indices
            .iter()
            .all(|i| (*i as usize) < mesh.vertices.len())
    );
}

#[test]
fn a_backend_without_depth_sensing_answers_none() {
    let mut session = running();
    assert!(session.environment_depth(0).is_none());
    // Not `Features::NONE`: the mock's controllers have actuators now. This test is about the bit it lacks.
    assert!(!session.features().contains(crate::Features::DEPTH));
}

#[test]
fn a_backend_without_light_estimation_says_so() {
    let mut session = running();
    assert!(matches!(session.light_probe(), Err(Error::Unsupported(_))));
    // And a light nobody estimated is no light, not the last frame's.
    let mut light = crate::LightEstimate {
        primary_intensity: Vec3::X,
        ..Default::default()
    };
    session
        .light(crate::LightProbe::new(0), &mut light)
        .expect("no estimate is not an error");
    assert_eq!(light.primary_intensity, Vec3::ZERO);
}

#[test]
fn a_backend_without_hit_testing_says_so() {
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    assert!(matches!(
        session.hit_test_source(space, crate::HitTestKinds::ALL, None),
        Err(Error::Unsupported(_))
    ));
    // And the kind aimed by each input source's own ray is the same absence, not a second feature.
    assert!(matches!(
        session.hit_test_source_for_profile(crate::HitTestKinds::ALL, "generic-touchscreen"),
        Err(Error::Unsupported(_))
    ));
    // And a hit test that never happened is no hits, not a failure.
    let mut hits = Vec::new();
    session
        .hits(crate::HitTestSource::new(0), space, &mut hits)
        .expect("an empty hit test is not an error");
    assert!(hits.is_empty());
}

#[test]
fn a_session_with_no_permission_model_grants_everything() {
    // What an app reads on a backend with no permission of its own: `Granted`, for one capability or several.
    let mut session = running();
    let granted = crate::Authorization::Granted;
    let set = crate::Features::PLANES.union(crate::Features::HAND_TRACKING);
    assert_eq!(session.authorization(crate::Features::PLANES), granted);
    assert_eq!(session.authorization(set), granted);
}

#[test]
fn a_session_is_asked_for_in_a_mode_and_the_mock_remembers_it() {
    let session = MockBackend::default()
        .connect((), SessionMode::ImmersiveAr)
        .expect("the mock connects");
    assert_eq!(session.mode(), SessionMode::ImmersiveAr);
}

#[test]
fn a_controller_has_no_skeleton() {
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut sources = Vec::new();
    session.inputs(space, &mut sources).unwrap();
    assert!(!sources[0].hand, "a controller is not a hand");

    let mut hand = crate::Hand::default();
    session.hand(sources[0].id, space, &mut hand).unwrap();
    assert!(!hand.is_tracked());
    assert_eq!(hand.joint(crate::HandJoint::Wrist), None);
    // Asked, and answered with nothing: a hand out of view, as opposed to a session with its hands off.
    assert_eq!(session.hand_asks(), &[sources[0].id]);
}

#[test]
fn the_set_of_inputs_changing_is_an_event_of_its_own() {
    let mut session = running();
    while session.poll().is_some() {}
    session.inputs_changed();
    assert_eq!(session.poll(), Some(Event::InputsChanged));
    assert_eq!(session.poll(), None);
}

/// The mock with the one capability it can have, polled to `Visible` like a real session.
fn with_layers() -> MockSession {
    let mut session = MockBackend {
        quad_layers: true,
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .unwrap();
    while let Some(event) = session.poll() {
        if let Event::VisibilityChanged(Visibility::Visible) = event {
            break;
        }
    }
    session
}

#[test]
fn a_mock_says_nothing_about_the_display_and_that_is_opaque() {
    // The trait's default, and the right assumption: a session that does not say fills the display.
    let session = running();
    assert_eq!(session.blend(), crate::Blend::Opaque);
}

/// The mock with hands instead of controllers, polled to `Visible` like a real session.
fn with_hands() -> MockSession {
    let mut session = MockBackend {
        hands: true,
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .unwrap();
    while let Some(event) = session.poll() {
        if let Event::VisibilityChanged(Visibility::Visible) = event {
            break;
        }
    }
    session
}

#[test]
fn a_hand_is_a_skeleton_and_a_controller_is_not() {
    let mut session = with_hands();
    let space = session.space(SpaceKind::LocalFloor).unwrap();

    // A session with hands says it has them, which is the question a caller asks before it asks for one.
    assert!(session.features().contains(Features::HAND_TRACKING));
    let mut sources = Vec::new();
    session.inputs(space, &mut sources).unwrap();
    assert_eq!(sources.len(), 2);
    assert!(sources.iter().all(|source| source.hand));

    let mut left = Hand::default();
    session.hand(sources[0].id, space, &mut left).unwrap();
    let mut right = Hand::default();
    session.hand(sources[1].id, space, &mut right).unwrap();
    assert!(left.is_tracked() && right.is_tracked());

    // Two sources, two places: a left wrist at the right wrist is one answer handed out twice.
    let left_wrist = left.joint(HandJoint::Wrist).unwrap();
    let right_wrist = right.joint(HandJoint::Wrist).unwrap();
    assert_ne!(left_wrist.pose.position, right_wrist.pose.position);

    // A skeleton has a direction: a fingertip a little way along the hand from the wrist, not a dot.
    let tip = left.joint(HandJoint::IndexFingerTip).unwrap();
    assert!(tip.pose.position.z < left_wrist.pose.position.z);
    assert!(tip.radius < left_wrist.radius, "a fingertip is thinner");

    // Both were asked for, by id, and nothing else was.
    assert_eq!(session.hand_asks(), &[sources[0].id, sources[1].id]);
}

#[test]
fn a_session_without_hands_is_asked_nothing_about_them() {
    // The default, and the floor: `inputs` says controllers, so the round trip never happens - which is what
    // `hand_asks` shows, since an empty skeleton for a controller looks like one for a hand out of view.
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).unwrap();
    let mut sources = Vec::new();
    session.inputs(space, &mut sources).unwrap();
    assert!(sources.iter().all(|source| !source.hand));
    assert!(!session.features().contains(Features::HAND_TRACKING));
    assert!(session.hand_asks().is_empty());
}

#[test]
fn the_foveating_runtime_is_a_flag_and_the_floor_is_silence() {
    let session = running();
    assert!(
        session.foveated_rendering().is_err(),
        "a runtime that does not foveate on its own has nothing to answer"
    );

    let session = MockBackend {
        foveated_rendering: true,
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .expect("the mock connects");
    assert!(
        matches!(session.foveated_rendering(), Ok(true)),
        "the flag is the runtime that follows the eyes"
    );
    assert!(
        matches!(session.foveated_rendering_active(), Ok(true)),
        "a runtime that foveates on its own is following the eyes"
    );
    assert!(
        session.features().contains(Features::FOVEATED_RENDERING),
        "a session that answers `foveated_rendering` has the bit that says so"
    );
}

#[test]
fn the_quad_views_answer_in_the_runtime_order_and_only_when_asked_for() {
    let session = MockBackend::default()
        .connect((), SessionMode::ImmersiveVr)
        .expect("the mock connects");
    assert!(
        session.quad_views().is_err(),
        "the floor is two eyes and nothing else"
    );

    let mut session = MockBackend {
        quad_views: true,
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .expect("the mock connects");
    assert!(session.features().contains(Features::QUAD_VIEWS));
    let views = session
        .quad_views()
        .expect("the foveated pair was asked for");
    let eyes: Vec<Eye> = views.iter().map(|view| view.eye).collect();
    assert_eq!(
        eyes,
        vec![Eye::Left, Eye::Right, Eye::Left, Eye::Right],
        "the outer pair first, then the inner pair, in the runtime's fixed order"
    );
    let foveated: Vec<bool> = views.iter().map(|view| view.foveated).collect();
    assert_eq!(foveated, vec![false, false, true, true]);
    assert!(
        views[2].size.width < views[0].size.width,
        "the inner view is the smaller rectangle"
    );

    // The located half answers in the same order, and only for a space the session has.
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let located = session.quad_views_frame(space).expect("the located four");
    let eyes: Vec<Eye> = located.iter().map(|view| view.eye).collect();
    assert_eq!(
        eyes,
        vec![Eye::Left, Eye::Right, Eye::Left, Eye::Right],
        "the located half answers in the configuration's order"
    );
    assert_ne!(
        located[0].pose.position.x, located[1].pose.position.x,
        "the outer pair is placed at the two eyes"
    );
    assert_ne!(
        located[0].fov, located[2].fov,
        "the inner view opens narrower"
    );

    // The request is refused where the configuration is not, granted where it is, and undone by asking
    // again with false. The frames themselves do not change until the render half lands, so what the test
    // can check here is the request's own semantics.
    let mut plain = MockBackend::default()
        .connect((), SessionMode::ImmersiveVr)
        .expect("the mock connects");
    assert!(
        plain.set_quad_views(true).is_err(),
        "a session without the configuration cannot be asked to draw quad"
    );
    let plain_space = plain.space(SpaceKind::LocalFloor).expect("a floor");
    assert!(
        plain.quad_views_frame(plain_space).is_err(),
        "the floor locates nothing"
    );

    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    assert!(session.set_quad_views(true).is_ok());
    assert!(session.quad_views_frame(space).is_ok());
    assert!(session.set_quad_views(false).is_ok());
    assert!(
        session.quad_views_frame(space).is_ok(),
        "withdrawing the request leaves the configuration, not the session, in place"
    );
}
