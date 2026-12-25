//! The frame loop, on the mock: eyes, prediction, and what a reused `Frame` forgets.

use super::*;

#[test]
fn a_frame_has_an_eye_a_side_an_interpupillary_distance_apart() {
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    session.views(space, &mut frame).unwrap();

    assert!(frame.is_render());
    // The head is where the eyes are centred, and the views are around it.
    assert_eq!(frame.viewer, Pose::IDENTITY);
    assert_eq!(frame.views().len(), 2);
    let (left, right) = (&frame.views()[0], &frame.views()[1]);
    assert_eq!(left.eye, Eye::Left);
    assert_eq!(right.eye, Eye::Right);
    let apart = (right.pose.position - left.pose.position).length();
    assert!((apart - IPD).abs() < 1e-6, "{apart}");
    // The eyes are layers of one image, not two images.
    assert_ne!(left.layer, right.layer);
}

#[test]
fn asking_to_exit_ends_the_session_with_an_event() {
    let mut session = running();
    // Everything the mock had to say on its own is read first, so what the next poll reports is this request
    // and nothing else.
    while session.poll().is_some() {}
    session.request_exit().expect("a mock can be asked to end");
    // The state does not move on the spot: a lifecycle change is reported, not assigned, and the caller reads
    // it from the poll that follows - the same shape a runtime that ends the session itself has.
    assert_eq!(session.state(), State::Ready);
    assert_eq!(session.poll(), Some(Event::StateChanged(State::Ended)));
    assert_eq!(session.state(), State::Ended);
    assert!(!session.state().is_alive());
    assert_eq!(session.poll(), None, "and an ended mock says nothing more");
}

#[test]
fn asking_for_views_twice_replaces_the_eyes() {
    // A caller may ask for the same frame's views more than once - a retry, or a second space - and the
    // frame holds what the backend last said rather than every answer it has ever given. Four eyes are not
    // a stereo frame.
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    session.views(space, &mut frame).unwrap();
    session.views(space, &mut frame).unwrap();
    assert_eq!(frame.views().len(), 2);
    assert_eq!(frame.views()[0].eye, Eye::Left);
    assert_eq!(frame.views()[1].eye, Eye::Right);
}

#[test]
fn a_views_call_the_space_refused_drops_the_eyes() {
    // The mock is the backend a caller develops against, so a failed call has to leave the frame in the same
    // shape a real one does: no eyes, rather than the pair the last successful call put there. Otherwise a
    // caller that ignores the error presents a frame from a space it was just told about. The head goes with
    // them: eyes with no head and a head with no eyes are the same half-answer, and this one is no answer.
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    session.views(space, &mut frame).unwrap();
    assert_eq!(frame.views().len(), 2);
    frame.viewer = Pose {
        position: Vec3::Y,
        orientation: Quat::IDENTITY,
    };
    let head = ReferenceSpace::new(SpaceKind::Local, 0);
    assert!(matches!(
        session.views(head, &mut frame),
        Err(Error::NoSpace(SpaceKind::Local))
    ));
    assert!(frame.views().is_empty(), "the refused call's eyes are gone");
    assert_eq!(frame.viewer, Pose::IDENTITY, "and its head");
}

#[test]
fn a_new_frame_does_not_carry_the_last_one_head() {
    // A frame loop reuses one `Frame`, and `begin` is what makes it this frame's. A `Wait` or a `views`
    // that could not locate the eyes leaves nothing in it - not the head from the frame before.
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    session.views(space, &mut frame).unwrap();
    frame.viewer = Pose {
        position: Vec3::Y,
        orientation: Quat::IDENTITY,
    };
    session.begin(Duration::ZERO, &mut frame).unwrap();
    assert!(frame.views().is_empty(), "last frame's eyes are gone");
    assert_eq!(frame.viewer, Pose::IDENTITY, "and last frame's head");
}

#[test]
fn the_prediction_is_ahead_of_now_not_behind_it() {
    let mut session = running();
    let mut frame = Frame::default();
    let now = Duration::from_secs(3);
    session.begin(now, &mut frame).unwrap();
    assert!(frame.predicted_display_time > now);
}

