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
        extends = "::js_sys::Object",
        js_name = "XRTransientInputHitTestResult",
        typescript_type = "XRTransientInputHitTestResult"
    )]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrTransientInputHitTestResult` class."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRTransientInputHitTestResult)"]
    pub type XrTransientInputHitTestResult;
    #[wasm_bindgen(
        method,
        getter,
        js_class = "XRTransientInputHitTestResult",
        js_name = "inputSource"
    )]
    #[doc = "Getter for the `inputSource` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRTransientInputHitTestResult/inputSource)"]
    pub fn input_source(this: &XrTransientInputHitTestResult) -> XrInputSource;
    #[wasm_bindgen(
        method,
        getter,
        js_class = "XRTransientInputHitTestResult",
        js_name = "results"
    )]
    #[doc = "Getter for the `results` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRTransientInputHitTestResult/results)"]
    pub fn results(this: &XrTransientInputHitTestResult) -> ::js_sys::Array;
}
