//! Searches: a page that fills as its parts arrive, from the first letter on.
//!
//! A search for everything is one question for each kind of result, 0.4 s each and asked side by
//! side. Two things make it feel shorter:
//!
//! - What the site shows under its own search field takes 0.07 s. It names the best match, which
//!   is on the page at once, and the words that are probably being typed. If they are typed out,
//!   the search begins without waiting for a pause. If they are not, it begins for the likely
//!   ones, whose results are then there with the last letter. Words that were not typed at all
//!   but came as a whole are searched for at once.
//! - Nothing that is on the page is moved by what comes after it, so parts can be shown as they
//!   arrive: see [`Gathered::page`].

use std::collections::HashSet;
use std::hash::Hash;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sung_model::{Collection, More, SearchFilter, SearchResults};
use sung_net::{Cancel, CancelOnDrop};

use crate::answers::{Hint, Kind, Step, more};
use crate::crew::Hand;
use crate::shelf::{Got, Shelf, Want};
use crate::site::{CONNECTIONS, Site};
use crate::{Error, Part};

/// How long after a letter the site is asked what is being typed. Letters of a paste or of a word
/// that is put in by a keyboard's own help come faster, and only the last one counts.
const LETTER: Duration = Duration::from_millis(30);
/// How long typing has to stop before words are searched for that are not the likely ones.
const PAUSE: Duration = Duration::from_millis(250);
/// The fewest letters that are worth a guess.
const GUESS: usize = 3;
/// How long results are looked at before the rest of the lists is fetched. Nobody is at the end of
/// a shelf sooner.
const CALM: Duration = Duration::from_secs(1);

/// The most words that are offered to somebody who types.
const OFFERED: usize = 6;

/// The kinds of result of a search for everything, in the order of the page.
const KINDS: [Kind; 4] = [Kind::Songs, Kind::Albums, Kind::Artists, Kind::Playlists];

/// Takes the parts of an answer.
pub(crate) type Each = Box<dyn FnMut(Result<Part<SearchResults>, Error>) + Send>;
/// Asks the helper the same, because the site's answer was not understood. The number of rows
/// that are there already.
pub(crate) type Instead = Box<dyn FnOnce(usize, Each) + Send>;

/// Words as the site takes them: it makes no difference between large and small letters, nor
/// between one space and two.
fn plain(words: &str) -> Arc<str> {
    let words: Vec<&str> = words.split_whitespace().collect();
    words.join(" ").to_lowercase().into()
}

/// Whether somebody who types gets from one to the other with one key.
fn is_a_letter_apart(before: &str, now: &str) -> bool {
    let (short, long) = if before.len() < now.len() {
        (before, now)
    } else {
        (now, before)
    };
    let more = long.strip_prefix(short);
    more.is_some_and(|more| more.trim_start().chars().count() <= 1)
}

/// Looks for words.
#[derive(Debug)]
pub(crate) struct Finder {
    site: Arc<Site>,
    hand: Hand,
    shelf: Arc<Shelf>,
    /// The words before the last letter.
    before: Mutex<Arc<str>>,
    /// What the letters are likely to become, as far as the site said last.
    likely: Mutex<Option<Arc<str>>>,
    /// The words that are searched for although nobody has typed them out yet.
    ahead: Mutex<Option<(Arc<str>, CancelOnDrop)>>,
}

impl Finder {
    pub(crate) fn new(site: Arc<Site>, hand: Hand) -> Self {
        Self {
            shelf: Arc::new(Shelf::new(Arc::clone(&site), hand.clone())),
            site,
            hand,
            before: Mutex::new("".into()),
            likely: Mutex::default(),
            ahead: Mutex::default(),
        }
    }

