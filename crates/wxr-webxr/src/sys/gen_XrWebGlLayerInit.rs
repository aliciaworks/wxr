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
    #[wasm_bindgen(extends = "::js_sys::Object", js_name = "XRWebGLLayerInit")]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `XrWebGlLayerInit` dictionary."]
    pub type XrWebGlLayerInit;
    #[doc = "Get the `alpha` field of this object."]
    #[wasm_bindgen(method, getter = "alpha")]
    pub fn get_alpha(this: &XrWebGlLayerInit) -> Option<bool>;
    #[doc = "Change the `alpha` field of this object."]
    #[wasm_bindgen(method, setter = "alpha")]
    pub fn set_alpha(this: &XrWebGlLayerInit, val: bool);
    #[doc = "Get the `antialias` field of this object."]
    #[wasm_bindgen(method, getter = "antialias")]
    pub fn get_antialias(this: &XrWebGlLayerInit) -> Option<bool>;
    #[doc = "Change the `antialias` field of this object."]
    #[wasm_bindgen(method, setter = "antialias")]
    pub fn set_antialias(this: &XrWebGlLayerInit, val: bool);
    #[doc = "Get the `depth` field of this object."]
    #[wasm_bindgen(method, getter = "depth")]
    pub fn get_depth(this: &XrWebGlLayerInit) -> Option<bool>;
    #[doc = "Change the `depth` field of this object."]
    #[wasm_bindgen(method, setter = "depth")]
    pub fn set_depth(this: &XrWebGlLayerInit, val: bool);
    #[doc = "Get the `framebufferScaleFactor` field of this object."]
    #[wasm_bindgen(method, getter = "framebufferScaleFactor")]
    pub fn get_framebuffer_scale_factor(this: &XrWebGlLayerInit) -> Option<f64>;
    #[doc = "Change the `framebufferScaleFactor` field of this object."]
    #[wasm_bindgen(method, setter = "framebufferScaleFactor")]
    pub fn set_framebuffer_scale_factor(this: &XrWebGlLayerInit, val: f64);
    #[doc = "Get the `ignoreDepthValues` field of this object."]
    #[wasm_bindgen(method, getter = "ignoreDepthValues")]
    pub fn get_ignore_depth_values(this: &XrWebGlLayerInit) -> Option<bool>;
    #[doc = "Change the `ignoreDepthValues` field of this object."]
    #[wasm_bindgen(method, setter = "ignoreDepthValues")]
    pub fn set_ignore_depth_values(this: &XrWebGlLayerInit, val: bool);
    #[doc = "Get the `stencil` field of this object."]
    #[wasm_bindgen(method, getter = "stencil")]
    pub fn get_stencil(this: &XrWebGlLayerInit) -> Option<bool>;
    #[doc = "Change the `stencil` field of this object."]
    #[wasm_bindgen(method, setter = "stencil")]
    pub fn set_stencil(this: &XrWebGlLayerInit, val: bool);
}
impl XrWebGlLayerInit {
    #[doc = "Construct a new `XrWebGlLayerInit`."]
    pub fn new() -> Self {
        #[allow(unused_mut)]
        let mut ret: Self = ::wasm_bindgen::JsCast::unchecked_into(::js_sys::Object::new());
        ret
    }
    #[deprecated = "Use `set_alpha()` instead."]
    pub fn alpha(&mut self, val: bool) -> &mut Self {
        self.set_alpha(val);
        self
    }
    #[deprecated = "Use `set_antialias()` instead."]
    pub fn antialias(&mut self, val: bool) -> &mut Self {
        self.set_antialias(val);
        self
    }
    #[deprecated = "Use `set_depth()` instead."]
    pub fn depth(&mut self, val: bool) -> &mut Self {
        self.set_depth(val);
        self
    }
    #[deprecated = "Use `set_framebuffer_scale_factor()` instead."]
    pub fn framebuffer_scale_factor(&mut self, val: f64) -> &mut Self {
        self.set_framebuffer_scale_factor(val);
        self
    }
    #[deprecated = "Use `set_ignore_depth_values()` instead."]
    pub fn ignore_depth_values(&mut self, val: bool) -> &mut Self {
        self.set_ignore_depth_values(val);
        self
    }
    #[deprecated = "Use `set_stencil()` instead."]
    pub fn stencil(&mut self, val: bool) -> &mut Self {
        self.set_stencil(val);
        self
    }
}
impl Default for XrWebGlLayerInit {
    fn default() -> Self {
        Self::new()
    }
}
