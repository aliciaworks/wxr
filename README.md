# wxr

[![CI](https://img.shields.io/github/actions/workflow/status/aliciaworks/wxr/ci.yml?branch=main)](https://github.com/aliciaworks/wxr/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/wxr)](https://crates.io/crates/wxr)
[![docs.rs](https://img.shields.io/docsrs/wxr)](https://docs.rs/wxr)
[![license](https://img.shields.io/crates/l/wxr)](LICENSE)

An XR core: one session vocabulary, with a backend for each platform and a renderer behind wgpu.

```text
                     wxr                 sessions, views, poses, images
                      │
         ┌────────────┼────────────┐
         │            │            │
      OpenXR        WebXR      CompositorServices
         │            │          + ARKit
         └────────────┼────────────┘
                      │
                   wxr-render
                      │
                     wgpu
```

The core does not choose a graphics API or create a device. A backend supplies the platform's images, the
renderer draws into them, and `Downcast::as_backend` provides an escape hatch to the native API when the
common vocabulary is deliberately not enough.

**Status:** `0.1.x`, experimental. The API can still change as backends and applications exercise it.

## Packages

| Crate | Responsibility |
| --- | --- |
| [`wxr`](crates/wxr) | Sessions, reference spaces, frames, layers and input. No platform code. Published on crates.io; MSRV 1.85. |
| [`wxr-render`](crates/wxr-render) | Import native images as wgpu textures and draw a frame. |
| [`wxr-openxr`](crates/wxr-openxr) | OpenXR sessions and Vulkan interop on Windows and Linux. |
| [`wxr-webxr`](crates/wxr-webxr) | WebXR sessions in a wasm browser, including Layers and WebGPU bindings. |
| [`wxr-apple`](crates/wxr-apple) | CompositorServices, Metal, ARKit and Game Controller on visionOS. Source-only for now. |

The first four libraries use registry dependencies when packaged. `wxr-apple` remains workspace-local because
the visionOS C bindings it needs are not yet available in the published `objc2-ar-kit` crate; what an app
linking it must carry - the archive, the C shim, the frameworks - is the linking contract in
[apps/visionos/README.md](apps/visionos/README.md), checked by `Tools/check_apple_link.sh`.

## Getting started

```sh
cargo add wxr
```

The mock backend exercises the core lifecycle without a headset:

```rust
use wxr::{Backend as _, Session as _};

fn main() -> Result<(), wxr::Error> {
    let session = wxr::mock::MockBackend::default()
        .connect((), wxr::SessionMode::ImmersiveVr)?;
    assert_eq!(session.state(), wxr::State::Connecting);
    Ok(())
}
```

See [the API documentation](https://docs.rs/wxr), the [frame-loop consumer example](crates/wxr/examples/frame_loop.rs),
and [the complete escape-hatch example](crates/wxr/examples/escape_hatch.rs). The OpenXR examples live in
[`crates/wxr-openxr/examples`](crates/wxr-openxr/examples), and the browser smoke page is in
[`crates/wxr-webxr-smoke`](crates/wxr-webxr-smoke).

## Frame sampler

`wxr-webxr` drives the session loop for a renderer that hands its frames to wxr. A renderer that
already owns its XR animation callback and its WebGL context cannot hand over the loop, and
`FrameSampler` is the other door: one sampler per session, `sample()` called synchronously inside the
owning callback, and the tracking, the views and the input sources read off it afterwards.

```rust
let mut sampler = FrameSampler::default();
// inside the session's XR animation callback:
sampler.sample(&frame, &reference_space, &layer)?;
let head = sampler.head;   // Option<wxr::Pose>, absent when tracking is unavailable
let views = &sampler.views; // per eye: pose, WebGL projection, framebuffer viewport
let inputs = &sampler.inputs; // this frame's controllers and hands
```

Tracking loss clears the previous sample, so a stale frame is never rendered. The Node consumer under
[`Tools/frame-sampler`](Tools/frame-sampler) is the executable spec of this contract, and
[`crates/wxr-webxr-smoke`](crates/wxr-webxr-smoke) covers the loop-owning path in a browser.

## Design

- **WebXR is the shared vocabulary**, not a wrapper around OpenXR. It is the smallest of the three APIs, so
  each backend reduces its native model to the same session, spaces, views and input.
- **Images stay opaque to the core.** `Session::Image` is associated: Vulkan images, WebXR textures and Metal
  textures do not need a fake common handle.
- **The application or renderer owns the device.** OpenXR adopts an existing Vulkan device, WebXR receives a
  `GPUDevice`, and wgpu adopts the compositor's Metal device on visionOS.
- **Platform-specific functionality stays on the backend.** The core does not invent a lowest-common-feature
  for something only one runtime can answer.
- **Testing does not require a headset.** The mock backend covers lifecycle, spaces, input, hands, layers,
  anchors and frames on an ordinary development machine.

A session has one frame-loop owner, chosen when it is made: either the application drives
`begin`/`views`/`end`, or `wxr-webxr`'s `FrameSampler` samples inside the page's XR animation callback.
The two doors never drive the same session; a consumer that needed both would be the signal for the
vocabulary to grow an owner, not for two loops to share one clock.

## Repository layout

```text
crates/wxr/             the core and mock backend
crates/wxr-render/      wgpu image import and drawing
crates/wxr-openxr/      the OpenXR backend and examples
crates/wxr-webxr/       the browser backend and generated WebXR bindings
crates/wxr-apple/       the visionOS backend and C shim
apps/visionos/          the simulator application and build scripts
patches/                small, reviewable diffs against released wgpu crates
vendor/objc2/           the generated visionOS objc2 source closure
Tools/                  gates, coverage and source-generation checks
```

## Build and verify

A fresh checkout first materialises the patched wgpu releases. objc2 is already checked in under `vendor/`.

```sh
bash Tools/patch-deps.sh
bash Tools/gates.sh
```

`gates.sh` runs what the current host can actually verify: formatting, file-size and generated-binding checks,
unit tests, clippy, rustdoc, and on a Mac the visionOS build and simulator application link. Tests that need
an OpenXR runtime or a browser say when they skip instead of pretending to have run.

The mechanical API coverage report is separate from correctness and can be reproduced with:

```sh
python3 Tools/xr_coverage.py --no-network
```

## License

MIT. See [LICENSE](LICENSE). The third-party content this repository carries - the WebXR IDL under the
W3C Software and Document License, the wgpu patches against MIT/Apache-2.0 upstreams, and the vendored
objc2 - is licensed by each one's own terms, recorded in
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).