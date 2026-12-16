# wxr

An XR core: a session, its spaces, frames, targets, layers and input, with no platform code and no chosen
graphics API. The vocabulary is WebXR's because it is the smallest of the three APIs this project targets;
OpenXR, WebXR and CompositorServices are backends behind the same `Session` trait rather than three
different application models.

The crate is the seam, not the renderer or a runtime. `Session::Image` is an associated type because a
Vulkan image, a WebXR texture and a Metal texture are not one type, and `Downcast::as_backend` is the way
back to a platform's own API when the common vocabulary deliberately leaves something out.

This is `0.1.2`: the core is usable and tested, but its API may still change as the backends and real
applications exercise it.

## Without a headset

The mock backend runs the core's lifecycle anywhere:

```rust
use wxr::{Backend as _, Session as _};

fn main() -> Result<(), wxr::Error> {
    let mut session = wxr::mock::MockBackend::default()
        .connect((), wxr::SessionMode::ImmersiveVr)?;
    assert_eq!(session.state(), wxr::State::Connecting);
    Ok(())
}
```

## Backends

`wxr-openxr`, `wxr-webxr` and `wxr-apple` live in the same repository. They are prepared and published
separately: a backend is releasable only when its own dependency graph works for a downstream crate, not
merely inside the wxr workspace.

- [Documentation](https://docs.rs/wxr)
- [Repository and design notes](https://github.com/aliciaworks/wxr)
- [Issue tracker](https://github.com/aliciaworks/wxr/issues)

License: MIT.
