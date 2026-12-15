//! What went wrong before a session existed.
//!
//! The core's `wxr::Error` is what leaves this crate; this one is the richer shape used while a runtime is
//! being connected, where the difference between "the loader has no runtime" and "the runtime refused this"
//! is worth keeping until the conversion at the boundary.

/// What went wrong before a session existed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The loader or runtime refused an operation it was asked to perform.
    #[error("the OpenXR runtime could not {action}: {message}")]
    Runtime {
        /// The operation that failed, in terms the caller can act on.
        action: String,
        /// The runtime's own error text.
        message: String,
    },
    /// The runtime or system does not offer the requested capability.
    #[error("{0}")]
    Unsupported(String),
}

impl Error {
    pub(crate) fn runtime(action: &str, error: impl std::fmt::Debug) -> Self {
        Self::Runtime {
            action: action.to_string(),
            message: format!("{error:?}"),
        }
    }
}

impl From<Error> for wxr::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Runtime { action, message } => {
                wxr::Error::Unavailable(format!("{action}: {message}").into())
            }
            Error::Unsupported(what) => wxr::Error::Rejected(what.into()),
        }
    }
}
