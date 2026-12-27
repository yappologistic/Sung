//! What the window wants to know beside pages, for as long as it shows it.

use std::collections::HashSet;

use sung_model::{Command, Fact, Loadable, Question};

use crate::App;
use crate::app::Overlay;
use crate::finds::Asks;
use crate::nav::Page;
use crate::{statistics, storage};

impl App {
    /// The answers that what is on screen needs.
    fn questions(&self) -> HashSet<Question> {
        let mut wanted = HashSet::new();
        if let Some(Overlay::Details(track)) = &self.overlay {
            wanted.insert(Question::Details(track.id.clone()));
        }
        if let Some(Overlay::Rate { track, .. }) = &self.overlay {
            wanted.insert(Question::Details(track.id.clone()));
        }
        wanted.extend(self.told().map(|track| Question::Details(track.id.clone())));
        match &self.overlay {
            Some(Overlay::Tidy(tidying)) => {
                wanted.insert(Question::Untidy(tidying.id.clone()));
            }
            Some(Overlay::Versions(id)) => {
                wanted.insert(Question::Versions(id.clone()));
            }
            Some(Overlay::Finds(Asks::Others { track, .. })) => {
                wanted.insert(Question::Words(track.id.clone()));
            }
            _ => {}
        }
        if self.is_new() {
            wanted.insert(Question::Needs);
        }
        if self.wants_table() {
            wanted.insert(Question::Table);
        }
        if storage::is_shown(self) {
            wanted.insert(Question::Storage);
        }
        if *self.nav.page() == Page::Statistics {
            wanted.insert(Question::Calendar);
            wanted.insert(Question::Statistics(self.listening.span()));
        }
        wanted
    }

    /// Asks for what came on screen, and gives up what left it.
    pub(crate) fn ask_questions(&mut self) {
        let wanted = self.questions();
        if wanted == self.questioned {
            return;
        }
        for gone in self.questioned.difference(&wanted) {
            self.engine.send(Command::Unask(gone.clone()));
        }
        for new in wanted.difference(&self.questioned) {
            self.engine.send(Command::Ask(new.clone()));
        }
        self.questioned = wanted;
        // What stands there until the answer is here, so that a page does not go blank.
        statistics::keep(self);
    }

    /// An answer, if it is there.
    pub(crate) fn fact(&self, question: &Question) -> Option<&Fact> {
        match self.now.fact(question) {
            Some(Loadable::Ready(fact)) => Some(fact),
            _ => None,
        }
    }
}
