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
    #[wasm_bindgen(extends = "::js_sys::Object", js_name = "XRRayDirectionInit")]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrRayDirectionInit` dictionary."]
    pub type XrRayDirectionInit;
    #[doc = "Get the `w` field of this object."]
    #[wasm_bindgen(method, getter = "w")]
    pub fn get_w(this: &XrRayDirectionInit) -> Option<f64>;
    #[doc = "Change the `w` field of this object."]
    #[wasm_bindgen(method, setter = "w")]
    pub fn set_w(this: &XrRayDirectionInit, val: f64);
    #[doc = "Get the `x` field of this object."]
    #[wasm_bindgen(method, getter = "x")]
    pub fn get_x(this: &XrRayDirectionInit) -> Option<f64>;
    #[doc = "Change the `x` field of this object."]
    #[wasm_bindgen(method, setter = "x")]
    pub fn set_x(this: &XrRayDirectionInit, val: f64);
    #[doc = "Get the `y` field of this object."]
    #[wasm_bindgen(method, getter = "y")]
    pub fn get_y(this: &XrRayDirectionInit) -> Option<f64>;
    #[doc = "Change the `y` field of this object."]
    #[wasm_bindgen(method, setter = "y")]
    pub fn set_y(this: &XrRayDirectionInit, val: f64);
    #[doc = "Get the `z` field of this object."]
    #[wasm_bindgen(method, getter = "z")]
    pub fn get_z(this: &XrRayDirectionInit) -> Option<f64>;
    #[doc = "Change the `z` field of this object."]
    #[wasm_bindgen(method, setter = "z")]
    pub fn set_z(this: &XrRayDirectionInit, val: f64);
}
impl XrRayDirectionInit {
    #[doc = "Construct a new `XrRayDirectionInit`."]
    pub fn new() -> Self {
        #[allow(unused_mut)]
        let mut ret: Self = ::wasm_bindgen::JsCast::unchecked_into(::js_sys::Object::new());
        ret
    }
    #[deprecated = "Use `set_w()` instead."]
    pub fn w(&mut self, val: f64) -> &mut Self {
        self.set_w(val);
        self
    }
    #[deprecated = "Use `set_x()` instead."]
    pub fn x(&mut self, val: f64) -> &mut Self {
        self.set_x(val);
        self
    }
    #[deprecated = "Use `set_y()` instead."]
    pub fn y(&mut self, val: f64) -> &mut Self {
        self.set_y(val);
        self
    }
    #[deprecated = "Use `set_z()` instead."]
    pub fn z(&mut self, val: f64) -> &mut Self {
        self.set_z(val);
        self
    }
}
impl Default for XrRayDirectionInit {
    fn default() -> Self {
        Self::new()
    }
}
