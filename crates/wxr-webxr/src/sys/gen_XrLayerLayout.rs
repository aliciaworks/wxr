// Generated from the WebXR IDL in `crates/wxr-webxr/webidl/` - the specifications' own, licensed by
// their contributors under the W3C Software and Document License, whose text `webidl/LICENSE.md`
// carries. This software includes material copied from or derived from the W3C WebXR specifications
// listed there. Copyright (C) W3C (MIT, ERCIM, Keio, Beihang). Do not edit by hand: regenerate with
// `python3 Tools/refresh_webxr_idl.py`.
#![allow(unused_imports)]
#![allow(clippy::all)]
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
#[doc = "The `XrLayerLayout` enum."]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XrLayerLayout {
    Default = "default",
    Mono = "mono",
    Stereo = "stereo",
    StereoLeftRight = "stereo-left-right",
    StereoTopBottom = "stereo-top-bottom",
}
