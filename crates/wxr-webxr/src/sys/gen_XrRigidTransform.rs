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
        js_name = "XRRigidTransform",
        typescript_type = "XRRigidTransform"
    )]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrRigidTransform` class."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform)"]
    pub type XrRigidTransform;
    #[wasm_bindgen(method, getter, js_class = "XRRigidTransform", js_name = "position")]
    #[doc = "Getter for the `position` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/position)"]
    pub fn position(this: &XrRigidTransform) -> DomPointReadOnly;
    #[wasm_bindgen(method, getter, js_class = "XRRigidTransform", js_name = "orientation")]
    #[doc = "Getter for the `orientation` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/orientation)"]
    pub fn orientation(this: &XrRigidTransform) -> DomPointReadOnly;
    #[wasm_bindgen(method, getter, js_class = "XRRigidTransform", js_name = "matrix")]
    #[doc = "Getter for the `matrix` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/matrix)"]
    pub fn matrix(this: &XrRigidTransform) -> ::alloc::vec::Vec<f32>;
    #[wasm_bindgen(method, getter, js_class = "XRRigidTransform", js_name = "inverse")]
    #[doc = "Getter for the `inverse` field of this object."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/inverse)"]
    pub fn inverse(this: &XrRigidTransform) -> XrRigidTransform;
    #[wasm_bindgen(catch, constructor, js_class = "XRRigidTransform")]
    #[doc = "The `new XrRigidTransform(..)` constructor, creating a new instance of `XrRigidTransform`."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/XRRigidTransform)"]
    pub fn new() -> Result<XrRigidTransform, JsValue>;
    #[wasm_bindgen(catch, constructor, js_class = "XRRigidTransform")]
    #[doc = "The `new XrRigidTransform(..)` constructor, creating a new instance of `XrRigidTransform`."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/XRRigidTransform)"]
    pub fn new_with_position(position: &DomPointInit) -> Result<XrRigidTransform, JsValue>;
    #[wasm_bindgen(catch, constructor, js_class = "XRRigidTransform")]
    #[doc = "The `new XrRigidTransform(..)` constructor, creating a new instance of `XrRigidTransform`."]
    #[doc = ""]
    #[doc = "[MDN Documentation](https://developer.mozilla.org/en-US/docs/Web/API/XRRigidTransform/XRRigidTransform)"]
    pub fn new_with_position_and_orientation(
        position: &DomPointInit,
        orientation: &DomPointInit,
    ) -> Result<XrRigidTransform, JsValue>;
}
