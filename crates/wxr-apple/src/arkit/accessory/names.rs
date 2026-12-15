//! Which of an accessory's named locations this backend has a use for - the strings ARKit reports.
//!
//! A pad labels an aim, a grip and a grip surface; a stylus labels only an aim. The names are a property of
//! the accessory and not of a frame, so the ones the core has poses for are read once into [`Named`] while
//! the accessory is in the load completion, and a frame then does no string comparison. The grip surface is
//! not one of the two the core has poses for: it is a surface, and neither the grip nor the aim is a plane.
//!
//! Split from the provider because the provider is the frame loop - what is tracked, predicted and read - and
//! this is a small vocabulary question with no frame in it.

use std::ffi::{CStr, c_void};
use std::ptr::NonNull;

use objc2_ar_kit::{
    ar_accessory_location_name_aim, ar_accessory_location_name_grip, ar_accessory_t, ar_strings_t,
};

/// Which of the core's two named locations an accessory has.
#[derive(Clone, Copy, Default)]
pub(super) struct Named {
    pub(super) grip: bool,
    pub(super) aim: bool,
}

impl Named {
    /// Read the names ARKit reports for an accessory, once, while it is in hand.
    ///
    /// # Safety
    ///
    /// `accessory` must be a live accessory object from the generated crate.
    pub(super) unsafe fn of(accessory: &ar_accessory_t) -> Self {
        let mut named = Self::default();
        // SAFETY: the accessory is live, the collection the copy returns is `+1` and dropped here, and the
        // callback reads only the strings ARKit hands it.
        unsafe {
            let names = ar_accessory_t::location_names(accessory);
            ar_strings_t::enumerate_strings_f(
                &names,
                std::ptr::from_mut(&mut named).cast::<c_void>(),
                note_location,
            );
        }
        named
    }
}

/// The enumerator `Named::of` hands ARKit: match a name against the two the core has poses for.
///
/// # Safety
///
/// Called by ARKit with the context `Named::of` passed, which outlives the call, and with a NUL-terminated
/// string that is live for it.
unsafe extern "C-unwind" fn note_location(
    context: *mut c_void,
    name: NonNull<std::ffi::c_char>,
) -> bool {
    // SAFETY: the context is the `Named` `of` passed, and every string below is NUL-terminated.
    unsafe {
        let named = &mut *context.cast::<Named>();
        let name = CStr::from_ptr(name.as_ptr());
        // SAFETY: the two statics are Apple's own NUL-terminated names.
        named.grip |= name == CStr::from_ptr(ar_accessory_location_name_grip.as_ptr());
        named.aim |= name == CStr::from_ptr(ar_accessory_location_name_aim.as_ptr());
    }
    // Every name is looked for; stopping early would save nothing on a collection of three strings.
    true
}
