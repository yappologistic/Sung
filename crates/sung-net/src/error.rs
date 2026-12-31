//! What can go wrong on the way to a server and back.

use std::time::Duration;

use sung_language::tr;

use crate::Cancel;

/// Why a request did not work.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The caller ended it.
    #[error("cancelled")]
    Cancelled,
    /// No connection, or it broke, or nothing came for too long.
    #[error("{}", tr!("no connection: {error}", error = .0))]
    Offline(String),
    /// The server answered with a failure.
    #[error("{}", tr!("the server answered {code}", code))]
    Status {
        /// The HTTP status.
        code: u16,
        /// How long the server asked to be left alone, when it said so in seconds.
        retry_after: Option<Duration>,
    },
    /// More arrived, or was announced, than the caller allows.
    #[error("{}", tr!("the answer is larger than {count} bytes", count = .0))]
    TooLarge(u64),
    /// The address or a header cannot be sent.
    #[error("{}", tr!("not a usable request: {error}", error = .0))]
    Invalid(String),
    /// The answer breaks HTTP's rules, or the file changed between two ranges.
    #[error("{}", tr!("unexpected answer: {error}", error = .0))]
    Protocol(String),
    /// Writing the download failed.
    #[error("{}", tr!("could not write the download: {error}", error = .0))]
    File(#[from] std::io::Error),
}

impl Error {
    /// Whether trying again soon may work.
    pub fn is_temporary(&self) -> bool {
        match self {
            Self::Offline(_) => true,
            Self::Status { code, .. } => matches!(code, 408 | 429 | 500 | 502 | 503 | 504),
            _ => false,
        }
    }

    /// Whether a signed address has run out, so that a new one is needed.
    pub fn is_expired(&self) -> bool {
        matches!(
            self,
            Self::Status {
                code: 401 | 403 | 404 | 410,
                ..
            }
        )
    }

    pub(crate) fn from_ureq(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self::Status {
                code,
                retry_after: None,
            },
            // It would quote the address, which may hold what lets somebody in.
            ureq::Error::BadUri(_) => Self::Invalid("the address".to_owned()),
            ureq::Error::Http(_) | ureq::Error::RequireHttpsOnly(_) => {
                Self::Invalid(error.to_string())
            }
            ureq::Error::BodyExceedsLimit(limit) => Self::TooLarge(limit),
            ureq::Error::Protocol(_)
            | ureq::Error::RedirectFailed
            | ureq::Error::TooManyRedirects
            | ureq::Error::LargeResponseHeader(..)
            | ureq::Error::Decompress(..) => Self::Protocol(error.to_string()),
            // Everything left is a connection, a name, a certificate or time running out.
            other => Self::Offline(other.to_string()),
        }
    }

    /// This error, unless the caller ended the call, which then explains it.
    pub(crate) fn unless(self, cancel: &Cancel) -> Self {
        if cancel.is_cancelled() {
            Self::Cancelled
        } else {
            self
        }
    }

    /// Reading a body reports the library's own errors wrapped as I/O errors.
    pub(crate) fn from_read(error: std::io::Error) -> Self {
        match error.downcast::<ureq::Error>() {
            Ok(inner) => Self::from_ureq(inner),
            Err(plain) => Self::Offline(plain.to_string()),
        }
    }
}
