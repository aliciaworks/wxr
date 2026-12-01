//! The runtime's own complaints, forwarded to `log` - `XR_EXT_debug_utils`'s messenger.
//!
//! A runtime that is misused usually says so. The loader and the runtime validate calls as they are made,
//! and without a messenger the words go to the runtime's own log - a file nobody opened - while the app only
//! sees a failure later, at a call whose error code names the symptom rather than the cause. This module
//! installs one messenger at startup and turns every message into a `log` record at the matching level, so a
//! validation error is read where it was made.
//!
//! The messenger belongs to the instance, not to a session, and it is installed before the instance is used
//! for anything else: the first calls are exactly the ones a runtime explains best. It is destroyed by its
//! `Drop` while the instance it was made for is still alive, which is why the instance is cloned into it
//! rather than borrowed.
//!
//! **What is not here:** the rest of the extension. `xrSubmitDebugUtilsMessageEXT` lets an app send its own
//! message, which is a debugging aid with no caller here; object names and labels describe a Vulkan object
//! graph this crate does not keep. The messenger is the half that pays for itself.
//!
//! The callback returns `XR_FALSE` - "not consumed" - so the runtime still prints the message through its own
//! path. A logger may not be installed, and hiding the runtime's only copy of a validation error behind a
//! forward to nothing is worse than a duplicate.

use std::ffi::{CStr, c_void};

use openxr as xr;
use openxr_sys::Handle as _;

/// A live debug messenger, destroyed when this is dropped.
pub(crate) struct DebugUtils {
    /// A clone of the instance the messenger belongs to. The table that destroys it lives on that instance,
    /// so the instance has to outlive the messenger - holding it here is what makes that true.
    instance: xr::Instance,
    messenger: openxr_sys::DebugUtilsMessengerEXT,
}

/// Install the messenger, or answer `None` when the runtime has no `XR_EXT_debug_utils`.
///
/// A runtime that lists the extension but refuses the messenger is a runtime with one fewer diagnostic and
/// not a failure to connect: the log line says which, and the session is made either way.
pub(crate) fn install(instance: &xr::Instance) -> Option<DebugUtils> {
    let table = instance.exts().ext_debug_utils.as_ref()?;
    let info = openxr_sys::DebugUtilsMessengerCreateInfoEXT {
        ty: openxr_sys::DebugUtilsMessengerCreateInfoEXT::TYPE,
        next: std::ptr::null(),
        // Every severity and every type: a filter here is a message the app asked not to see, and the logger
        // already decides what it prints.
        message_severities: openxr_sys::DebugUtilsMessageSeverityFlagsEXT::VERBOSE
            | openxr_sys::DebugUtilsMessageSeverityFlagsEXT::INFO
            | openxr_sys::DebugUtilsMessageSeverityFlagsEXT::WARNING
            | openxr_sys::DebugUtilsMessageSeverityFlagsEXT::ERROR,
        message_types: openxr_sys::DebugUtilsMessageTypeFlagsEXT::GENERAL
            | openxr_sys::DebugUtilsMessageTypeFlagsEXT::VALIDATION
            | openxr_sys::DebugUtilsMessageTypeFlagsEXT::PERFORMANCE
            | openxr_sys::DebugUtilsMessageTypeFlagsEXT::CONFORMANCE,
        user_callback: Some(callback),
        user_data: std::ptr::null_mut(),
    };
    let mut messenger = openxr_sys::DebugUtilsMessengerEXT::NULL;
    // SAFETY: the instance is live, `info` is a fully built input structure that outlives the call, and
    // `messenger` is a live out-parameter for exactly one handle.
    let result =
        unsafe { (table.create_debug_utils_messenger)(instance.as_raw(), &info, &mut messenger) };
    if result != openxr_sys::Result::SUCCESS {
        log::debug!("wxr-openxr: no debug messenger: {result:?}");
        return None;
    }
    Some(DebugUtils {
        instance: instance.clone(),
        messenger,
    })
}

impl Drop for DebugUtils {
    fn drop(&mut self) {
        // The clone above keeps the instance - and so the table - alive, which is the invariant that makes
        // this call safe. A messenger is destroyed exactly once, here.
        let Some(table) = self.instance.exts().ext_debug_utils.as_ref() else {
            return;
        };
        // SAFETY: the handle came from this table's create call for this instance and is not used again.
        unsafe { (table.destroy_debug_utils_messenger)(self.messenger) };
    }
}

/// One runtime message, at the level its severity names.
///
/// # Safety
///
/// The runtime calls this on the thread that made the call being validated, with a live callback-data
/// structure whose strings are valid for the length of the call - which is the contract of
/// `XrDebugUtilsMessengerCallbackEXT`.
unsafe extern "system" fn callback(
    severity: openxr_sys::DebugUtilsMessageSeverityFlagsEXT,
    types: openxr_sys::DebugUtilsMessageTypeFlagsEXT,
    data: *const openxr_sys::DebugUtilsMessengerCallbackDataEXT,
    _user_data: *mut c_void,
) -> openxr_sys::Bool32 {
    use openxr_sys::DebugUtilsMessageSeverityFlagsEXT as Severity;

    // SAFETY: the caller guarantees a live structure for the duration of this call.
    let Some(data) = (unsafe { data.as_ref() }) else {
        log::debug!("wxr-openxr: the runtime sent a message with no data");
        return false.into();
    };
    // SAFETY: the three pointers are NUL-terminated strings owned by the runtime, read only while the call
    // is in progress.
    let (id, function, message) = unsafe {
        (
            text(data.message_id),
            text(data.function_name),
            text(data.message),
        )
    };
    let function = if function.is_empty() {
        "?"
    } else {
        function.as_str()
    };
    let id = if id.is_empty() { "?" } else { id.as_str() };
    let record = format_args!("{function} [{id}] {types:?}: {message}");
    if severity.contains(Severity::ERROR) {
        log::error!("wxr-openxr: {record}");
    } else if severity.contains(Severity::WARNING) {
        log::warn!("wxr-openxr: {record}");
    } else if severity.contains(Severity::INFO) {
        log::info!("wxr-openxr: {record}");
    } else {
        log::debug!("wxr-openxr: {record}");
    }
    // Not consumed: the runtime's own output still gets the message when no logger is listening.
    false.into()
}

/// A runtime string, or the empty string when the runtime left the pointer null.
///
/// # Safety
///
/// `text` must be null or point at a NUL-terminated string that stays alive for the length of the call.
unsafe fn text(text: *const std::ffi::c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller guarantees a NUL-terminated string, which is what `CStr::from_ptr` requires.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}
