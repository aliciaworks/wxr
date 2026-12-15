# wxr-webxr

The WebXR backend for wxr, for `wasm32-unknown-unknown` browsers. Its session, reference spaces and frames
arrive asynchronously, so the core's `State::Connecting` and frame callback are part of the backend rather
than hidden behind a synchronous pretence.

The generated WebXR bindings live in this crate rather than in `web-sys`, including Layers and the WebGPU
binding. The application supplies the `GPUDevice`; for an XR-compatible adapter, follow the adapter setup
documented in the wxr repository. WebXR and the WebGPU binding also have to be enabled in the browser.

Version `0.1.0`: usable for experiments and early applications, with API changes still possible.

- [Documentation](https://docs.rs/wxr-webxr)
- [Repository and adapter setup](https://github.com/aliciaworks/wxr)

License: MIT.