    /// Looks for one kind of result. `after` is `None` or what the part before gave as its next.
    pub(crate) fn kind(
        &self,
        words: &str,
        filter: SearchFilter,
        after: Option<(usize, &str)>,
        cancel: &Cancel,
        mut each: Each,
        instead: Instead,
    ) {
        let kind = Kind::of(filter);
        let (before, want) = match after {
            None => (0, Want::First(kind, plain(words))),
            Some((rows, token)) => (rows, Want::Next(kind, token.into())),
        };
        self.shelf.want(want, cancel, move |got| match got {
            Ok(Got::Step(step)) => {
                let next = step.next.as_deref();
                let next = next.map(|token| Arc::from(format!("{}:{token}", before + step.rows)));
                let mut what = results(None, [(kind, &*step)]);
                what.more = more(next.as_ref());
                each(Ok(Part {
                    what,
                    next,
                    is_last: true,
                }));
            }
            Err(Some(error)) => each(Err(error)),
            Ok(_) | Err(None) => instead(before, each),
        });
    }

    /// Looks for everything, for words that may still be typed.
    pub(crate) fn everything(
        self: &Arc<Self>,
        words: &str,
        cancel: &Cancel,
        each: Each,
        instead: Instead,
    ) {
        let words = plain(words);
        let before = std::mem::replace(&mut *self.before.lock(), Arc::clone(&words));
        let search = Arc::new(Search {
            finder: Arc::clone(self),
            is_typed: is_a_letter_apart(&before, &words),
            words,
            cancel: cancel.clone(),
            begun: Instant::now(),
            state: Mutex::new(State {
                gathered: Gathered::default(),
                shown: None,
                is_asked: false,
                is_hinted: false,
                each: Some(each),
                instead: Some(instead),
            }),
        });
        // The words after this letter are typed while these open.
        self.expect(1);
        self.hand.start(move || search.begin());
    }

    /// Opens the connections that a search needs, if they are closed by now, except for so many
    /// that open by themselves.
    pub(crate) fn expect(&self, others: usize) {
        if self.site.is_cold() {
            for _ in others..CONNECTIONS {
                let site = Arc::clone(&self.site);
                self.hand.start(move || site.greet());
            }
        }
    }

    /// Lets go of everybody that waits. A search holds this and is held by what it waits for.
    pub(crate) fn close(&self) {
        *self.ahead.lock() = None;
        self.shelf.clear();
    }

    /// Searches for words that are probably being typed.
    fn guess(&self, words: &Arc<str>) {
        let cancel = {
            let mut ahead = self.ahead.lock();
            if ahead.as_ref().is_some_and(|(before, _)| before == words) {
                return;
            }
            let cancel = Cancel::new();
            // What was not begun for the guess before is not asked any more.
            *ahead = Some((Arc::clone(words), cancel.on_drop()));
            cancel
        };
        for kind in KINDS {
            let want = Want::First(kind, Arc::clone(words));
            self.shelf.want(want, &cancel, |_| {});
        }
        let (shelf, best) = (Arc::clone(&self.shelf), Arc::clone(words));
        let of = cancel.clone();
        self.shelf
            .want(Want::Hint(Arc::clone(words)), &cancel, move |hint| {
                if !matches!(hint, Ok(Got::Hint(hint)) if hint.best.is_some()) {
                    shelf.want(Want::First(Kind::Best, best), &of, |_| {});
                }
            });
    }
}

/// A search for everything under way.
struct Search {
    finder: Arc<Finder>,
    words: Arc<str>,
    /// More letters are likely to come.
    is_typed: bool,
    cancel: Cancel,
    begun: Instant,
    state: Mutex<State>,
}

struct State {
    gathered: Gathered,
    /// The page as it was given last.
    shown: Option<SearchResults>,
    /// The kinds of result are asked for.
    is_asked: bool,
    /// It is known whether the letters say what the best match is.
    is_hinted: bool,
    /// Empty once there is nothing more to say.
    each: Option<Each>,
    instead: Option<Instead>,
}

impl Search {
    fn shelf(&self) -> &Arc<Shelf> {
        &self.finder.shelf
    }

