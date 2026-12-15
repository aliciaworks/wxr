//! Reference spaces, offsets, recentering and the poses queries report in them.

use super::*;

#[test]
fn the_mock_names_the_spaces_it_hands_out() {
    let mut session = running();
    let mut kinds = Vec::new();
    session.space_kinds(&mut kinds).unwrap();
    assert_eq!(kinds, [SpaceKind::LocalFloor, SpaceKind::BoundedFloor]);
    // The list is not a second opinion: every space it names is one `space` gives.
    for kind in kinds {
        assert!(session.space(kind).is_ok());
    }
    // And the one it leaves out is refused, so a scene that picks from the list never meets a no.
    assert!(session.space(SpaceKind::Viewer).is_err());
}

#[test]
fn a_recentered_space_is_stale_and_says_so() {
    let mut session = running();
    let space = session.space(SpaceKind::LocalFloor).expect("a floor");
    while session.poll().is_some() {}
    session.reset(space, None);
    assert_eq!(
        session.poll(),
        Some(Event::Reset {
            space,
            transform: None
        })
    );
    // A runtime that knows how far the origin moved says so, and what it says is the new origin in the old
    // coordinates - not an identity standing in for "unknown", which a caller would apply as no movement.
    let moved = Pose {
        position: Vec3::new(1.0, 0.0, 0.0),
        orientation: Quat::IDENTITY,
    };
    session.reset(space, Some(moved));
    assert_eq!(
        session.poll(),
        Some(Event::Reset {
            space,
            transform: Some(moved)
        })
    );
}

#[test]
fn a_space_with_no_boundary_has_an_empty_one() {
    let mut session = running();
    let space = session
        .space(SpaceKind::BoundedFloor)
        .expect("a bounded floor");
    let mut bounds = Vec::new();
    session.bounds(space, &mut bounds).unwrap();
    assert!(bounds.is_empty());
}

#[test]
fn a_space_can_be_offset_from_another() {
    let mut session = running();
    let floor = session.space(SpaceKind::LocalFloor).expect("a floor");
    let table = session
        .offset_space(
            floor,
            Pose {
                position: Vec3::new(0.0, 0.75, 0.0),
                orientation: Quat::IDENTITY,
            },
        )
        .expect("an offset space");
    // Same kind, different handle: the offset is a new space that follows the one it was made from.
    assert_eq!(table.kind, floor.kind);
    assert_ne!(table.id(), floor.id());
}

#[test]
fn an_offset_space_is_a_place_and_offsets_compose() {
    let mut session = running();
    let floor = session.space(SpaceKind::LocalFloor).expect("a floor");
    let table = session
        .offset_space(
            floor,
            Pose {
                position: Vec3::new(0.0, 0.75, 0.0),
                orientation: Quat::IDENTITY,
            },
        )
        .expect("a table");
    let object = session
        .offset_space(
            table,
            Pose {
                position: Vec3::new(0.25, 0.0, 0.0),
                orientation: Quat::IDENTITY,
            },
        )
        .expect("an object on the table");

    let located = session.locate(object, floor).unwrap().unwrap().pose;
    assert_eq!(located.position, Vec3::new(0.25, 0.75, 0.0));
    let back = session.locate(floor, object).unwrap().unwrap().pose;
    assert_eq!(back.position, Vec3::new(-0.25, -0.75, 0.0));

    let mut frame = Frame::default();
    session.views(object, &mut frame).unwrap();
    assert_eq!(frame.viewer.position, Vec3::new(-0.25, -0.75, 0.0));
    let mut sources = Vec::new();
    session.inputs(object, &mut sources).unwrap();
    assert_eq!(sources[0].grip.position, Vec3::new(-0.45, 0.25, 0.0));
    let mut meshes = Vec::new();
    session.meshes(object, &mut meshes).unwrap();
    assert_eq!(meshes[0].pose.position, Vec3::new(-0.25, 0.25, 0.0));
}

#[test]
fn a_rotated_offset_carries_the_child_and_the_inverse_view() {
    let mut session = running();
    let floor = session.space(SpaceKind::LocalFloor).expect("a floor");
    let table = session
        .offset_space(
            floor,
            Pose {
                position: Vec3::new(0.0, 0.75, 0.0),
                orientation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            },
        )
        .expect("a quarter-turned table");
    let object = session
        .offset_space(
            table,
            Pose {
                position: Vec3::X,
                orientation: Quat::IDENTITY,
            },
        )
        .expect("an object one metre along the table's x axis");

    let located = session.locate(object, floor).unwrap().unwrap().pose;
    assert!((located.position - Vec3::new(0.0, 0.75, -1.0)).length() < 1e-5);
    let back = session.locate(floor, object).unwrap().unwrap().pose;
    assert!((back.position - Vec3::new(-1.0, -0.75, 0.0)).length() < 1e-5);
}

#[test]
fn a_mock_space_seen_from_another_is_the_identity() {
    let mut session = running();
    let floor = session.space(SpaceKind::LocalFloor).expect("a floor");
    let bounds = session.space(SpaceKind::BoundedFloor).expect("bounds");
    // Every mock space is the same place, so the answer is the identity - but both handles are checked.
    assert_eq!(
        session.locate(bounds, floor).unwrap(),
        Some(TrackedPose::default())
    );
    let forged = ReferenceSpace::new(floor.kind, floor.id() + 2);
    for (a, b) in [(forged, floor), (floor, forged)] {
        assert!(matches!(
            session.locate(a, b),
            Err(Error::NoSpace(SpaceKind::LocalFloor))
        ));
    }
}

#[test]
fn a_space_this_session_never_made_is_refused() {
    // A handle is an id and a public kind, so a caller can hold one that no session made. Every real backend
    // answers `NoSpace` rather than inventing a place, and a mock that did otherwise would let code ship that
    // works only against a session with no runtime behind it.
    let mut session = running();
    let floor = session.space(SpaceKind::LocalFloor).expect("a floor");
    let past_the_end = ReferenceSpace::new(floor.kind, floor.id() + 1);
    assert!(matches!(
        session.offset_space(past_the_end, Pose::IDENTITY),
        Err(Error::NoSpace(SpaceKind::LocalFloor))
    ));
    let changed_kind = ReferenceSpace::new(SpaceKind::BoundedFloor, floor.id());
    assert!(matches!(
        session.offset_space(changed_kind, Pose::IDENTITY),
        Err(Error::NoSpace(SpaceKind::BoundedFloor))
    ));
    // And a frame does not get eyes from one, because a view has no space behind it to be measured in.
    let mut frame = Frame::default();
    session.begin(Duration::ZERO, &mut frame).unwrap();
    assert!(matches!(
        session.views(past_the_end, &mut frame),
        Err(Error::NoSpace(SpaceKind::LocalFloor))
    ));
    assert!(frame.views().is_empty(), "a refused space places nothing");
}

#[test]
fn a_space_without_a_floor_is_refused_rather_than_downgraded() {
    let mut session = running();
    assert!(matches!(
        session.space(SpaceKind::Viewer),
        Err(Error::NoSpace(SpaceKind::Viewer))
    ));
}
