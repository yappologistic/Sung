//! What is typed into the search field, and which results answer it.

use std::sync::Arc;

use rune::TextEdit;
use sung_language::mark;
use sung_model::{
    Loadable, More, PageBody, PageRequest, SearchFilter, SearchResults, Snapshot, Source, Target,
};
use sung_theme::metrics;

/// How long typing has to stop before a search starts, in seconds. A search for everything online
/// has no use for it: it shows what the letters are likely to become, and knows by itself when to
/// begin with the rest.
pub(crate) const PAUSE: f64 = 0.25;

/// The kinds of result of a search.
const FILTERS: [(SearchFilter, &str); 7] = [
    (SearchFilter::All, mark!("All")),
    (SearchFilter::Songs, mark!("Songs")),
    (SearchFilter::Albums, mark!("Albums")),
    (SearchFilter::Artists, mark!("Artists")),
    (SearchFilter::Playlists, mark!("Playlists")),
    (SearchFilter::Videos, mark!("Videos")),
    (SearchFilter::Podcasts, mark!("Podcasts")),
];

/// The state of the search page.
#[derive(Debug, Default)]
pub(crate) struct Search {
    /// The field.
    pub edit: TextEdit,
    /// Which results are wanted.
    pub filter: SearchFilter,
    /// Where to search.
    pub source: Source,
    /// What was asked for last.
    asked: Option<PageRequest>,
    /// The answer on screen until the one asked for arrives.
    shown: Option<PageRequest>,
    /// What the field says, if that is an address. It is opened and not searched for.
    link: Option<Target>,
    /// The words whose matches in the person's own music are on screen.
    own: Option<Arc<str>>,
    seen: String,
    due: Option<f64>,
}

impl Search {
    /// Notices typing. Returns the time to look again, if a search is coming.
    pub(crate) fn typed(&mut self, now: f64) -> Option<f64> {
        if self.edit.text != self.seen {
            self.edit.text.clone_into(&mut self.seen);
            let is_quick = self.source == Source::YouTube && self.filter == SearchFilter::All;
            self.due = Some(if is_quick { now } else { now + PAUSE });
        }
        self.due
    }

    /// Whether the pause after typing is over.
    pub(crate) fn is_due(&self, now: f64) -> bool {
        self.due.is_some_and(|due| now >= due)
    }

    /// Asks for what the field says now. Returns whether that is something new.
    pub(crate) fn ask(&mut self) -> bool {
        self.due = None;
        self.edit.text.clone_into(&mut self.seen);
        let query = self.edit.text.trim();
        let link = Target::read(query);
        let is_new = link != self.link;
        self.link = link;
        let wanted = (!query.is_empty() && self.link.is_none())
            .then(|| self.request(Arc::from(query), self.filter));
        if wanted == self.asked {
            return is_new;
        }
        if wanted.is_none() {
            self.shown = None;
        }
        self.asked = wanted;
        true
    }

