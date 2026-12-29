# Changelog

All notable changes to this workspace are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the versioning is SemVer as a `0.x`
workspace, in which a minor bump is a breaking one.

## [Unreleased]

### Added

- **Backend probe** (`wxr`): `Backend::probe` reports the capability `Features` a runtime can offer
  before a session exists. The mock answers the flags it serves, OpenXR reads its instance extensions
  and system properties at load, visionOS reports ARKit provider support and the layer's foveation,
  and WebXR answers `Features::NONE` because the browser grants features only with a session. The mock
  now also sets `FOVEATED_RENDERING` when its flag is on, matching what the session answers.

- **Haptic PCM** (`wxr`, `wxr-openxr`, `wxr-webxr`): `Features::HAPTIC_PCM` names the waveform behind
  `Session::play_pcm` separately from the plain buzz `Features::HAPTICS`. OpenXR reports it from
  `XR_FB_haptic_pcm` in both probe and session, the mock reports it with its haptics, and WebXR
  implements the draft `GamepadHapticActuator.playPCM` by copying the samples into an `AudioBuffer` -
  resampling rates outside the buffer's nominal range - and sets the bit when a connected actuator has
  the method. Apple's pattern haptics do not set it. `play_pcm` now treats an empty buffer as a no-op,
  refuses a non-positive or non-finite rate as `Error::Unsupported`, and checks the source before the
  samples across all backends.

- **Frame-loop example** (`wxr`): `examples/frame_loop.rs` is one minimal consumer written against the
  core only: it probes the backend, connects, drains the lifecycle and visibility events, asks for a
  floor space, runs `begin`/`views`/`end` frames, reads the input sources, pulses and plays one
  waveform, and requests exit. The examples gate runs it, so the consumer path is checked wherever the
  core builds.

### Fixed

- **Per-image meta** (`wxr-apple`): `Session::image_meta` reads the meta of the texture at the
  requested index rather than answering only index zero with the first texture's meta, so a session
  whose compositor dedicates a texture to each eye gets each image's own format, extent and layers.

## [0.2.0] - 2026-12-25

### Added

- **Frame sampler** (`wxr-webxr`): `FrameSampler` for renderers that own their XR animation callback
  and their WebGL context - the viewer pose, the per-eye views with their WebGL projection and
  viewport, the frame's input sources with grip and aim validity and analogue squeeze, and haptics -
  without a second session and without a WebGPU device.
- A web CI job drives the WebXR smoke page in a headless Chromium and runs the frame-sampler Node
  consumer, so both halves of the web path are verified on every push.
- **Quad views** (`wxr`, `wxr-openxr`): `Features::QUAD_VIEWS`, a `QuadView` for the configuration
  and a `QuadViewFrame` for the located half, behind `Session::quad_views` and
  `Session::quad_views_frame`. The mock answers both behind a flag and the OpenXR backend reads
  `XR_VARJO_quad_views` and `PRIMARY_STEREO_WITH_FOVEATED_INSET`. The backend half of the render has
  landed with it: `set_quad_views` makes four swapchains sized from the configuration's recommended
  rectangles, a frame acquires one image from each, `views` locates the four with each naming its own
  image, and `end` submits a projection layer of four. `Session::image_meta(index)` answers each
  image's own meta, and `wxr-render` draws every view at the size its image is; see `docs/quad-views.md`.
- **Gaze-driven foveation** (`wxr`, `wxr-openxr`): `Features::FOVEATED_RENDERING`,
  `Session::foveated_rendering` and `Session::foveated_rendering_active`, which ask whether the runtime
  foveates on its own rather than by the app's `set_foveation` request, and whether it is following the
  wearer's eyes this frame. The mock answers both behind a flag; the OpenXR backend reads
  `XR_VARJO_foveated_rendering`'s system property once at creation and locates the extension's combined
  eye space per frame - the reading the extension's own consumers take. The extension's two chains are
  requests for foveated views rather than readings, and that request half is not landed; see
  `docs/foveated-rendering.md`.
- `MockBackend` is `#[non_exhaustive]`: it grows a field per capability a test can ask for, and a
  downstream exhaustive literal is a compile error waiting for the next one. Build it with `Default`
  and assign the fields a test needs.
- **Scriptable mocks, first slice** (`wxr`): `MockBackend.fail_begin` and `MockBackend.fail_views`
  inject a `Present` refusal on one named frame, so a consumer's error handling - retry, recover,
  cleanup - is testable without a misbehaving runtime. The shape and what is deliberately not in the
  slice (`end` failure semantics, scripted poses, event queues) are pinned in `docs/architecture.md`.

### Changed

- **wgpu 31**: the workspace and its `patches/` fork move from wgpu 30 to 31, together with the
  objc2 bindings that ship with it. A consumer on wgpu 30 must move with it. The fork patches are
  rebased to the 31.0.1 releases; `patches/README.md` records what each carries and when it dies.
- The smoke page's browser runs without its sandbox on CI runners, where AppArmor restricts
  unprivileged user namespaces and the zygote's sandbox setup would otherwise trap at startup.

## [0.1.2] - 2026-12-16

- The `request_exit` fix, one command encoder per stereo frame, the OpenXR quick-start and the
  WebXR frame-loop guidance.

## [0.1.1] - 2026-12-16

- One version across the workspace and its internal dependencies; the completed public documentation,
  the mock offset-space behaviour, and the OpenXR guard that keeps views out of an unacquired frame.

## [0.1.0] - 2026-12-15

- The core and the three backend packages, prepared and published.
