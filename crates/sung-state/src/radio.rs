//! Songs that follow by themselves when the queue ends.

use std::sync::Arc;
use std::sync::mpsc::Sender;

use sung_catalog::{Catalog, Ticket};
use sung_model::{Queue, Source, Track, TrackId};

use crate::core::Message;

/// Songs, or why there are none.
pub(crate) type Answer = Result<Vec<Arc<Track>>, sung_catalog::Error>;

/// Asks for songs like the last one.
#[derive(Debug)]
pub(crate) struct Radio {
    catalog: Arc<Catalog>,
    inbox: Sender<Message>,
    /// The song asked about last. It is not asked about again, so that an answer without
    /// anything new is not asked for forever.
    seed: Option<TrackId>,
    number: u64,
    ticket: Option<Ticket>,
    /// The person asked for it by name, whatever the settings say.
    by_name: bool,
}

impl Radio {
    pub(crate) fn new(catalog: Arc<Catalog>, inbox: Sender<Message>) -> Self {
        Self {
            catalog,
            inbox,
            seed: None,
            number: 0,
            ticket: None,
            by_name: false,
        }
    }

    /// Whether an answer is on its way.
    pub(crate) fn is_coming(&self) -> bool {
        self.ticket.is_some()
    }

    /// Whether the person asked for it by name.
    pub(crate) fn is_by_name(&self) -> bool {
        self.by_name
    }

    /// Asks for songs like the last one, because the person asked for just that.
    pub(crate) fn ask_by_name(&mut self, queue: &Queue) {
        self.cancel();
        self.ask(queue);
        self.by_name = self.is_coming();
    }

    /// Asks for songs like the last one in the queue that the catalogue knows.
    pub(crate) fn ask(&mut self, queue: &Queue) {
        let known = |track: &&Arc<Track>| track.source == Source::YouTube;
        let last = queue.items.iter().rev().map(|item| &item.track).find(known);
        let Some(last) = last.filter(|track| self.seed.as_ref() != Some(&track.id)) else {
            return;
        };
        self.seed = Some(last.id.clone());
        self.number += 1;
        let (inbox, number) = (self.inbox.clone(), self.number);
        self.ticket = Some(self.catalog.radio(&last.remote, move |answer| {
            let _ = inbox.send(Message::Radio(number, answer));
        }));
    }

    /// Withdraws the question. The same song may be asked about again.
    pub(crate) fn cancel(&mut self) {
        self.ticket = None;
        self.seed = None;
        self.by_name = false;
    }

    /// Takes an answer, and whether it was asked for by name. `None` if it is an old one.
    pub(crate) fn arrived(&mut self, number: u64, answer: Answer) -> Option<(Answer, bool)> {
        if number != self.number {
            return None;
        }
        drop(self.ticket.take()?);
        Some((answer, std::mem::take(&mut self.by_name)))
    }
}
