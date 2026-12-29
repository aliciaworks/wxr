//! Tracking for renderers that own the XR animation callback and WebGL context.

use std::borrow::Cow;
use std::ops::RangeInclusive;

use crate::convert::motion;
use crate::input::{self, Sources};
use crate::sys::{
    GamepadHapticActuator, XrEye, XrFrame, XrHandedness, XrInputSource, XrReferenceSpace,
    XrSession, XrView, XrWebGlLayer,
};
use crate::transform;
use wasm_bindgen::prelude::*;

/// One view of the current WebXR frame, expressed in the chosen reference space.
#[derive(Clone, Copy, Debug)]
pub struct EyeView {
    /// Eye associated with this view, or Mono for a single view.
    pub eye: wxr::Eye,
    /// Eye position in metres and orientation relative to the reference space.
    pub pose: wxr::Pose,
    /// Column-major WebGL projection, with clip depth in -w..w.
    pub projection: [f32; 16],
    /// Lower-left x, y, width, height in framebuffer pixels.
    pub viewport: [i32; 4],
}

/// Extra WebXR measurements for the current sample. Inspect the validity flags
/// before using a grip or aim transform. Either one can be tracked independently.
#[derive(Clone, Copy, Debug)]
pub struct ControllerDetails {
    /// Whether the grip pose was available this frame.
    pub grip_valid: bool,
    /// Whether the target ray pose was available this frame.
    pub aim_valid: bool,
    /// Analogue grip on an xr-standard gamepad. Zero if unavailable.
    pub squeeze: f32,
}

/// One sampler per session. Drop it on session end to release input source handles.
#[derive(Default)]
pub struct FrameSampler {
    /// Viewer pose, absent when tracking is unavailable.
    pub head: Option<wxr::Pose>,
    /// Views in the order provided by the runtime.
    pub views: Vec<EyeView>,
    /// Input sources sampled during the current frame.
    pub inputs: Vec<wxr::InputSource>,
    sources: Sources,
    details: Vec<(wxr::InputId, ControllerDetails)>,
}

impl FrameSampler {
    /// Run synchronously inside the owning session's animation callback. Pass a reference
    /// space and layer from that same session. Tracking loss clears the previous sample.
    pub fn sample(
        &mut self,
        frame: &XrFrame,
        reference: &XrReferenceSpace,
        layer: &XrWebGlLayer,
    ) -> Result<(), JsValue> {
        self.views.clear();
        self.inputs.clear();
        self.details.clear();
        self.head = None;
        let Some(viewer) = frame.get_viewer_pose(reference) else {
            return Ok(());
        };
        for raw in viewer.views().iter() {
            // WebXR's FrozenArray<XRView> guarantees this interface, including
            // for polyfills that do not share the browser's constructor.
            let view: XrView = raw.unchecked_into();
            match eye_view(&view, layer) {
                Ok(view) => self.views.push(view),
                Err(error) => {
                    self.views.clear();
                    return Err(error);
                }
            }
        }
        self.head = Some(transform(viewer.transform()));
        sample_inputs(
            &frame.session(),
            frame,
            reference,
            &self.sources,
            &mut self.inputs,
            |id, details| self.details.push((id, details)),
        );
        Ok(())
    }

    /// Look up pose validity and squeeze value for a sampled input source.
    pub fn details(&self, id: wxr::InputId) -> Option<&ControllerDetails> {
        self.details
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, data)| data)
    }

    /// Returns the browser promise for the caller to observe. A disconnected
    /// source or one without pulse support has no promise.
    pub fn pulse(
        &self,
        id: wxr::InputId,
        intensity: f32,
        duration: std::time::Duration,
    ) -> Option<js_sys::Promise> {
        let motor = actuator(&self.source(id)?)?;
        Some(pulse(&motor, intensity, duration))
    }

    /// Resolve profiles or haptic actuators on demand for a connected source.
    pub fn source(&self, id: wxr::InputId) -> Option<XrInputSource> {
        self.inputs.iter().find(|input| input.id == id)?;
        self.sources.get(id)
    }
}

