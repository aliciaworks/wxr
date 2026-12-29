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
        js_name = "XRGPUDepthInformation",
        typescript_type = "XRGPUDepthInformation"
    )]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrgpuDepthInformation` class."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRGPUDepthInformation)"]
    pub type XrgpuDepthInformation;
    #[wasm_bindgen(
        method,
        getter,
        js_class = "XRGPUDepthInformation",
        js_name = "texture"
    )]
    #[doc = "Getter for the `texture` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRGPUDepthInformation/texture)"]
    pub fn texture(this: &XrgpuDepthInformation) -> ::wasm_bindgen::JsValue;
    #[wasm_bindgen(
        method,
        js_class = "XRGPUDepthInformation",
        js_name = "getViewDescriptor"
    )]
    #[doc = "The `getViewDescriptor()` method."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRGPUDepthInformation/getViewDescriptor)"]
    pub fn get_view_descriptor(this: &XrgpuDepthInformation) -> ::wasm_bindgen::JsValue;
}
