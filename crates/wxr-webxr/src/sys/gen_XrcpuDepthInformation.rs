// Generated from the WebXR IDL in `crates/wxr-webxr/webidl/` - the specifications' own, licensed by
// their contributors under the W3C Software and Document License, whose text `webidl/LICENSE.md`
// carries. This software includes material copied from or derived from the W3C WebXR specifications
// listed there. Copyright (C) W3C (MIT, ERCIM, Keio, Beihang). Do not edit by hand: regenerate with
// `python3 Tools/refresh_webxr_idl.py`.
#![allow(unused_imports)]
#![allow(clippy::all)]
use super::*;
use wasm_bindgen::prelude::*;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(
        extends = "XrDepthInformation",
        extends = "::js_sys::Object",
        js_name = "XRCPUDepthInformation",
        typescript_type = "XRCPUDepthInformation"
    )]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrcpuDepthInformation` class."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRCPUDepthInformation)"]
    pub type XrcpuDepthInformation;
    #[wasm_bindgen(method, getter, js_class = "XRCPUDepthInformation", js_name = "data")]
    #[doc = "Getter for the `data` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRCPUDepthInformation/data)"]
    pub fn data(this: &XrcpuDepthInformation) -> ::js_sys::ArrayBuffer;
    #[wasm_bindgen(
        method,
        js_class = "XRCPUDepthInformation",
        js_name = "getDepthInMeters"
    )]
    #[doc = "The `getDepthInMeters()` method."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRCPUDepthInformation/getDepthInMeters)"]
    pub fn get_depth_in_meters(this: &XrcpuDepthInformation, x: f32, y: f32) -> f32;
}