    /// Asks what is being typed, unless more is typed in the next moment.
    fn begin(self: &Arc<Self>) {
        let first = Want::First(Kind::Songs, Arc::clone(&self.words));
        let is_there = self.shelf().knows(&first);
        let is_known = is_there || self.shelf().knows(&Want::Hint(Arc::clone(&self.words)));
        if !is_known && self.finder.site.wait(&self.cancel, LETTER) {
            return;
        }
        // Somebody has guessed right, or went back a letter, or has put the words in.
        if is_there || !self.is_typed {
            self.ask();
        }
        let of = Arc::clone(self);
        let want = Want::Hint(Arc::clone(&self.words));
        self.shelf().want(want, &self.cancel, move |got| match got {
            Ok(Got::Hint(hint)) => of.hinted(Some(&hint)),
            _ => of.hinted(None),
        });
    }

    /// Goes on with what the site makes of the letters.
    fn hinted(self: &Arc<Self>, hint: Option<&Hint>) {
        if let Some(hint) = hint {
            let others = hint
                .words
                .iter()
                .filter(|words| *plain(words) != *self.words);
            let others = others.take(OFFERED).cloned().collect();
            self.change(|gathered| {
                gathered.words = others;
                if hint.best.is_some() {
                    gathered.best.is(hint.best.clone());
                }
            });
        }
        self.state.lock().is_hinted = true;
        self.ask_for_the_best();
        let mut words = hint.into_iter().flat_map(|hint| &hint.words);
        let likely = words.next().map(|words| plain(words));
        let likely = likely.filter(|likely| likely.starts_with(&*self.words));
        if likely.as_ref() == Some(&self.words) {
            return self.ask();
        }
        // Each guess costs the site as much as a search. With the first letters the likely words
        // are others each time, so they count once a further letter has not changed them.
        let before = std::mem::replace(&mut *self.finder.likely.lock(), likely.clone());
        if let Some(likely) = likely.filter(|_| self.words.chars().count() >= GUESS)
            && before.as_ref() == Some(&likely)
        {
            self.finder.guess(&likely);
        }
        let left = PAUSE.saturating_sub(self.begun.elapsed());
        if !self.state.lock().is_asked && !self.finder.site.wait(&self.cancel, left) {
            self.ask();
        }
    }

    /// Asks for each kind of result.
    fn ask(self: &Arc<Self>) {
        if std::mem::replace(&mut self.state.lock().is_asked, true) {
            return;
        }
        for (at, kind) in KINDS.into_iter().enumerate() {
            let of = Arc::clone(self);
            let want = Want::First(kind, Arc::clone(&self.words));
            self.shelf().want(want, &self.cancel, move |got| match got {
                Ok(Got::Step(step)) => of.change(|gathered| gathered.put(at, step)),
                Err(Some(error)) => of.fail(error),
                Ok(_) | Err(None) => of.give_up(),
            });
        }
        self.ask_for_the_best();
    }

    /// Asks for everything in one list, whose first is the best match, once the letters did not
    /// say it and it is needed.
    fn ask_for_the_best(self: &Arc<Self>) {
        {
            let state = self.state.lock();
            if !state.is_asked || !state.is_hinted || state.gathered.best.is_known {
                return;
            }
        }
        let of = Arc::clone(self);
        let want = Want::First(Kind::Best, Arc::clone(&self.words));
        self.shelf().want(want, &self.cancel, move |got| {
            // Without it the page has all the rest.
            let best = if let Ok(Got::Best(best)) = got {
                best
            } else {
                None
            };
            of.change(|gathered| gathered.best.is(best));
        });
    }

    /// Takes in what arrived and says so if the page is another one with it.
    fn change(self: &Arc<Self>, change: impl FnOnce(&mut Gathered)) {
        let mut state = self.state.lock();
        let was_whole = state.gathered.is_whole();
        change(&mut state.gathered);
        let is_whole = state.gathered.is_whole();
        let page = state.gathered.page();
        let goes_on = is_whole && state.gathered.goes_on();
        if page.is_some() && page != state.shown {
            state.shown.clone_from(&page);
            if let (Some(what), Some(each)) = (page, &mut state.each) {
                each(Ok(Part {
                    what,
                    next: None,
                    is_last: is_whole && !goes_on,
                }));
            }
        }
        if is_whole && !goes_on {
            state.each = None;
        }
        drop(state);
        if goes_on && !was_whole {
            let of = Arc::clone(self);
            self.finder.hand.start(move || of.lengthen());
        }
    }

