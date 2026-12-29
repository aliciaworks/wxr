//! One minimal consumer: connect, run frames, read input, and leave.
//!
//! This is the shape an application is written against, and it needs no runtime: the mock answers every
//! call the core makes. It is deliberately not a test and not a renderer - it prints what the session says
//! and asserts the few facts a consumer would check, so that the core's vocabulary is exercised as a
//! program rather than as assertions about a fake.

use std::time::Duration;

use wxr::{
    Backend as _, Event, Features, Frame, Session as _, SessionMode, SpaceKind, State,
    should_render,
};

/// How many frames this consumer asks for.
const FRAMES: u32 = 3;

fn main() -> Result<(), wxr::Error> {
    let backend = wxr::mock::MockBackend::default();
    let offered = backend.probe();
    println!(
        "before a session: haptics {}, waveform {}, meshes {}",
        offered.contains(Features::HAPTICS),
        offered.contains(Features::HAPTIC_PCM),
        offered.contains(Features::MESH),
    );

    let mut session = backend.connect((), SessionMode::ImmersiveVr)?;
    while session.state().is_connecting() {
        match session.poll() {
            Some(Event::StateChanged(State::Ready)) => break,
            Some(event) => println!("event: {event:?}"),
            None => break,
        }
    }
    assert_eq!(session.state(), State::Ready);
    println!("session ready, visibility {:?}", session.visibility());

    let mut kinds = Vec::new();
    session.space_kinds(&mut kinds)?;
    println!("spaces: {kinds:?}");
    let space = session.space(
        kinds
            .first()
            .copied()
            .ok_or(wxr::Error::NoSpace(SpaceKind::Local))?,
    )?;
    let mut frame = Frame::default();
    let mut inputs = Vec::new();
    let mut rendered = 0;

    for _ in 0..FRAMES {
        while let Some(event) = session.poll() {
            println!("event: {event:?}");
        }
        session.begin(Duration::ZERO, &mut frame)?;
        if !frame.is_render() {
            // A session that is not being shown has a frame to wait for, not one to draw and present.
            continue;
        }
        session.views(space, &mut frame)?;
        assert!(should_render(&session));
        assert_eq!(frame.views().len(), 2, "a stereo mock has two eyes");

        // The renderer's half, in one line per eye: where the view is, and which part of which image it
        // draws into. A real consumer would build a projection from `fov` and draw into `image`.
        for view in frame.views() {
            println!(
                "  {:?} at {:?}, image {} layer {}, viewport {}x{}+{},{}",
                view.eye,
                view.pose.position,
                view.image,
                view.layer,
                view.viewport.width,
                view.viewport.height,
                view.viewport.x,
                view.viewport.y,
            );
        }

        session.inputs(space, &mut inputs)?;
        println!("inputs: {}", inputs.len());
        if let Some(source) = inputs.first().copied() {
            let features = session.features();
            if source.haptics && features.contains(Features::HAPTICS) {
                session.pulse(source.id, 0.5, Duration::from_millis(50))?;
                session.stop_pulse(source.id)?;
            }
            if features.contains(Features::HAPTIC_PCM) {
                session.play_pcm(source.id, &[0.0, 0.5, -0.5], 8000.0)?;
            }
        }

        session.end(&mut frame)?;
        rendered += 1;
    }

    assert_eq!(rendered, FRAMES);
    session.request_exit()?;
    while let Some(event) = session.poll() {
        match event {
            Event::StateChanged(State::Ended) => break,
            other => println!("event: {other:?}"),
        }
    }
    assert_eq!(session.state(), State::Ended);

    println!("ran {rendered} frames and ended");
    Ok(())
}