fn eye_view(view: &XrView, layer: &XrWebGlLayer) -> Result<EyeView, JsValue> {
    let eye = match view.eye() {
        XrEye::Left => wxr::Eye::Left,
        XrEye::Right => wxr::Eye::Right,
        XrEye::None => wxr::Eye::Mono,
        XrEye::__Invalid => return Err("unknown WebXR eye".into()),
    };
    let rect = layer.get_viewport(view).ok_or("missing XR viewport")?;
    let projection: [f32; 16] = view
        .projection_matrix()
        .try_into()
        .map_err(|_| "invalid XR projection length")?;
    if !projection.iter().all(|x| x.is_finite()) || rect.width() <= 0 || rect.height() <= 0 {
        return Err("invalid projection or viewport".into());
    }
    Ok(EyeView {
        eye,
        pose: transform(view.transform()),
        projection,
        viewport: [rect.x(), rect.y(), rect.width(), rect.height()],
    })
}

fn gamepad(source: &XrInputSource) -> Option<web_sys::Gamepad> {
    let value = source.gamepad();
    (!value.is_null_or_undefined()).then(|| value.unchecked_into())
}

fn actuator_of(gamepad: &web_sys::Gamepad) -> Option<GamepadHapticActuator> {
    let actuators = gamepad.haptic_actuators();
    if actuators.is_null_or_undefined() || actuators.length() == 0 {
        return None;
    }
    let value = actuators.get(0);
    js_sys::Reflect::get(&value, &JsValue::from_str("pulse"))
        .ok()?
        .is_function()
        .then(|| value.unchecked_into())
}

pub(crate) fn pulse(
    motor: &GamepadHapticActuator,
    intensity: f32,
    duration: std::time::Duration,
) -> js_sys::Promise {
    // WebIDL doubles must be finite.
    let intensity = if intensity.is_nan() {
        0.0
    } else {
        intensity.clamp(0.0, 1.0)
    };
    motor.pulse(intensity as f64, duration.as_secs_f64() * 1000.0)
}

/// Whether the actuator has the draft's `playPCM`, which a browser without the extension does not.
pub(crate) fn has_play_pcm(motor: &GamepadHapticActuator) -> bool {
    js_sys::Reflect::get(motor, &JsValue::from_str("playPCM"))
        .is_ok_and(|method| method.is_function())
}

/// The sample-rate range a browser's `AudioBuffer` must accept, per the Web Audio API.
const AUDIO_RATES: RangeInclusive<f32> = 3_000.0..=768_000.0;

/// Wrap the samples in an `AudioBuffer` and hand them to the actuator's `playPCM`.
///
/// The buffer is constructed directly rather than through an `AudioContext`: an `AudioBuffer` has a
/// constructor of its own and needs no audio graph, which is what makes this a copy rather than a
/// playback patch in the page. The returned promise is dropped for the same reason `pulse`'s is - the
/// core's word is a request that has been sent.
///
/// A rate outside [`AUDIO_RATES`] is resampled to the nearest end rather than refused: an app authoring
/// at an OpenXR device's native rate - `xrGetDeviceSampleRateFB` can be well below this range - should
/// not need a second waveform for the browser, and resampling keeps the duration and the shape.
pub(crate) fn play_pcm(
    motor: &GamepadHapticActuator,
    samples: &[f32],
    sample_rate: f32,
) -> Result<(), wxr::Error> {
    let (samples, rate) = if AUDIO_RATES.contains(&sample_rate) {
        (Cow::Borrowed(samples), sample_rate)
    } else {
        let rate = sample_rate.clamp(*AUDIO_RATES.start(), *AUDIO_RATES.end());
        (Cow::Owned(resample(samples, sample_rate, rate)?), rate)
    };
    let options = web_sys::AudioBufferOptions::new(samples.len() as u32, rate);
    let buffer = web_sys::AudioBuffer::new(&options).map_err(|error| {
        wxr::Error::Rejected(format!("make an audio buffer for haptics: {error:?}").into())
    })?;
    buffer
        .copy_to_channel(samples.as_ref(), 0)
        .map_err(|error| {
            wxr::Error::Rejected(
                format!("copy haptic samples into an audio buffer: {error:?}").into(),
            )
        })?;
    let _ = motor.play_pcm(buffer.as_ref());
    Ok(())
}

