//! Why the catalogue has no answer.

use sung_language::tr;
use sung_model::Problem;

/// Why the catalogue has no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Python or one of its modules is not installed. Its name.
    #[error("{}", tr!("{program} is not installed", program = .0))]
    Missing(String),
    /// No connection, or no answer in time.
    #[error("{}", tr!("no connection to the catalogue"))]
    Offline,
    /// The catalogue wants a login.
    #[error("{}", tr!("the catalogue wants a login"))]
    SignIn,
    /// It is gone, private or blocked here.
    #[error("{}", tr!("not available"))]
    Unavailable,
    /// It may be heard in other countries.
    #[error("{}", tr!("not available in your country"))]
    Region,
    /// The catalogue answers, but with a no: too much was asked of it from here.
    #[error("{}", tr!("YouTube refuses for now. Try again later"))]
    Busy,
    /// The library, which has this name, does not understand the catalogue. That changes every few
    /// weeks, and so does the library.
    #[error("{}", tr!("{program} does not understand the catalogue. A newer version of it may help", program = .0))]
    Old(String),
    /// Anything else, in the words of what failed.
    #[error("{0}")]
    Other(String),
}

impl From<Error> for Problem {
    fn from(error: Error) -> Self {
        match error {
            Error::Missing(name) => Self::Missing(name.into()),
            Error::Offline => Self::Offline,
            Error::SignIn => Self::SignIn,
            Error::Unavailable => Self::Unavailable,
            Error::Old(name) => Self::Old(name.into()),
            Error::Region | Error::Busy => Self::Other(error.to_string().into()),
            Error::Other(text) => Self::Other(text.into()),
        }
    }
}