    /// Fetches the rest of the lists once somebody stays with them.
    fn lengthen(self: &Arc<Self>) {
        if self.finder.site.wait(&self.cancel, CALM) {
            return;
        }
        let tokens = self.state.lock().gathered.tokens();
        for (at, kind, token) in tokens {
            let of = Arc::clone(self);
            let want = Want::Next(kind, token);
            self.shelf().want(want, &self.cancel, move |got| {
                // If it does not work, the list is as long as it is.
                let step = match got {
                    Ok(Got::Step(step)) => step,
                    _ => Arc::default(),
                };
                of.change(|gathered| gathered.lengthen(at, step));
            });
        }
    }

    fn fail(&self, error: Error) {
        let each = self.state.lock().each.take();
        if let Some(mut each) = each {
            each(Err(error));
        }
    }

    /// Has the helper answer all of it.
    fn give_up(&self) {
        let mut state = self.state.lock();
        if let (Some(each), Some(instead)) = (state.each.take(), state.instead.take()) {
            drop(state);
            instead(0, each);
        }
    }
}

/// The best match, once it is known what it is or that there is none.
#[derive(Clone, Debug, Default)]
struct Best {
    is_known: bool,
    group: Option<Collection>,
}

impl Best {
    /// Learns it. The first who says it is right: another one would take the place of what is
    /// shown.
    fn is(&mut self, group: Option<Collection>) {
        if !self.is_known {
            *self = Self {
                is_known: true,
                group,
            };
        }
    }
}

/// One list of a page.
#[derive(Clone, Debug)]
struct List {
    first: Arc<Step>,
    /// What follows, once it is there.
    rest: Option<Arc<Step>>,
}

/// The parts of a page that are there.
#[derive(Clone, Debug, Default)]
struct Gathered {
    /// What the letters may become.
    words: Arc<[Arc<str>]>,
    best: Best,
    /// In the order of [`KINDS`].
    lists: [Option<List>; KINDS.len()],
}

impl Gathered {
    fn put(&mut self, at: usize, step: Arc<Step>) {
        if let Some(list) = self.lists.get_mut(at) {
            *list = Some(List {
                first: step,
                rest: None,
            });
        }
    }

    fn lengthen(&mut self, at: usize, step: Arc<Step>) {
        if let Some(Some(list)) = self.lists.get_mut(at) {
            list.rest = Some(step);
        }
    }

    /// Whether the first step of everything is there.
    fn is_whole(&self) -> bool {
        self.best.is_known && self.lists.iter().all(Option::is_some)
    }

    /// The lists that go on and whose next step is not there.
    fn tokens(&self) -> Vec<(usize, Kind, Arc<str>)> {
        let lists = self.lists.iter().zip(KINDS).enumerate();
        lists
            .filter_map(|(at, (list, kind))| {
                let list = list.as_ref().filter(|list| list.rest.is_none())?;
                Some((at, kind, Arc::clone(list.first.next.as_ref()?)))
            })
            .collect()
    }

    fn goes_on(&self) -> bool {
        !self.tokens().is_empty()
    }

