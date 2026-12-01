//! The names an app gives its own work, which is `XR_EXT_debug_utils`'s label regions.
//!
//! The messenger in `crate::debug` turns the runtime's complaints into log records, and a complaint about
//! a call the app made is still a complaint about an anonymous call. This is the other half:
//! `begin_debug_label` opens a named region, `end_debug_label` closes it, and a validation message or a
//! trace the runtime emits between them can say which part of the app it came from. `insert_debug_label`
//! is a single point in time, for work too short to be a region.
//!
//! The names are the app's, not this crate's: a label is a string a profiler or a validation layer
//! prints, and the only rule the specification adds is that regions nest, so they close in the order they
//! were opened. This module keeps no stack; an unbalanced region is the runtime's to report, which is
//! exactly the kind of message the messenger is there to show.
//!
//! **What is not here:** object names. Naming a Vulkan object needs the object graph, and this crate hands
//! the app its images rather than keeping one - an app with a `VkImage` that wants it named has the Vulkan
//! debug-utils extension the image came with. The session's own regions are the half that has no other home.

use super::*;

impl OpenXrSession {
    /// Open a named region of the app's work, which is `xrSessionBeginDebugUtilsLabelRegionEXT`.
    ///
    /// A region is a name the runtime attaches to everything it reports until the matching
    /// [`OpenXrSession::end_debug_label`]: a validation error about a draw inside it, a trace span, a
    /// profiler's row. Regions nest, so they close in reverse order; this session does not police that,
    /// because an unclosed region is the runtime's to complain about and the complaint names it.
    ///
    /// `Unsupported` when the instance was not made with `XR_EXT_debug_utils`.
    pub fn begin_debug_label(&self, label: &str) -> Result<(), wxr::Error> {
        self.debug_label(label, Kind::Begin)
    }

    /// Close the innermost region, which is `xrSessionEndDebugUtilsLabelRegionEXT`.
    ///
    /// A call with no region open is the runtime's to reject rather than this session's to count, for
    /// the reason [`OpenXrSession::begin_debug_label`] gives.
    pub fn end_debug_label(&self) -> Result<(), wxr::Error> {
        let table = self.debug_table()?;
        // SAFETY: the session is live for this borrow, and the call takes no structure.
        let result = unsafe { (table.session_end_debug_utils_label_region)(self.session.as_raw()) };
        ok(result, "close a debug label")
    }

    /// Name a single point in time, which is `xrSessionInsertDebugUtilsLabelEXT`.
    ///
    /// The label is not a region: nothing is opened and nothing needs closing, and a runtime shows it
    /// where it appeared in a trace. A region is the right tool for anything with a duration; this is for
    /// the one call between two regions that is worth finding on its own.
    pub fn insert_debug_label(&self, label: &str) -> Result<(), wxr::Error> {
        self.debug_label(label, Kind::Insert)
    }

    /// The extension's table, or `Unsupported` when the instance was not made with it.
    fn debug_table(&self) -> Result<&xr::raw::DebugUtilsEXT, wxr::Error> {
        self.instance
            .exts()
            .ext_debug_utils
            .as_ref()
            .ok_or_else(|| wxr::Error::Unsupported("debug labels".into()))
    }

    /// One label, on one of the two calls that take one.
    fn debug_label(&self, label: &str, kind: Kind) -> Result<(), wxr::Error> {
        let table = self.debug_table()?;
        // The runtime reads a C string, and a label with an interior NUL is not one - the caller gave
        // something that cannot be said rather than the runtime refusing it.
        let name = std::ffi::CString::new(label)
            .map_err(|_| wxr::Error::Rejected("a debug label containing a NUL".into()))?;
        let info = openxr_sys::DebugUtilsLabelEXT {
            ty: openxr_sys::DebugUtilsLabelEXT::TYPE,
            next: std::ptr::null(),
            label_name: name.as_ptr(),
        };
        // SAFETY: the session is live for this borrow, `name` outlives the call, and `info` is a fully
        // built input structure pointing at it.
        let result = unsafe {
            match kind {
                Kind::Begin => {
                    (table.session_begin_debug_utils_label_region)(self.session.as_raw(), &info)
                }
                Kind::Insert => {
                    (table.session_insert_debug_utils_label)(self.session.as_raw(), &info)
                }
            }
        };
        ok(result, "label a piece of work")
    }
}

/// Which of the two calls that take a label this is.
#[derive(Clone, Copy)]
enum Kind {
    Begin,
    Insert,
}

/// Turn the runtime's answer into the core's, with the error text a call that the runtime refused gets.
fn ok(result: openxr_sys::Result, what: &str) -> Result<(), wxr::Error> {
    if result == openxr_sys::Result::SUCCESS {
        return Ok(());
    }
    Err(wxr::Error::Rejected(
        format!("could not {what}: {result:?}").into(),
    ))
}
