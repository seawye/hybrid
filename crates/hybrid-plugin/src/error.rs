//! Errors of host calls and handlers.

use std::fmt;

use hybrid_abi::{Status, status};

/// Why a call failed: what the host answered, with its message when it gave one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    code: ErrorCode,
    message: Option<String>,
}

/// The kind of an [`Error`] (the ABI's status codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// A failure without a more precise code.
    Other,
    /// This server does not support it.
    Unsupported,
    /// Something named does not exist.
    NotFound,
    /// The context does not own the subject: schedule a task on its owner.
    WrongOwner,
    /// An argument is wrong.
    InvalidArgument,
    /// The plugin panicked.
    Panicked,
    /// Not possible now (before `load` finished, after the call ended).
    WrongPhase,
    /// The plugin is disabled.
    Disabled,
    /// The chunk or world is not loaded.
    NotLoaded,
    /// A documented limit was exceeded.
    Limit,
    /// Refused.
    Denied,
    /// A status code this SDK does not know.
    Unknown(Status),
}

impl ErrorCode {
    /// The code of an ABI status (not [`status::OK`]).
    pub const fn from_status(code: Status) -> ErrorCode {
        match code {
            status::ERROR => ErrorCode::Other,
            status::UNSUPPORTED => ErrorCode::Unsupported,
            status::NOT_FOUND => ErrorCode::NotFound,
            status::WRONG_OWNER => ErrorCode::WrongOwner,
            status::INVALID_ARGUMENT => ErrorCode::InvalidArgument,
            status::PANICKED => ErrorCode::Panicked,
            status::WRONG_PHASE => ErrorCode::WrongPhase,
            status::DISABLED => ErrorCode::Disabled,
            status::NOT_LOADED => ErrorCode::NotLoaded,
            status::LIMIT => ErrorCode::Limit,
            status::DENIED => ErrorCode::Denied,
            other => ErrorCode::Unknown(other),
        }
    }

    /// The ABI status of this code.
    pub const fn status(self) -> Status {
        match self {
            ErrorCode::Other => status::ERROR,
            ErrorCode::Unsupported => status::UNSUPPORTED,
            ErrorCode::NotFound => status::NOT_FOUND,
            ErrorCode::WrongOwner => status::WRONG_OWNER,
            ErrorCode::InvalidArgument => status::INVALID_ARGUMENT,
            ErrorCode::Panicked => status::PANICKED,
            ErrorCode::WrongPhase => status::WRONG_PHASE,
            ErrorCode::Disabled => status::DISABLED,
            ErrorCode::NotLoaded => status::NOT_LOADED,
            ErrorCode::Limit => status::LIMIT,
            ErrorCode::Denied => status::DENIED,
            ErrorCode::Unknown(code) => code,
        }
    }
}

impl Error {
    /// An error with a message.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Error {
        Error {
            code,
            message: Some(message.into()),
        }
    }

    /// An error of a plugin, e.g. a missing config value.
    pub fn msg(message: impl Into<String>) -> Error {
        Error::new(ErrorCode::Other, message)
    }

    /// The error of a failed host call: its status and the host's message (`last_error`).
    pub(crate) fn from_host(code: Status) -> Error {
        Error {
            code: ErrorCode::from_status(code),
            message: crate::raw::last_error(),
        }
    }

    /// Its code.
    pub fn code(&self) -> ErrorCode {
        self.code
    }

    /// Its message, when there is one.
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// The ABI status of the error.
    pub fn status(&self) -> Status {
        self.code.status()
    }
}

impl From<ErrorCode> for Error {
    fn from(code: ErrorCode) -> Error {
        Error {
            code,
            message: None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.message {
            Some(message) => write!(f, "{message} ({:?})", self.code),
            None => write!(f, "{:?}", self.code),
        }
    }
}

impl std::error::Error for Error {}

/// The result of host calls and handlers.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Turns an ABI status into a result.
pub(crate) fn check(code: Status) -> Result<()> {
    if code == status::OK {
        Ok(())
    } else {
        Err(Error::from_host(code))
    }
}