/// Linear resampling to `to` hertz, keeping the waveform's duration.
///
/// Haptic waveforms are low-rate signals far below any `AudioBuffer`'s Nyquist, so linear interpolation
/// is enough to lift one into the range; what must survive is the shape and the duration, not
/// audio-grade reconstruction.
fn resample(samples: &[f32], from: f32, to: f32) -> Result<Vec<f32>, wxr::Error> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let length = (samples.len() as f64 * (to as f64) / (from as f64))
        .round()
        .max(1.0);
    if length > u32::MAX as f64 {
        return Err(wxr::Error::Rejected(
            "a haptic waveform this long at this rate has no audio buffer".into(),
        ));
    }
    let length = length as usize;
    let mut out = Vec::new();
    out.try_reserve_exact(length)
        .map_err(|_| wxr::Error::Rejected("no memory to resample a haptic waveform".into()))?;
    if length == 1 || samples.len() == 1 {
        out.resize(length, samples[0]);
        return Ok(out);
    }
    let step = (samples.len() - 1) as f64 / (length - 1) as f64;
    for index in 0..length {
        let position = index as f64 * step;
        let lower = position.floor() as usize;
        let upper = (lower + 1).min(samples.len() - 1);
        let t = (position - lower as f64) as f32;
        out.push(samples[lower] + (samples[upper] - samples[lower]) * t);
    }
    Ok(out)
}

pub(crate) fn actuator(source: &XrInputSource) -> Option<GamepadHapticActuator> {
    actuator_of(&gamepad(source)?)
}

