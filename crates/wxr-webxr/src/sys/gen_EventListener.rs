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
    #[wasm_bindgen(extends = "::js_sys::Object", js_name = "EventListener")]
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[doc = "The `EventListener` dictionary."]
    pub type EventListener;
    #[doc = "Get the `handleEvent` field of this object."]
    #[wasm_bindgen(method, getter = "handleEvent")]
    pub fn get_handle_event(this: &EventListener) -> Option<::js_sys::Function>;
    #[doc = "Change the `handleEvent` field of this object."]
    #[wasm_bindgen(method, setter = "handleEvent")]
    pub fn set_handle_event(this: &EventListener, val: &::js_sys::Function);
}
impl EventListener {
    #[doc = "Construct a new `EventListener`."]
    pub fn new() -> Self {
        #[allow(unused_mut)]
        let mut ret: Self = ::wasm_bindgen::JsCast::unchecked_into(::js_sys::Object::new());
        ret
    }
    #[deprecated = "Use `set_handle_event()` instead."]
    pub fn handle_event(&mut self, val: &::js_sys::Function) -> &mut Self {
        self.set_handle_event(val);
        self
    }
}
impl Default for EventListener {
    fn default() -> Self {
        Self::new()
    }
}
