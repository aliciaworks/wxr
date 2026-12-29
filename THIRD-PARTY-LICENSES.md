# Third-party licensing

This workspace is MIT - see [LICENSE](LICENSE). The third-party content it carries is licensed by
each one's own terms, and this file is the record of which is which.

## The WebXR IDL - `crates/wxr-webxr/webidl/`

The WebXR specifications' IDL: eleven files verbatim from [w3c/webref](https://github.com/w3c/webref)
(MIT, Copyright (c) 2020 World Wide Web Consortium, as a repository - the IDL it carries is the
specifications' own), and seven cut from the Community Group and WebApps drafts' Bikeshed sources at
pinned commits. The specifications' documents are licensed by their contributors under the **W3C
Software and Document License**; the full text is in
[crates/wxr-webxr/webidl/LICENSE.md](crates/wxr-webxr/webidl/LICENSE.md), which ships with the
`wxr-webxr` crate, and each extracted file's header names its source repository and commit (one
extraction, `webxr-face-tracking-1`, has no LICENSE file at its pinned commit; the license note
records how it is treated).
`externs.webidl` is wxr's own and under this workspace's MIT license.

The Rust under `crates/wxr-webxr/src/sys/` is generated from that IDL by
`Tools/refresh_webxr_idl.py`, and each generated file carries the attribution beside it.

## The wgpu patches - `patches/`

The patches are diffs against crates.io releases, and the upstream licenses apply to the trees they
patch - a diff changes those trees and adds no content of its own:

- `wgpu`, `wgpu-core`, `wgpu-hal`, `wgpu-types` (base 31.0.1) - upstream
  [gfx-rs/wgpu](https://github.com/gfx-rs/wgpu), **MIT OR Apache-2.0**, copyright the wgpu
  developers. `patches/README.md` records what each patch carries and when it dies.
- `raw-window-metal` (base 1.1.0) - upstream
  [rust-windowing/raw-window-metal](https://github.com/rust-windowing/raw-window-metal), **MIT OR
  Apache-2.0**, copyright the raw-window-metal developers.

## The vendored objc2 - `vendor/objc2/`

The objc2 source closure at a pinned revision, checked in because the generated ARKit bindings have
no crates.io base to patch. Its licensing is its own and preserved in place:
[vendor/objc2/LICENSE.md](vendor/objc2/LICENSE.md) - the `objc2`, `block2`, `objc2-foundation` and
`objc2-encode` crates are MIT, and the framework crates are Zlib, Apache-2.0 or MIT at your option.

## Everything else

The remaining dependencies arrive from crates.io under the licenses their manifests name.