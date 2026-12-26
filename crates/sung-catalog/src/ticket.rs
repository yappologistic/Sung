//! What stands for a question.

use std::sync::Arc;

use parking_lot::Mutex;
use sung_net::Cancel;

use crate::helper;

/// Stands for a question. Dropping it withdraws the question: its closure is dropped without
/// being called, unless it is running at that moment.
#[derive(Debug)]
#[must_use = "dropping this withdraws the question"]
pub struct Ticket(Held);

#[derive(Debug)]
enum Held {
    /// The helper was asked.
    Helper { _ticket: helper::Ticket },
    /// The site was asked, and perhaps the helper after it.
    Site(Arc<Slot>),
}

/// A question to the site, for those that answer it.
#[derive(Debug, Default)]
pub(crate) struct Slot {
    /// On once nobody waits any more.
    pub(crate) cancel: Cancel,
    helper: Mutex<Option<helper::Ticket>>,
}

impl Slot {
    /// Goes on with the helper, unless nobody waits any more.
    pub(crate) fn hand_over(&self, ask: impl FnOnce() -> helper::Ticket) {
        // Whoever withdraws the question turns the switch before this lock is taken there.
        let mut helper = self.helper.lock();
        if !self.cancel.is_cancelled() {
            *helper = Some(ask());
        }
    }
}

impl From<helper::Ticket> for Ticket {
    fn from(ticket: helper::Ticket) -> Self {
        Self(Held::Helper { _ticket: ticket })
    }
}

impl From<Arc<Slot>> for Ticket {
    fn from(slot: Arc<Slot>) -> Self {
        Self(Held::Site(slot))
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Held::Site(slot) = &self.0 {
            slot.cancel.cancel();
            let helper = slot.helper.lock().take();
            drop(helper);
        }
    }
}
