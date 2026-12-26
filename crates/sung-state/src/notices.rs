//! Short messages for the person.

use std::collections::VecDeque;
use std::sync::Arc;

use sung_model::{Notice, NoticeKind, Offer};

/// More than this nobody reads; the oldest goes.
const MOST: usize = 4;

#[derive(Debug, Default)]
pub(crate) struct Notices {
    waiting: VecDeque<Notice>,
    last: u64,
}

impl Notices {
    /// Adds a message and returns its id. The same text again replaces the one that is waiting,
    /// so that a fault that repeats does not fill the screen.
    pub(crate) fn say(&mut self, kind: NoticeKind, text: impl Into<Arc<str>>) -> u64 {
        self.offer(kind, text, None)
    }

    /// The same with a button for something else to do about it.
    pub(crate) fn offer(
        &mut self,
        kind: NoticeKind,
        text: impl Into<Arc<str>>,
        offer: Option<Offer>,
    ) -> u64 {
        let text = text.into();
        self.waiting.retain(|notice| notice.text != text);
        self.last += 1;
        self.waiting.push_back(Notice {
            id: self.last,
            text,
            kind,
            offer,
        });
        if self.waiting.len() > MOST {
            self.waiting.pop_front();
        }
        self.last
    }

    pub(crate) fn dismiss(&mut self, id: u64) {
        self.waiting.retain(|notice| notice.id != id);
    }

    pub(crate) fn view(&self) -> Arc<[Notice]> {
        self.waiting.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_and_old_messages_make_room() {
        let mut notices = Notices::default();
        for number in 0..10 {
            notices.say(NoticeKind::Problem, format!("{number}"));
            notices.say(NoticeKind::Problem, "again");
        }
        let texts: Vec<_> = notices
            .view()
            .iter()
            .map(|notice| notice.text.clone())
            .collect();
        assert_eq!(
            texts.iter().map(|text| &**text).collect::<Vec<_>>(),
            ["7", "8", "9", "again"]
        );
        notices.dismiss(notices.last);
        assert_eq!(notices.view().len(), 3);
    }
}