    /// The kinds of result there are where it looks. Only the online catalogue has the last two.
    pub(crate) fn filters(&self) -> &'static [(SearchFilter, &'static str)] {
        let missing = if self.source == Source::YouTube { 0 } else { 2 };
        FILTERS.get(..FILTERS.len() - missing).unwrap_or(&FILTERS)
    }

    /// Those that can be hit where there is so much room for them. In the narrowest window that is
    /// one less: podcasts, or videos while podcasts are shown.
    pub(crate) fn filters_in(&self, room: f32) -> Vec<(SearchFilter, &'static str)> {
        let mut filters = self.filters().to_vec();
        #[expect(clippy::cast_precision_loss, reason = "a handful")]
        let needed = filters.len() as f32 * metrics::TARGET;
        if needed > room {
            self.leave_one_out(&mut filters);
        }
        filters
    }

    /// Takes the last one away that is not shown.
    pub(crate) fn leave_one_out(&self, filters: &mut Vec<(SearchFilter, &'static str)>) {
        let is_shown = |(filter, _): &(SearchFilter, _)| *filter == self.filter;
        if let Some(away) = filters.iter().rposition(|one| !is_shown(one)) {
            filters.remove(away);
        }
    }

    /// Looks in another place for the same words.
    pub(crate) fn look_in(&mut self, source: Source) {
        self.source = source;
        if self
            .filters()
            .iter()
            .all(|(filter, _)| *filter != self.filter)
        {
            self.filter = SearchFilter::All;
        }
        self.ask();
    }

    /// The words to look for in the person's own music: those of a search for everything online.
    /// The other places are their own music, or have a search of their own.
    fn own_wanted(&self) -> Option<&Arc<str>> {
        match &self.asked {
            Some(PageRequest::Search {
                query,
                filter: SearchFilter::All,
            }) => Some(query),
            _ => None,
        }
    }

    /// The matches in the person's own music that are on screen.
    pub(crate) fn own(&self) -> Option<PageRequest> {
        self.own.clone().map(|query| PageRequest::Own { query })
    }

    /// What to open, if an address is typed.
    pub(crate) fn link(&self) -> Option<&Target> {
        self.link.as_ref()
    }

    /// What to ask for words, in the place that was chosen.
    pub(crate) fn request(&self, query: Arc<str>, filter: SearchFilter) -> PageRequest {
        match self.source {
            Source::YouTube => PageRequest::Search { query, filter },
            source => PageRequest::Find {
                source,
                query,
                filter,
            },
        }
    }

    /// Takes the newest answer once it is there, so that results stay on screen while more
    /// letters are typed. A page that is still filling takes the place of a whole one only if it
    /// has another best match: with the same one the letters say more about what is there already,
    /// and it would lose its lists for a moment.
    pub(crate) fn settle(&mut self, now: &Snapshot) {
        let own = self.own_wanted().cloned();
        if own != self.own {
            let there = |query: &Arc<str>| {
                now.page(&PageRequest::Own {
                    query: Arc::clone(query),
                })
                .is_some()
            };
            if own.as_ref().is_none_or(there) {
                self.own = own;
            }
        }
        if self.asked == self.shown {
            return;
        }
        let arrived = self.asked.as_ref().and_then(|asked| now.page(asked));
        let shown = self.shown.as_ref().and_then(|shown| now.page(shown));
        let waiting = match (arrived, shown) {
            (None | Some(Loadable::Loading), _) => true,
            (Some(Loadable::Ready(PageBody::Search(new))), _) if new.is_awaited() => true,
            (
                Some(Loadable::Ready(PageBody::Search(new))),
                Some(Loadable::Ready(PageBody::Search(old))),
            ) => {
                let same =
                    new.top.as_ref().map(|top| &top.id) == old.top.as_ref().map(|top| &top.id);
                new.more == More::Coming && old.more != More::Coming && same
            }
            _ => false,
        };
        if !waiting || self.shown.is_none() {
            self.shown = self.asked.clone();
        }
    }

    /// The results to show.
    pub(crate) fn shown(&self) -> Option<&PageRequest> {
        self.shown.as_ref()
    }

    /// What the letters are likely to become. Until that is known of the last one, those of the
    /// letters before it stay.
    pub(crate) fn words(&self, now: &Snapshot) -> Arc<[Arc<str>]> {
        let requests = [&self.asked, &self.shown].into_iter().flatten();
        let found = requests.filter_map(|request| match now.page(request) {
            Some(Loadable::Ready(PageBody::Search(found))) => Some(Arc::clone(&found.words)),
            _ => None,
        });
        found.take(1).next().unwrap_or_default()
    }

    /// How many results are on screen, once they are those of what was typed.
    pub(crate) fn count(&self, now: &Snapshot) -> Option<usize> {
        if self.asked != self.shown || self.own != self.own_wanted().cloned() {
            return None;
        }
        let count = |request: &PageRequest| match now.page(request) {
            // One that is still filling has no number yet.
            Some(Loadable::Ready(PageBody::Search(found))) if !is_filling(request, found) => {
                let others = [&found.albums, &found.artists, &found.playlists];
                Some(found.tracks.len() + others.iter().map(|of| of.len()).sum::<usize>())
            }
            _ => None,
        };
        let own = self.own().as_ref().and_then(count).unwrap_or_default();
        Some(count(self.shown.as_ref()?)? + own)
    }

    /// The pages this keeps open: what is asked for, and what is on screen until that is there.
    pub(crate) fn open(&self) -> impl Iterator<Item = PageRequest> {
        let own = self.own_wanted().into_iter().chain(&self.own);
        let own = own.map(|query| PageRequest::Own {
            query: Arc::clone(query),
        });
        self.asked.iter().chain(&self.shown).cloned().chain(own)
    }
}

/// Whether more kinds of result are on their way to a page with everything. In a list of one kind
/// the same sign means that it is being continued.
fn is_filling(request: &PageRequest, found: &SearchResults) -> bool {
    let everything = matches!(
        request,
        PageRequest::Search {
            filter: SearchFilter::All,
            ..
        }
    );
    everything && found.more == More::Coming
}

/// Puts a text into a field, with the caret at its end, or all of it selected to be typed over.
pub(crate) fn put(edit: &mut TextEdit, text: &str, selected: bool) {
    *edit = TextEdit::default();
    text.clone_into(&mut edit.text);
    edit.set_selection(if selected { 0 } else { text.len() }, text.len());
}
