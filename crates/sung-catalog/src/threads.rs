//! Threads that end with their owner.

use std::fmt;
use std::io;
use std::thread::JoinHandle;

use parking_lot::Mutex;
use sung_net::Cancel;

/// Threads that wait for the network, each with the switch that ends its waits. Dropping this turns
/// all of them on and waits, which takes a tenth of a second at most.
#[derive(Default)]
pub(crate) struct Threads(Mutex<Vec<(Cancel, JoinHandle<()>)>>);

impl fmt::Debug for Threads {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Threads").finish_non_exhaustive()
    }
}

impl Threads {
    /// Runs `work` on a thread of its own. If there cannot be one, `work` is dropped.
    pub(crate) fn start(
        &self,
        name: &str,
        cancel: Cancel,
        work: impl FnOnce() + Send + 'static,
    ) -> io::Result<()> {
        let mut threads = self.0.lock();
        let thread = std::thread::Builder::new().name(name.into());
        threads.push((cancel, thread.spawn(work)?));
        Ok(())
    }

    /// How many there are that have not ended.
    pub(crate) fn running(&self) -> usize {
        let mut threads = self.0.lock();
        for (_, over) in threads.extract_if(.., |(_, thread)| thread.is_finished()) {
            // A panic there was already reported by the panic hook.
            let _ = over.join();
        }
        threads.len()
    }
}

impl Drop for Threads {
    fn drop(&mut self) {
        let threads = self.0.get_mut();
        for (cancel, _) in &*threads {
            cancel.cancel();
        }
        for (_, thread) in threads.drain(..) {
            let _ = thread.join();
        }
    }
}
