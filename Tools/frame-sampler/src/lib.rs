use wasm_bindgen::prelude::*;
use wxr_webxr::{FrameSampler, sys::*};

#[wasm_bindgen]
pub fn check(
    frame: &XrFrame,
    space: &XrReferenceSpace,
    layer: &XrWebGlLayer,
) -> Result<(), JsValue> {
    let mut sampler = FrameSampler::default();
    sampler.sample(frame, space, layer)?;
    assert_eq!(sampler.head.unwrap().position.y, 1.6);
    let [left, right] = sampler.views[..] else {
        panic!("expected stereo")
    };
    assert!(left.pose.position.x < right.pose.position.x);
    assert_eq!(right.viewport, [200, 0, 200, 200]);
    assert_eq!(left.projection[8], -right.projection[8]);
    assert_ne!(left.projection[8], 0.0);
    let source = sampler.inputs[0];
    assert!(source.tracked && source.buttons.select);
    assert_eq!(source.axes.trigger, 0.75);
    assert_eq!(source.axes.thumbstick.y, 0.5);
    assert_ne!(source.grip, source.aim);
    assert!(
        sampler
            .pulse(source.id, 1.5, std::time::Duration::from_millis(20))
            .is_some()
    );
    assert_eq!(sampler.details(source.id).unwrap().squeeze, 0.25);
    let second = sampler.details(sampler.inputs[1].id).unwrap();
    assert!(!second.grip_valid && second.aim_valid);
    assert!(!sampler.inputs[1].buttons.select);
    assert!(sampler.source(source.id).is_some());

    sampler.sample(frame, space, layer)?;
    assert_eq!(sampler.inputs[1].id, source.id);
    sampler.sample(frame, space, layer)?;
    assert!(sampler.head.is_none() && sampler.views.is_empty() && sampler.inputs.is_empty());
    assert!(sampler.source(source.id).is_none());

    assert!(sampler.sample(frame, space, layer).is_err());
    assert!(sampler.views.is_empty() && sampler.head.is_none());
    Ok(())
}