#[test]
fn a_stopped_session_asks_to_exit() {
    let mut session = MockBackend {
        states: vec![State::Ready, State::Ended],
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .unwrap();
    session.poll();
    session.poll();
    assert_eq!(session.state(), State::Ended);
    assert!(!session.state().is_alive());
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    assert_eq!(frame.state, FrameState::Exit);
}

#[test]
fn a_picture_belongs_to_a_frame_that_is_open() {
    // The handle is the frame's: a compositor gives one for the frame and takes it back at the end. A mock
    // that answered outside that window would let a renderer keep a texture a real backend has withdrawn.
    let mut session = running();
    assert!(session.image(0).is_none(), "before any frame");
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    assert!(session.image(0).is_some(), "the frame is open");
    session.end(&mut frame).unwrap();
    assert!(session.image(0).is_none(), "and it is over");
}

#[test]
fn a_layer_picture_belongs_to_a_frame_that_is_open() {
    let mut session = with_layers();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    let layer = session
        .layer(
            space,
            LayerShape::Quad {
                width: 1.0,
                height: 1.0,
            },
            Extent2d::new(64, 64),
            LayerOptions::default(),
        )
        .expect("a quad layer");
    assert!(session.layer_image(layer).is_none(), "before any frame");
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    assert!(session.layer_image(layer).is_some(), "the frame is open");
    session.end(&mut frame).unwrap();
    assert!(session.layer_image(layer).is_none(), "and it is over");
}

#[test]
fn a_stereo_session_answers_one_meta_and_only_one() {
    // The default answers the frame's single meta for index zero and silence past it: a session whose
    // images share one shape has one meta, and an index it does not have is not one to invent.
    let session = running();
    let meta = session.images();
    assert_eq!(session.image_meta(0), Some(meta));
    assert!(session.image_meta(1).is_none(), "there is no second image");
}

#[test]
fn a_quad_frame_carries_four_views_and_four_images() {
    // A session behind the quad configuration, run until it is shown - the floor of `running`, with the
    // configuration present, because the request is only grantable where it is.
    let mut session = MockBackend {
        quad_views: true,
        ..Default::default()
    }
    .connect((), SessionMode::ImmersiveVr)
    .expect("the mock connects");
    while let Some(event) = session.poll() {
        if let Event::VisibilityChanged(Visibility::Visible) = event {
            break;
        }
    }
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    session
        .set_quad_views(true)
        .expect("the configuration is there to be asked for");

    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    session.views(space, &mut frame).unwrap();

    // The four, in the configuration's order: the outer pair, then the inner foveated pair.
    assert_eq!(frame.views().len(), 4);
    let eyes: Vec<Eye> = frame.views().iter().map(|view| view.eye).collect();
    assert_eq!(
        eyes,
        vec![Eye::Left, Eye::Right, Eye::Left, Eye::Right],
        "the configuration's fixed order"
    );
    // Each view names its own image at layer zero: the eyes are separated by images here, not by layers.
    for (index, view) in frame.views().iter().enumerate() {
        assert_eq!(view.image, index, "view {index} names its own image");
        assert_eq!(view.layer, 0);
    }
    // The inner pair draws at the smaller rectangles their density is for.
    let outer = frame.views()[0].viewport;
    let inner = frame.views()[2].viewport;
    assert!(
        inner.width < outer.width && inner.height < outer.height,
        "the inner view is the smaller rectangle"
    );
    // Each image answers its own meta: the outer pair at the session's extent, the inner pair at the half
    // they draw at - which is what lets a renderer make each texture at the size the image actually is.
    let outer = session.image_meta(0).expect("the outer image has a meta");
    assert_eq!(outer.extent, session_extent());
    assert_eq!(outer.layers, 1, "a quad view is the only view of its image");
    let inner = session.image_meta(2).expect("the inner image has a meta");
    assert!(
        inner.extent.width < outer.extent.width && inner.extent.height < outer.extent.height,
        "the inner meta is the smaller rectangle"
    );
    assert!(session.image_meta(4).is_none(), "a fifth meta is not there");

    // The session answers four images, distinct, and nothing once the frame is closed.
    assert_eq!(session.image_count(), 4);
    let mut handles: Vec<u32> = (0..4)
        .map(|index| *session.image(index).expect("a frame is open"))
        .collect();
    handles.sort_unstable();
    handles.dedup();
    assert_eq!(handles.len(), 4, "four views, four handles");
    assert!(
        session.image(4).is_none(),
        "a fifth image is not there to be asked for"
    );
    session.end(&mut frame).unwrap();
    assert!(
        session.image(0).is_none(),
        "a closed frame hands out nothing"
    );
}

/// The extent the default mock backend presents, which is what the outer quad views draw at.
fn session_extent() -> crate::Extent2d {
    MockBackend::default().extent
}

#[test]
fn the_injected_view_refusal_lands_on_its_frame_and_the_loop_recovers() {
    let backend = MockBackend {
        fail_views: Some(2),
        ..Default::default()
    };
    let mut session = backend
        .connect((), SessionMode::ImmersiveVr)
        .expect("the mock connects");
    while let Some(event) = session.poll() {
        if let Event::VisibilityChanged(Visibility::Visible) = event {
            break;
        }
    }
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");

    let mut frame = Frame::default();
    // The first frame draws.
    session.begin(Duration::ZERO, &mut frame).expect("a frame");
    session.views(space, &mut frame).expect("views");
    assert_eq!(frame.views().len(), 2);

    // The second frame's begin stands - it is the views that were asked to fail - and the locate refuses,
    // taking the frame's eyes with it the way a failed locate does.
    session.begin(Duration::ZERO, &mut frame).expect("a frame");
    let error = session
        .views(space, &mut frame)
        .expect_err("the injected refusal");
    assert!(matches!(error, Error::Present(_)), "{error:?}");
    assert!(frame.views().is_empty(), "the refused call's eyes are gone");

    // The third frame is the loop's next one, and the runtime is itself again: the refusal landed on
    // exactly one frame.
    session.begin(Duration::ZERO, &mut frame).expect("a frame");
    session.views(space, &mut frame).expect("views");
    assert_eq!(frame.views().len(), 2);
}

#[test]
fn an_injected_begin_refusal_leaves_the_loop_to_retry() {
    let backend = MockBackend {
        fail_begin: Some(1),
        ..Default::default()
    };
    let mut session = backend
        .connect((), SessionMode::ImmersiveVr)
        .expect("the mock connects");
    while let Some(event) = session.poll() {
        if let Event::VisibilityChanged(Visibility::Visible) = event {
            break;
        }
    }
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");

    // The first begin refuses, and the counter has already moved: a runtime that refused a frame did not
    // stop counting.
    let mut frame = Frame::default();
    let error = session
        .begin(Duration::ZERO, &mut frame)
        .expect_err("the injected refusal");
    assert!(matches!(error, Error::Present(_)), "{error:?}");

    // The retry is the counter's next number, and the loop runs: fail-and-recover is one test, not two
    // sessions.
    session
        .begin(Duration::ZERO, &mut frame)
        .expect("the retry draws");
    session.views(space, &mut frame).expect("views");
    assert_eq!(frame.views().len(), 2);
}
