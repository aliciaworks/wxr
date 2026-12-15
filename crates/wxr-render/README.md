# wxr-render

The small rendering seam between a wxr frame and a wgpu device. It imports a backend's native image as a
wgpu texture, builds the two eye projections, and draws into the image the compositor handed over. It does
not create an XR session or choose a graphics API for the application.

The crate uses registry `wgpu`; wxr's own workspace applies patches only for its development builds, not
as a hidden dependency of this package.

Version `0.1.0`: usable for experiments and early applications, with API changes still possible.

- [Documentation](https://docs.rs/wxr-render)
- [Repository](https://github.com/aliciaworks/wxr)

License: MIT.
