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
        js_name = "XRTransientInputHitTestSource",
        typescript_type = "XRTransientInputHitTestSource"
    )]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrTransientInputHitTestSource` class."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRTransientInputHitTestSource)"]
    pub type XrTransientInputHitTestSource;
    #[wasm_bindgen(method, js_class = "XRTransientInputHitTestSource")]
    #[doc = "The `cancel()` method."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRTransientInputHitTestSource/cancel)"]
    pub fn cancel(this: &XrTransientInputHitTestSource);
}
