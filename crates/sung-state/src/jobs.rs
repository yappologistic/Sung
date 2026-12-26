//! Threads for work that waits: downloads and requests for lyrics.

use std::io;
use std::thread::JoinHandle;

/// The threads that have not been joined yet. Whoever starts work keeps a
/// [`CancelOnDrop`](sung_net::CancelOnDrop) for it; cancelled work ends within a tenth of a second,
/// which bounds how many there are. Dropping this waits
/// for all of them, so whatever cancels them has to be dropped first.
#[derive(Debug, Default)]
pub(crate) struct Jobs(Vec<JoinHandle<()>>);

impl Jobs {
    /// Runs `work` on a thread of its own.
    pub(crate) fn start(&mut self, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
        for done in self.0.extract_if(.., |job| job.is_finished()) {
            // A panic there was already reported by the panic hook.
            let _ = done.join();
        }
        self.0
            .push(std::thread::Builder::new().name("job".into()).spawn(work)?);
        Ok(())
    }
}

impl Drop for Jobs {
    fn drop(&mut self) {
        for job in self.0.drain(..) {
            let _ = job.join();
        }
    }
}
