//! The way back to the platform under a session, which is the core's `as_hal`.
//!
//! The core says exactly what WebXR says and nothing else, so anything only one platform has is not in
//! [`Session`](super::Session), and a program that needs OpenXR's own eight session states, or WebXR's
//! `XRGPUBinding`, or a `cp_drawable`, needs a way back to the type that has them. [`Downcast`] is that way,
//! and it is a trait of its own because a downcast is not something a session *says*: it is what `Any` already
//! does, written once for everything, and a method every backend would copy is not vocabulary. What comes back
//! is *not* this API - `None` means "a different backend" - so reach for [`Session::visibility`] first and
//! through here only for what the core has decided it will not say. `examples/escape_hatch.rs` is that,
//! against the mock, in a program that runs.
//!
//! It is the one thing here that wants a sized session, and the reason is the language's rather than the
//! core's: a generic method is not in a trait object's table. An erased session is a session of one platform
//! anyway - [`Session::Image`](super::Session::Image) and [`Session::EnvironmentDepth`] already name its
//! types - so a program holding one knows which backend it has, and every question it can ask without that is
//! one [`Session`](super::Session) answers on the object itself. [`should_render`](super::should_render) is
//! the other half: a question any session can answer, and it takes one unsized.

use std::any::Any;

/// The escape hatch: a session asked for the type it really is.
///
/// Blanket-implemented for everything, because a downcast is not something a backend writes.
/// [`Session`](super::Session) requires it, so every session can be asked - see the module docs for what that
/// costs an erased one.
pub trait Downcast: Any {
    /// The backend's own session, when a program needs the platform the core deliberately does not speak -
    /// the core's `as_hal`. `None` is a different backend, and a program that reaches for this has already
    /// decided the core's own answer is not enough.
    fn as_backend<T: 'static>(&self) -> Option<&T>
    where
        Self: Sized,
    {
        (self as &dyn Any).downcast_ref()
    }

    /// The same, mutably, for the part of a platform a program sets rather than reads.
    fn as_backend_mut<T: 'static>(&mut self) -> Option<&mut T>
    where
        Self: Sized,
    {
        (self as &mut dyn Any).downcast_mut()
    }
}

impl<T: Any> Downcast for T {}
