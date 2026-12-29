//! What the backend can say before a session exists, which the mock's flags make exact.

use super::*;

#[test]
fn a_mock_probe_is_the_features_its_session_reports() {
    // The flag is the whole of a mock's runtime, so every combination has one answer both before and after
    // `connect` - and a probe that left one out would be an app branching on a capability it was never told
    // about.
    for (quad_layers, hands, quad_views, foveated_rendering) in [
        (false, false, false, false),
        (true, false, false, false),
        (false, true, false, false),
        (false, false, true, false),
        (false, false, false, true),
        (true, true, true, true),
    ] {
        let backend = MockBackend {
            quad_layers,
            hands,
            quad_views,
            foveated_rendering,
            ..Default::default()
        };
        let probed = backend.probe();
        let session = backend
            .connect((), SessionMode::ImmersiveVr)
            .expect("the mock connects");
        assert_eq!(
            probed,
            session.features(),
            "the probe and the session disagree for ({quad_layers}, {hands}, {quad_views}, \
             {foveated_rendering})"
        );
        assert_eq!(
            probed.contains(Features::FOVEATED_RENDERING),
            foveated_rendering
        );
        assert!(probed.contains(Features::HAPTIC_PCM));
    }
}
