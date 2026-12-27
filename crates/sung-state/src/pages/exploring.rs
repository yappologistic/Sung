//! What there is to discover: kept from one start to the next, so that its page opens at once.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use sung_catalog::Ticket;
use sung_model::{Explore, Explored, Loadable, PageBody, PageRequest};
use sung_store::{SavedExplored, Store};

use super::{Entry, Found, Pages, reply_with};

/// What is new changes over days. An older page is shown, and fetched again behind it.
pub(super) const AGE: Duration = Duration::from_hours(6);

/// The new things of a month ago are old, and are not shown again.
const LASTS: Duration = Duration::from_hours(30 * 24);

/// How long ago that was, by a clock that may have been set since. `None` for a moment that no
/// clock knows.
fn age(at: u64) -> Option<Duration> {
    let at = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(at))?;
    Some(at.elapsed().unwrap_or_default())
}

impl Pages {
    pub(super) fn ask_explore(&self, number: u64, what: Explore) -> Ticket {
        let inbox = self.inbox.clone();
        self.catalog
            .explore(what, reply_with(inbox, number, PageBody::Explored))
    }

    /// Puts the page from the last time there, if there is one and it was not fetched since.
    pub(super) fn revive(&mut self, request: &PageRequest, store: &Store) {
        let PageRequest::Explore(what) = request else {
            return;
        };
        if self.entries.contains_key(request) {
            return;
        }
        let kept = self
            .explored
            // Without it the page is fetched, and there is nothing a person could do about it.
            .get_or_insert_with(|| store.explored().unwrap_or_default());
        let (at, body) = match (what, &kept.front, &kept.charts) {
            (Explore::Front, Some((at, front)), _) => (*at, Explored::Front(Arc::clone(front))),
            (Explore::Charts(country), _, Some((at, of, charts))) if country == of => {
                (*at, Explored::Charts(Arc::clone(charts)))
            }
            _ => return,
        };
        let Some(age) = age(at).filter(|age| *age < LASTS) else {
            return;
        };
        let entry = Entry {
            page: Arc::new(Loadable::Ready(PageBody::Explored(body))),
            open: true,
            asked: None,
            arrived: Instant::now().checked_sub(age),
            next: None,
            goes_on: false,
            grows: false,
            stuck: None,
        };
        self.entries.insert(request.clone(), entry);
    }

    /// Everything to keep of what there is to discover, if the answer to question `number` is a
    /// part of that and whole.
    pub(crate) fn kept_explored(&mut self, number: u64, found: &Found) -> Option<&SavedExplored> {
        let PageBody::Explored(body) = &found.body else {
            return None;
        };
        if !found.is_last {
            return None;
        }
        let asked = |entry: &Entry| {
            entry
                .asked
                .as_ref()
                .is_some_and(|(asked, _)| *asked == number)
        };
        let (request, _) = self.entries.iter().find(|(_, entry)| asked(entry))?;
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let now = now.ok()?.as_secs();
        let kept = self.explored.get_or_insert_default();
        match (request, body) {
            (PageRequest::Explore(Explore::Front), Explored::Front(front)) => {
                kept.front = Some((now, Arc::clone(front)));
            }
            (PageRequest::Explore(Explore::Charts(of)), Explored::Charts(charts)) => {
                kept.charts = Some((now, Arc::clone(of), Arc::clone(charts)));
            }
            _ => return None,
        }
        Some(kept)
    }
}
