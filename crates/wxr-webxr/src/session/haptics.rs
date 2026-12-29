//! Haptics: the buzz and the waveform a controller can be asked for.
//!
//! WebXR has no haptics of its own. A source that can be felt carries a gamepad, and the gamepad carries
//! actuators, so this is where the gamepads module's `hapticActuators` meets the core's calls. The two the
//! Gamepad specification gives every actuator are `pulse` - an intensity and a length - and `reset`, the same
//! buzz ended before its length is up.
//!
//! The Gamepad Haptics PCM draft adds `playPCM(AudioBuffer)`, which is the same idea as OpenXR's
//! `XR_FB_haptic_pcm`: the app hands over samples instead of a description. It is bound only where the
//! browser has the method, and the core's [`Features::HAPTIC_PCM`](wxr::Features::HAPTIC_PCM) says whether
//! any connected actuator does.

use super::*;
use crate::sampler::play_pcm;
pub(super) use crate::sampler::{actuator, has_play_pcm};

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
        let _ = crate::sampler::pulse(&actuator, intensity, duration);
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
        if !js_sys::Reflect::get(&actuator, &JsValue::from_str("reset"))
            .is_ok_and(|reset| reset.is_function())
        {
            return Err(wxr::Error::Unsupported("haptic reset".into()));
        }
        let _ = actuator.reset();
        Ok(())
    }

    /// `GamepadHapticActuator.playPCM`, which the draft defines as taking an `AudioBuffer`.
    ///
    /// The same source and actuator refusals as [`pulse_impl`](WebXrSession::pulse_impl), and one more:
    /// an actuator without the draft method cannot play a waveform. An empty buffer is the no-op the draft
    /// itself defines, and a non-positive or non-finite rate is [`wxr::Error::Unsupported`], so an app sees
    /// the same contract across both backends. A buffer the browser refuses to construct is
    /// [`wxr::Error::Rejected`] with the browser's reason.
    pub(super) fn play_pcm_impl(
        &mut self,
        source: wxr::InputId,
        samples: &[f32],
        sample_rate: f32,
    ) -> Result<(), wxr::Error> {
        let input = self
            .sources
            .get(source)
            .ok_or_else(|| wxr::Error::Unsupported("haptics".into()))?;
        let actuator = actuator(&input)
            .ok_or_else(|| wxr::Error::Unsupported("haptics on this source".into()))?;
        if !has_play_pcm(&actuator) {
            return Err(wxr::Error::Unsupported("haptic samples".into()));
        }
        if samples.is_empty() {
            return Ok(());
        }
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return Err(wxr::Error::Unsupported(
                "haptic samples at a non-positive rate".into(),
            ));
        }
        play_pcm(&actuator, samples, sample_rate)
    }
}
