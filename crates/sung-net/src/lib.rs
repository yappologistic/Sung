//! The only place Sung opens a connection.
//!
//! [`Client::get`] fetches a small answer into memory, and [`Client::ask`] one that needs a token
//! or something sent along. [`Client::download`] fetches a large one
//! into a file, in bounded ranges, and says how far it is while it runs so that a song can start
//! before it is complete.
//!
//! Every call blocks and belongs on a background thread. Every call takes a [`Cancel`], which
//! another thread may use to end it. A call that is waiting for the network notices within a tenth
//! of a second, whether it waits for an answer, a connection or a host's address.

mod address;
mod cancel;
mod client;
mod download;
mod error;
mod patient;

pub use address::escaped;
pub use cancel::{Cancel, CancelOnDrop};
pub use client::{Arriving, Client, Limits, Method, Question, READ_TIMEOUT, Reply};
pub use download::{Download, Downloaded, Progress};
pub use error::Error;
