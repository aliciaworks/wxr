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
        extends = "PermissionStatus",
        extends = "::js_sys::Object",
        js_name = "XRPermissionStatus",
        typescript_type = "XRPermissionStatus"
    )]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrPermissionStatus` class."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRPermissionStatus)"]
    pub type XrPermissionStatus;
    #[wasm_bindgen(method, getter, js_class = "XRPermissionStatus", js_name = "granted")]
    #[doc = "Getter for the `granted` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRPermissionStatus/granted)"]
    pub fn granted(this: &XrPermissionStatus) -> ::js_sys::Array;
    #[wasm_bindgen(method, setter, js_class = "XRPermissionStatus", js_name = "granted")]
    #[doc = "Setter for the `granted` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRPermissionStatus/granted)"]
    pub fn set_granted(this: &XrPermissionStatus, value: &::wasm_bindgen::JsValue);
}
