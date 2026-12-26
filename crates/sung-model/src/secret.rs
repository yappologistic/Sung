//! A word that must not be seen.

use std::fmt;
use std::sync::Arc;

/// A token or a password on its way to the engine. It prints as dots, so a log or an error that
/// holds a command does not hold the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Arc<str>);

impl Secret {
    /// Wraps what the person typed, without the space a paste brings along.
    pub fn new(text: &str) -> Self {
        Self(text.trim().into())
    }

    /// The word itself, for the one place that sends or stores it.
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}
