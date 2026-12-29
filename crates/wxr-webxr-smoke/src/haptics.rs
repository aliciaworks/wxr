//! The buzz, the buzz taken back, and the waveform - two calls and two counters.
//!
//! Kept out of `tick.rs` only to stay under the file-size limit; everything it uses comes from there.

use super::*;

/// How many times the stub has been told to stop a buzz.
fn resets() -> u32 {
    number("__wxrHapticResets").unwrap_or(0.0) as u32
}

/// One of the stub's counters and readings, if it has written any.
fn number(name: &str) -> Option<f64> {
    js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str(name))
        .ok()
        .and_then(|value| value.as_f64())
}

/// Ask every source to buzz, then take each buzz back, and check the stub heard both halves.
///
/// The two calls are not independent on a real actuator either: a stop is the same object's `reset`, so the
/// answer to one predicts the answer to the other. A source with no motor refuses both, and a stub that
/// counted a stop it never received is exactly what the counter is for - no frame can see a motor. The
/// draft waveform is checked on the same sources, since it is the same actuator's other half.
pub(super) fn buzz(
    session: &mut wxr_webxr::WebXrSession,
    sources: &[wxr::InputSource],
) -> Result<(), String> {
    let mut buzzing = 0u32;
    for source in sources {
        let sent = match session.pulse(source.id, 0.5, Duration::from_millis(100)) {
            Ok(()) => {
                say(&format!("  {:?} buzz sent", source.handedness));
                true
            }
            Err(error) => {
                say(&format!(
                    "  {:?} would not buzz: {error}",
                    source.handedness
                ));
                false
            }
        };
        if sent {
            buzzing += 1;
        }
        match session.stop_pulse(source.id) {
            Ok(()) if sent => say(&format!("  {:?} buzz stopped", source.handedness)),
            Ok(()) => {
                return Err(format!(
                    "a stop was taken for the {:?} source, which has no motor to stop",
                    source.handedness
                ));
            }
            Err(error) if sent => {
                return Err(format!(
                    "the {:?} source buzzed but would not stop: {error}",
                    source.handedness
                ));
            }
            // The same refusal as the buzz, from the same missing actuator.
            Err(_) => say(&format!(
                "  {:?} would not stop a buzz it never had",
                source.handedness
            )),
        }
    }
    if resets() != buzzing {
        return Err(format!(
            "the stub was told to stop {buzzing} buzzes, and counted {}",
            resets()
        ));
    }
    // A handle this session never handed out is refused here too, and for the reason `pulse` refuses one: a
    // stop that answered `Ok` to a number would be a caller that never learns its id was stale.
    if !matches!(
        session.stop_pulse(wxr::InputId::new(u32::MAX)),
        Err(wxr::Error::Unsupported(_))
    ) {
        return Err("a stop for a source this session never had was answered".to_owned());
    }

    // The draft waveform: the stub's actuator advertises `playPCM`, so the feature bit is set and each
    // controller takes an AudioBuffer built from the samples, rate and channel.
    if !session.features().contains(wxr::Features::HAPTIC_PCM) {
        return Err(
            "the stub's actuator plays PCM, and the session did not report HAPTIC_PCM".to_owned(),
        );
    }
    let mut played = 0u32;
    for source in sources {
        match session.play_pcm(source.id, &[0.25, -0.25, 0.5], 8000.0) {
            Ok(()) => {
                played += 1;
                say(&format!("  {:?} waveform sent", source.handedness));
            }
            Err(error) => {
                return Err(format!(
                    "the {:?} controller would not play a waveform: {error}",
                    source.handedness
                ));
            }
        }
    }
    if played == 0 {
        return Err("the stub handed out sources and none played a waveform".to_owned());
    }
    if number("__wxrPcmCalls") != Some(played as f64) {
        return Err(format!(
            "the stub counted {} waveform calls for {played} requests",
            number("__wxrPcmCalls").unwrap_or(0.0)
        ));
    }
    for (name, expected) in [
        ("__wxrPcmChannels", 1.0),
        ("__wxrPcmLength", 3.0),
        ("__wxrPcmRate", 8000.0),
        ("__wxrPcmFirst", 0.25),
    ] {
        if number(name) != Some(expected) {
            return Err(format!(
                "the stub read {name} as {:?}, expected {expected}",
                number(name)
            ));
        }
    }
    // A rate below the range a browser's `AudioBuffer` must accept is lifted to the range's bottom with
    // the duration kept: three samples at 400 Hz are 7.5 ms and become 23 at 3000 Hz.
    let first = &sources[0];
    if let Err(error) = session.play_pcm(first.id, &[0.25, -0.25, 0.5], 400.0) {
        return Err(format!("a low-rate waveform was refused: {error}"));
    }
    for (name, expected) in [
        ("__wxrPcmCalls", played as f64 + 1.0),
        ("__wxrPcmLength", 23.0),
        ("__wxrPcmRate", 3000.0),
        ("__wxrPcmFirst", 0.25),
    ] {
        if number(name) != Some(expected) {
            return Err(format!(
                "after a low-rate waveform the stub read {name} as {:?}, expected {expected}",
                number(name)
            ));
        }
    }
    // An empty buffer is the no-op, a bad rate is refused, and a stranger is refused without reaching a
    // motor - the same contract the OpenXR backend answers.
    let calls = played as f64 + 1.0;
    if let Err(error) = session.play_pcm(first.id, &[], 8000.0) {
        return Err(format!("an empty waveform was refused: {error}"));
    }
    if number("__wxrPcmCalls") != Some(calls) {
        return Err("an empty waveform reached the stub".to_owned());
    }
    if !matches!(
        session.play_pcm(first.id, &[1.0], 0.0),
        Err(wxr::Error::Unsupported(_))
    ) {
        return Err("a waveform at zero rate was answered".to_owned());
    }
    if !matches!(
        session.play_pcm(wxr::InputId::new(u32::MAX), &[1.0], 8000.0),
        Err(wxr::Error::Unsupported(_))
    ) {
        return Err("a waveform for a source this session never had was answered".to_owned());
    }
    say(
        "a buzz and the stop that ends it early both reached the motor, the waveform arrived as an \
         AudioBuffer, and a stranger was refused",
    );
    Ok(())
}
