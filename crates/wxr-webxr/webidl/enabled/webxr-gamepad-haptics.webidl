// Extracted from immersive-web/gamepad-haptics at 944e1b12683653f1d6b5fe639cab0a0590ab5493 - the IDL blocks of the specification's Bikeshed
// source, by Tools/refresh_webxr_idl.py. Its license and provenance are recorded in
// ../LICENSE.md. Copyright (C) W3C (MIT, ERCIM, Keio, Beihang).

partial interface GamepadHapticActuator {
  Promise<boolean> playPCM(AudioBuffer sound);
};
