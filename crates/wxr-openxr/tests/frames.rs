#![cfg(all(not(target_family = "wasm"), not(target_vendor = "apple")))]
//! The begin/views/end lifecycle, against the runtime the machine has.
//!
//! These are integration tests rather than arithmetic: an empty view before the first acquire, a second
//! `views` replacing the first, and `end` closing a frame exactly once are all properties of the backend's
//! interaction with OpenXR. They skip when there is no runtime to answer, as `runtime.rs` does.

mod common;

use common::connect;
use wxr::{Session as _, SpaceKind};

#[test]
fn a_runtime_was_actually_provided() {
    if std::env::var_os("WXR_OPENXR_REQUIRED").is_none() {
        eprintln!("WXR_OPENXR_REQUIRED is not set; the connection check is skipped");
        return;
    }
    let (_turn, _backend, session) = common::required();
    assert_eq!(session.state(), wxr::State::Ready);
}

#[test]
fn an_ended_session_begins_with_exit_not_another_acquire() {
    let Some((_turn, _, mut session)) = connect() else {
        eprintln!("no OpenXR runtime on this machine; nothing to connect to");
        return;
    };
    // xrRequestExitSession is only valid on a running session: get READY and begin one first, or the
    // runtime correctly answers ERROR_SESSION_NOT_RUNNING instead of the state this test is about.
    for _ in 0..120 {
        while session.poll().is_some() {}
        if session.openxr_state() == openxr::SessionState::READY {
            break;
        }
    }
    let mut frame = wxr::Frame::default();
    session
        .begin(std::time::Duration::ZERO, &mut frame)
        .expect("begin the session before asking it to exit");
    session.request_exit().expect("asking the runtime to exit");
    for _ in 0..120 {
        while session.poll().is_some() {}
        if session.state() == wxr::State::Ended {
            break;
        }
        // The service needs a turn of its own to post EXITING; polling without yielding only spins.
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    assert_eq!(session.state(), wxr::State::Ended);

    session
        .begin(std::time::Duration::ZERO, &mut frame)
        .expect("an ended session says Exit rather than failing to wait");
    assert_eq!(frame.state, wxr::FrameState::Exit);
    assert!(session.image(0).is_none());
}

#[test]
fn ending_a_wait_frame_does_not_submit_it_twice() {
    let Some((_turn, _, mut session)) = connect() else {
        eprintln!("no OpenXR runtime on this machine; nothing to connect to");
        return;
    };
    let mut frame = wxr::Frame::default();
    session
        .begin(std::time::Duration::ZERO, &mut frame)
        .expect("an unpolled session answers Wait");
    assert!(!frame.is_render());
    session
        .end(&mut frame)
        .expect("the wait frame was already closed by begin");
    session
        .end(&mut frame)
        .expect("ending it again submits nothing and is not an error");
}

#[test]
fn views_before_the_first_frame_have_no_image() {
    let Some((_turn, _, mut session)) = connect() else {
        eprintln!("no OpenXR runtime on this machine; nothing to connect to");
        return;
    };
    let space = session.space(SpaceKind::Local).expect("a local space");
    let mut frame = wxr::Frame::default();
    session
        .views(space, &mut frame)
        .expect("views before the first frame are an empty answer, not an error");

    assert!(frame.views().is_empty(), "an unacquired frame has views");
    assert_eq!(frame.viewer, wxr::Pose::IDENTITY);
    assert!(
        session.image(0).is_none(),
        "the first swapchain image was handed out before it was acquired"
    );
}

#[test]
fn views_replace_instead_of_accumulate_and_end_is_idempotent() {
    let Some((_turn, _, mut session)) = connect() else {
        eprintln!("no OpenXR runtime on this machine; nothing to connect to");
        return;
    };
    let space = session.space(SpaceKind::Local).expect("a local space");
    let mut frame = wxr::Frame::default();

    for _ in 0..120 {
        while session.poll().is_some() {}
        session
            .begin(std::time::Duration::ZERO, &mut frame)
            .expect("a frame of a begun session");
        if !frame.is_render() {
            continue;
        }
        session.views(space, &mut frame).expect("the first views");
        assert_eq!(frame.views().len(), 2, "a stereo session has two views");
        session
            .views(space, &mut frame)
            .expect("the views asked again");
        assert_eq!(
            frame.views().len(),
            2,
            "asking twice accumulated views instead of replacing them"
        );
        session.end(&mut frame).expect("the frame handed back");
        session
            .end(&mut frame)
            .expect("ending an already closed frame is a no-op, not a second submit");
        session
            .views(space, &mut frame)
            .expect("views after close are empty, not a released image");
        assert!(frame.views().is_empty());
        return;
    }
    panic!("the runtime gave no frame to draw in 120 turns");
}

#[test]
fn a_frame_without_views_does_not_reuse_the_previous_answer() {
    let Some((_turn, _, mut session)) = connect() else {
        eprintln!("no OpenXR runtime on this machine; nothing to connect to");
        return;
    };
    let space = session.space(SpaceKind::Local).expect("a local space");
    let mut frame = wxr::Frame::default();

    for _ in 0..120 {
        while session.poll().is_some() {}
        session
            .begin(std::time::Duration::ZERO, &mut frame)
            .expect("the first frame");
        if !frame.is_render() {
            continue;
        }
        session.views(space, &mut frame).expect("the first views");
        session
            .end(&mut frame)
            .expect("the first frame handed back");

        while session.poll().is_some() {}
        session
            .begin(std::time::Duration::ZERO, &mut frame)
            .expect("the next frame");
        if !frame.is_render() {
            continue;
        }
        assert!(
            frame.views().is_empty(),
            "a new frame inherited the last frame's views"
        );
        session
            .end(&mut frame)
            .expect("a frame with no views submits no stale projection layer");
        return;
    }
    panic!("the runtime gave no frame to draw in 120 turns");
}