    /// The page with what is there, or `None` while there is nothing to show. Words that may be
    /// meant stand over the results, so they are something, and move nothing.
    ///
    /// What is shown once stays where it is. The best match stands beside the songs, so without
    /// knowing whether there is one no song has a place. The shelves stand under each other, so
    /// one is shown when all over it are there. Later steps only make lists longer.
    fn page(&self) -> Option<SearchResults> {
        let only_words = || {
            (!self.words.is_empty()).then(|| SearchResults {
                words: Arc::clone(&self.words),
                more: More::Coming,
                ..SearchResults::default()
            })
        };
        if !self.best.is_known {
            return only_words();
        }
        let best = &self.best.group;
        let there = self.lists.iter().map_while(Option::as_ref);
        let steps: Vec<(Kind, &Step)> = KINDS
            .into_iter()
            .zip(there)
            .flat_map(|(kind, list)| {
                let steps = std::iter::once(&list.first).chain(&list.rest);
                steps.map(move |step| (kind, &**step))
            })
            .collect();
        if best.is_none() && steps.is_empty() {
            return only_words();
        }
        let mut page = results(best.clone(), steps);
        page.words = Arc::clone(&self.words);
        page.more = if !self.is_whole() {
            More::Coming
        } else if self.goes_on() {
            More::There
        } else {
            More::End
        };
        Some(page)
    }
}

/// Steps of lists as results. A row that is there twice is there once: the site moves some
/// between two steps.
fn results<'a>(
    top: Option<Collection>,
    steps: impl IntoIterator<Item = (Kind, &'a Step)>,
) -> SearchResults {
    let (mut tracks, mut albums, mut artists, mut playlists) =
        <(Vec<_>, Vec<_>, Vec<_>, Vec<_>)>::default();
    for (kind, step) in steps {
        match kind {
            Kind::Best | Kind::Songs | Kind::Videos => tracks.extend(step.songs.iter().cloned()),
            Kind::Albums => albums.extend(step.groups.iter().cloned()),
            Kind::Artists => artists.extend(step.groups.iter().cloned()),
            Kind::Playlists => playlists.extend(step.groups.iter().cloned()),
        }
    }
    once(&mut tracks, |track| track.id.clone());
    for groups in [&mut albums, &mut artists, &mut playlists] {
        once(groups, |group| group.id.clone());
    }
    SearchResults {
        top,
        tracks: tracks.into(),
        albums: albums.into(),
        artists: artists.into(),
        playlists: playlists.into(),
        ..SearchResults::default()
    }
}