pub(crate) fn sample_inputs(
    session: &XrSession,
    frame: &XrFrame,
    reference: &XrReferenceSpace,
    sources: &Sources,
    out: &mut Vec<wxr::InputSource>,
    mut details: impl FnMut(wxr::InputId, ControllerDetails),
) {
    let held = session.input_sources();
    for index in 0..held.length() {
        let Some(source) = held.get(index) else {
            continue;
        };
        let handedness = match source.handedness() {
            XrHandedness::Left => wxr::Handedness::Left,
            XrHandedness::Right => wxr::Handedness::Right,
            XrHandedness::None | XrHandedness::__Invalid => wxr::Handedness::Unknown,
        };

        let grip = source
            .grip_space()
            .and_then(|space| frame.get_pose(&space, reference));
        let aim = frame.get_pose(&source.target_ray_space(), reference);
        // Whether that aim was measured or guessed, which is the one trust question a pose has that
        // `emulated_position` answers - and the target ray is the pose every source has, where a gaze
        // cursor has no grip at all.
        let emulated_position = grip
            .as_ref()
            .or(aim.as_ref())
            .is_some_and(|pose| pose.emulated_position());

        // The generated attribute names the DOM type and this backend leaves it to `web-sys`: a gamepad
        // is not WebXR's object, and mirroring it would be a second Rust type for one thing. It is read
        // once, and so are the two arrays below: each is a getter that hands back a fresh JS object, and
        // a frame asking a controller several questions should not make one object per question.
        let gamepad = gamepad(&source);
        // Only xr-standard defines these button and axis slots.
        let standard = gamepad.as_ref().filter(|pad| {
            js_sys::Reflect::get(pad, &JsValue::from_str("mapping"))
                .is_ok_and(|mapping| mapping == "xr-standard")
        });
        let buttons = standard.map(web_sys::Gamepad::buttons);
        let axes = standard.map(web_sys::Gamepad::axes);
        let button = |index: u32| {
            buttons.as_ref().and_then(|buttons| {
                let value = buttons.get(index);
                (!value.is_null_or_undefined())
                    .then(|| value.unchecked_into::<web_sys::GamepadButton>())
            })
        };
        let axis = |index: u32| {
            axes.as_ref()
                .and_then(|axes| axes.get(index).as_f64())
                .unwrap_or(0.0) as f32
        };
        let (pad_x, pad_y) = (axis(0), axis(1));
        let (stick_x, stick_y) = (axis(2), axis(3));
        let (axis_x, axis_y) = if stick_x == 0.0 && stick_y == 0.0 && (pad_x != 0.0 || pad_y != 0.0)
        {
            (pad_x, pad_y)
        } else {
            (stick_x, stick_y)
        };
        // The trigger is one button with two answers - whether it is down and how far - so it is looked
        // up once, and the press and the value below both read that one answer.
        let trigger = button(0);
        let squeeze = button(1);
        let id = sources.id(&source);
        details(
            id,
            ControllerDetails {
                grip_valid: grip.is_some(),
                aim_valid: aim.is_some(),
                squeeze: squeeze.as_ref().map_or(0.0, |button| button.value() as f32),
            },
        );

        // A source with no grip pose is an aim and nothing to hold - a gaze cursor - and it is not
        // untracked: it has a direction, and the direction is the whole of it.
        let tracked = grip.is_some() || aim.is_some();
        // How fast it is moving, from the grip - which is the part with a place, and the pose WebXR
        // reports a controller's speed on. A source with no grip pose has no speed to report either.
        let motion = grip.as_ref().and_then(motion);
        out.push(wxr::InputSource {
            // The same map the event handlers use, so a frame and an event name the same source the same
            // way - which is the whole reason the core has an id where WebXR has an object.
            id,
            handedness,
            target_ray_mode: input::target_ray_mode(&source),
            // A source with a `hand` is one with a skeleton to ask for, which is the whole of what WebXR
            // says about it: whether the fingers are tracked is `hand`'s answer, not this one's.
            hand: source.hand().is_some(),
            // And whether there is an actuator to send to, which is the gamepad's list being non-empty -
            // the one thing about a source that WebXR answers through the gamepad rather than through the
            // source itself.
            haptics: gamepad.as_ref().and_then(actuator_of).is_some(),
            // Whether the runtime draws this one itself, which a browser knows and the other two do not
            // have a way to say.
            skip_rendering: XrInputSource::skip_rendering(&source),
            emulated_position,
            motion,
            // No browser says whether a source is in a hand: `tracked` is the whole of what WebXR
            // reports about a controller's state.
            held: None,
            grip: grip
                .map(|pose| transform(pose.transform()))
                .unwrap_or(wxr::Pose::IDENTITY),
            aim: aim
                .map(|pose| transform(pose.transform()))
                .unwrap_or(wxr::Pose::IDENTITY),
            tracked,
            buttons: wxr::Buttons {
                select: trigger.as_ref().is_some_and(|button| button.pressed()),
                squeeze: squeeze.is_some_and(|button| button.pressed()),
                // The third reserved slot is the stick itself, pressed down. A controller whose stick
                // is a touchpad has its click in the same slot, which is the core's one stick too.
                thumbstick_click: button(3).is_some_and(|button| button.pressed()),
                // No `xr-standard` slot is a menu: index 4 and up are the device's own buttons, and the
                // platform's system button is reserved rather than exposed. Which of a controller's
                // extra buttons opens a menu is a profile question this mapping cannot answer, so
                // saying otherwise would report some other button as one the platform may keep.
                menu: false,
            },
            axes: wxr::Axes {
                trigger: trigger
                    .as_ref()
                    .map(|button| button.value() as f32)
                    .unwrap_or(0.0),
                // The core has one pair of axes and `xr-standard` has two places they can come from:
                // the touchpad in the first pair and the thumbstick in the second. A controller with
                // only a pad - a Vive wand, a Daydream remote - reports it in the first pair and leaves
                // the second at zero, so a nonzero first pair is the pad being used. A controller with
                // a stick is bound the other way round, and a stick at rest reads the same zero a pad
                // nobody is touching does.
                //
                // A gamepad's Y axis is positive down - the Gamepad specification calls -1 "forward" -
                // and the core's is positive up.
                thumbstick: wxr::glam::Vec2::new(axis_x, -axis_y),
            },
        });
    }
}
