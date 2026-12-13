//! Haptics: the buzz a controller can be asked for.
//!
//! WebXR has no haptics of its own. A source that can be felt carries a gamepad, and the gamepad carries
//! actuators, so this is where the gamepads module's `hapticActuators` meets the core's calls. The two it
//! implements are the Gamepad specification's `pulse` - an intensity and a length, which is the shape every
//! browser that has an actuator has - and `reset`, the same buzz ended before its length is up.
//!
//! The draft's `playPCM` is *bound* (`Tools/refresh_webxr_idl.py` generates it) and not called here, and the
//! reason is the argument it takes: an `AudioBuffer` is a Web Audio object, made by an `AudioContext`, and
//! this backend has no audio graph and no reason for one. The samples the core hands over are exactly what an
//! `AudioBuffer` is made of, so the day it is worth it, it is `createBuffer` and a copy - a piece of its own
//! rather than a line here, and one OpenXR's `XR_FB_haptic_pcm` already answers without.

use super::*;

pub(super) use crate::sampler::actuator;

impl WebXrSession {
    /// `GamepadHapticActuator.pulse`, which the browser measures in milliseconds.
    ///
    /// The promise it returns is dropped rather than awaited: the core's word is a request that has been
    /// sent, and making a frame's timing depend on a controller's would be the tail wagging the dog - the
    /// buzz either happens or it does not, and the frame has moved on either way.
    ///
    /// A source the session has not seen, or one with no actuator, is `Unsupported`: the caller can find out
    /// from `InputSource::haptics` before asking, and an answer it can act on is worth more than a quiet
    /// nothing.
    pub(super) fn pulse_impl(
        &mut self,
        source: wxr::InputId,
        intensity: f32,
        duration: Duration,
    ) -> Result<(), wxr::Error> {
        let input = self
            .sources
            .get(source)
            .ok_or_else(|| wxr::Error::Unsupported("haptics".into()))?;
        let actuator = actuator(&input)
            .ok_or_else(|| wxr::Error::Unsupported("haptics on this source".into()))?;
        // `clamp` passes NaN through, and `pulse` takes a WebIDL `double`, whose conversion rejects NaN with a
        // `TypeError` - an exception out of the wasm frame rather than a buzz. NaN is not an intensity, so it
        // becomes the quiet end of the range, and the infinities keep the clamp.
        let intensity = if intensity.is_nan() {
            0.0
        } else {
            intensity.clamp(0.0, 1.0)
        };
        let _ = actuator.pulse(
            intensity as f64,
            // Fractional rather than whole milliseconds: a sub-millisecond buzz truncated to zero is no
            // buzz at all, and the browser takes the number as a double.
            duration.as_secs_f64() * 1000.0,
        );
        Ok(())
    }

    /// `GamepadHapticActuator.reset`, which is the buzz taken back rather than allowed to run out.
    ///
    /// The same two refusals as [`pulse_impl`](WebXrSession::pulse_impl) and for the same reason - a source
    /// that has no motor cannot be told to stop one - and the promise is dropped for the same reason too. A
    /// source that is simply not buzzing is `Ok`: the browser stops what it has, and a stop with nothing
    /// behind it is a request the platform has already answered.
    pub(super) fn stop_impl(&mut self, source: wxr::InputId) -> Result<(), wxr::Error> {
        let input = self
            .sources
            .get(source)
            .ok_or_else(|| wxr::Error::Unsupported("haptics".into()))?;
        let actuator = actuator(&input)
            .ok_or_else(|| wxr::Error::Unsupported("haptics on this source".into()))?;
        let _ = actuator.reset();
        Ok(())
    }
}
