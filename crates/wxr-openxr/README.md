# wxr-openxr

The OpenXR backend for wxr, on Windows and Linux. It connects OpenXR's session, reference spaces, input and
swapchains to the core's WebXR-shaped vocabulary, and imports Vulkan images for `wxr-render` / wgpu.

The renderer and application create the device; the session is told about it through
`XR_KHR_vulkan_enable`. The OpenXR loader is loaded at runtime, so building the crate does not require an
installed runtime. Running a session does, and most runtime tests skip themselves when none is present.

Version `0.1.1`: usable for experiments and early applications, with API changes still possible. Real
headset validation remains part of the project's release work.

- [Documentation](https://docs.rs/wxr-openxr)
- [Repository](https://github.com/aliciaworks/wxr)

License: MIT.
