//! A runtime, connected and then running.
//!
//! ## Reaching the platform underneath
//!
//! [`Downcast::as_backend`] is the core's answer to `wgpu`'s `as_hal`: the core says exactly what WebXR says
//! and nothing else, so anything only one platform has is not in the trait, and [`Downcast`] is the way back
//! to the type that has it. Its own docs say why that is a trait of its own, and what a session held as a
//! trait object loses.

mod api;
mod backend;
mod escape;
mod vocabulary;

pub use api::Session;
pub use backend::Backend;
pub use escape::Downcast;
pub use vocabulary::*;