fn once<T, K: Eq + Hash>(rows: &mut Vec<T>, id: impl Fn(&T) -> K) {
    let mut there = HashSet::new();
    rows.retain(|row| there.insert(id(row)));
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use sung_model::{CollectionId, CollectionKind};

    use super::*;

    fn group(name: String) -> Collection {
        Collection {
            id: CollectionId {
                kind: CollectionKind::Album,
                id: name.as_str().into(),
            },
            title: name.into(),
            detail: "Album".into(),
            art: None,
        }
    }

    /// The rows from one number to another, and whether more follow.
    fn step(kind: Kind, rows: std::ops::Range<usize>, goes_on: bool) -> Arc<Step> {
        let names = rows.map(|row| format!("{kind:?} {row}"));
        let mut step = Step {
            next: goes_on.then(|| "more".into()),
            ..Step::default()
        };
        if kind == Kind::Songs {
            let song = |name: String| {
                let mut song = (*blank()).clone();
                song.id = sung_model::TrackId(name.into());
                Arc::new(song)
            };
            step.songs = names.map(song).collect();
        } else {
            step.groups = names.map(group).collect();
        }
        Arc::new(step)
    }

    fn blank() -> Arc<sung_model::Track> {
        Arc::new(sung_model::Track {
            id: sung_model::TrackId("".into()),
            source: sung_model::Source::YouTube,
            remote: "".into(),
            title: "".into(),
            artists: Vec::new(),
            album: None,
            duration: None,
            art: None,
            explicit: false,
        })
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Arrival {
        Best,
        First(usize),
        Rest(usize),
    }

    /// Where everything on a page is: which part of the page, and the place in it.
    fn places(page: &SearchResults) -> HashMap<String, (usize, usize)> {
        let mut places = HashMap::new();
        let mut part = 0;
        let mut put = |names: Vec<String>| {
            if names.is_empty() {
                return;
            }
            for (at, name) in names.into_iter().enumerate() {
                assert!(
                    places.insert(name, (part, at)).is_none(),
                    "twice on the page"
                );
            }
            part += 1;
        };
        // The best match and the songs stand beside each other over the shelves.
        let top = page.top.iter().map(|top| top.title.to_string());
        let songs = page.tracks.iter().map(|song| song.id.0.to_string());
        put(top.chain(songs).collect());
        for groups in [&page.albums, &page.artists, &page.playlists] {
            put(groups.iter().map(|group| group.title.to_string()).collect());
        }
        places
    }

    /// Goes through every order in which `left` can arrive, and checks each page against the one
    /// before it.
    fn arrive(
        gathered: &Gathered,
        left: &[Arrival],
        shown: Option<&SearchResults>,
        has_best: bool,
        is_empty: [bool; 4],
        orders: &mut usize,
    ) {
        if left.is_empty() {
            *orders += 1;
            let page = shown.unwrap();
            assert_eq!(page.more, More::End);
            let rows = [
                page.tracks.len(),
                page.albums.len(),
                page.artists.len(),
                page.playlists.len(),
            ];
            assert_eq!(rows, is_empty.map(|is_empty| if is_empty { 0 } else { 5 }));
            return;
        }
        for (at, arrival) in left.iter().enumerate() {
            let is_early = matches!(arrival, Arrival::Rest(_))
                && left.iter().any(|left| !matches!(left, Arrival::Rest(_)));
            if is_early {
                // The rest is asked for once everything else is there.
                continue;
            }
            let mut now = gathered.clone();
            match *arrival {
                Arrival::Best => now.best.is(has_best.then(|| group("the best".to_owned()))),
                Arrival::First(list) => {
                    let rows = if is_empty[list] { 0..0 } else { 0..3 };
                    now.put(list, step(KINDS[list], rows, !is_empty[list]));
                }
                // One row is in both steps.
                Arrival::Rest(list) => now.lengthen(list, step(KINDS[list], 2..5, false)),
            }
            let page = now.page();
            if let (Some(before), Some(page)) = (shown, &page) {
                let (before, places) = (places(before), places(page));
                for (name, place) in &before {
                    assert_eq!(places.get(name), Some(place), "{name} moved");
                }
            }
            assert!(page.is_some() || shown.is_none(), "the page went away");
            let mut left = left.to_vec();
            left.remove(at);
            let shown = page.as_ref();
            arrive(&now, &left, shown, has_best, is_empty, orders);
        }
    }

    #[test]
    fn nothing_on_a_page_moves_whatever_arrives_first() {
        let mut orders = 0;
        for case in 0..32_usize {
            let is_empty = [0, 1, 2, 3].map(|list| case >> list & 1 == 1);
            let mut left = vec![Arrival::Best];
            left.extend((0..4).map(Arrival::First));
            left.extend((0..4).filter(|list| !is_empty[*list]).map(Arrival::Rest));
            let has_best = case >> 4 & 1 == 1;
            arrive(
                &Gathered::default(),
                &left,
                None,
                has_best,
                is_empty,
                &mut orders,
            );
        }
        // 120 orders of the first parts, and for each those of the rests.
        assert_eq!(orders, 2 * 120 * (24 + 4 * 6 + 6 * 2 + 4 + 1));
    }

    #[test]
    fn words_are_the_same_however_they_are_written() {
        assert_eq!(plain("  Miles   DAVIS "), "miles davis".into());
        assert_eq!(plain("Ärzte"), "ärzte".into());
        assert_eq!(plain(" "), "".into());
    }

    #[test]
    fn typing_is_a_letter_at_a_time() {
        for (before, now) in [
            ("", "m"),
            ("mile", "miles"),
            ("miles", "miles d"),
            ("mü", "m"),
        ] {
            assert!(is_a_letter_apart(before, now), "{before:?} {now:?}");
        }
        for (before, now) in [("", "miles"), ("miles", "gunna"), ("miles davis", "miles")] {
            assert!(!is_a_letter_apart(before, now), "{before:?} {now:?}");
        }
    }
}
