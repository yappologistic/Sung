//! Home: what was opened last, and shelves of what the person pinned, of what the engine found and
//! of their own mixes.

use std::sync::Arc;

use rune::{El, Tx, col, el, row};
use sung_language::{mark, tr};
use sung_model::{
    Collection, Loadable, PageBody, PageRequest, SearchFilter, Shelf, Snapshot, Source,
};
use sung_theme::{metrics, motion, space};
use sung_ui::chip;

use crate::App;
use crate::nav::Destination;
use crate::pages::{first_steps, import_offer, shelf_list};
use crate::parts::{failed, page, shelf, shelf_height, state_of, tile, waiting};
use crate::search::put;
use crate::sinking::sinks;

/// The shelf of what the person pinned.
const PINNED: &str = mark!("Pinned");
/// The shelf of the mixes out of their own library.
const MIXES: &str = mark!("Your mixes");
/// The shelves of what is new from podcasts and artists that are followed.
const EPISODES: &str = mark!("New episodes");
const RELEASES: &str = mark!("New from your artists");

/// Feelings, and the words that find songs for them.
const MOODS: [(&str, &str); 4] = [
    (mark!("Feel good"), "feel good songs"),
    (mark!("Focus"), "instrumental focus"),
    (mark!("Unwind"), "chill evening"),
    (mark!("Energize"), "workout energy"),
];

/// The shelves of Home that have their names from here.
pub(crate) const SHELVES: [&str; 4] = [PINNED, MIXES, EPISODES, RELEASES];

impl App {
    /// The order of these shelves and whether each is shown, as the person arranged them.
    pub(crate) fn shelf_order(&self, shelves: &[Shelf]) -> Vec<(usize, bool)> {
        let titles = shelves.iter().map(|shelf| &*shelf.title);
        self.now.settings.arranged(titles)
    }

    /// The shelves Home shows, in the order the person gave them. Those that
    /// [stand](Self::hold_home) stay before the others.
    pub(crate) fn home_shelves(&self) -> Arc<[Shelf]> {
        beneath(&self.standing, self.new_shelves()).into()
    }

    /// The same without any that stand, as the next start has them.
    pub(crate) fn new_shelves(&self) -> Vec<Shelf> {
        let all = self.all_shelves();
        let shown = self
            .shelf_order(&all)
            .into_iter()
            .filter(|(_, shown)| *shown);
        shown.filter_map(|(at, _)| all.get(at).cloned()).collect()
    }

    /// Leaves the shelves in sight as they are when `new` has others for Home, and takes the new
    /// ones for everything beneath them. The site names other things each time it is asked, and it
    /// is asked at every start: without this the page that the window opened with would turn into
    /// another one a second later, under the eyes and the pointer. Called before `new` is taken.
    pub(crate) fn hold_home(&mut self, new: &Snapshot) {
        let (old, others) = (found(&self.now), found(new));
        if others.is_some() && old != others {
            self.first.renew();
        }
        let (was, is) = (&self.now.settings, &new.settings);
        if was.home_order != is.home_order || was.home_hidden != is.home_hidden {
            // The person moves them, and sees them move.
            self.standing = Vec::new();
            return;
        }
        let (Some(was), Some(is)) = (old, others) else {
            return;
        };
        if self.nav.at() != Destination::Home || was == is {
            return;
        }
        let offset = self.nav.first_offset();
        let seen = in_sight(offset + self.layout.get().height, shelf_height(self));
        let shelves = self.home_shelves();
        self.standing = shelves.iter().take(seen).cloned().collect();
    }

    /// Lets go of them once nobody looks. Returns whether Home is another one now.
    pub(crate) fn let_home_go(&mut self, tx: &Tx) -> bool {
        let looks = self.nav.at() == Destination::Home && tx.window_visible();
        !looks && !std::mem::take(&mut self.standing).is_empty()
    }

    /// All the shelves there are for Home. What was pinned comes first and the mixes last: they
    /// are there from the beginning, and what is still to come has its place between them.
    pub(crate) fn all_shelves(&self) -> Arc<[Shelf]> {
        let library = &self.now.library;
        let own = |title: &str, items: &Arc<[Collection]>| {
            (!items.is_empty()).then(|| Shelf {
                title: title.into(),
                items: Arc::clone(items),
            })
        };
        let found = found(&self.now).cloned().unwrap_or_default();
        let follows = &self.now.follows;
        own(PINNED, &library.pins)
            .into_iter()
            .chain(own(EPISODES, &follows.episodes))
            .chain(own(RELEASES, &follows.releases))
            .chain(found.iter().cloned())
            .chain(own(MIXES, &library.mixes))
            .collect()
    }

    /// Looks for songs that fit a mood.
    fn find_mood(&mut self, words: &str, tx: &mut Tx) {
        self.search.source = Source::YouTube;
        self.search.filter = SearchFilter::Songs;
        put(&mut self.search.edit, words, false);
        self.go(Destination::Search, tx);
        self.search.ask();
    }
}

/// The shelves the engine has for Home, once it has some.
fn found(now: &Snapshot) -> Option<&Arc<[Shelf]>> {
    match now.page(&PageRequest::Home) {
        Some(Loadable::Ready(PageBody::Home(shelves))) => Some(shelves),
        _ => None,
    }
}

/// How many shelves of this height may be seen above `foot`, in points from the top of the page.
/// They begin under what was opened last, so this is one or two more than there are.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a page has a few dozen shelves, and a float that is too large becomes the largest number"
)]
pub(crate) fn in_sight(foot: f32, height: f32) -> usize {
    (foot / height).ceil() as usize
}

/// The shelves that stand, and then the others of `shown`. What is the person's own is always as
/// it is now, and gone when it is.
fn beneath(standing: &[Shelf], mut shown: Vec<Shelf>) -> Vec<Shelf> {
    if standing.is_empty() {
        return shown;
    }
    let mut all = Vec::with_capacity(standing.len() + shown.len());
    for one in standing {
        let at = shown.iter().position(|other| other.title == one.title);
        let now = at.map(|at| shown.remove(at));
        if matches!(&*one.title, PINNED | MIXES | EPISODES | RELEASES) {
            all.extend(now);
        } else {
            all.push(one.clone());
        }
    }
    all.append(&mut shown);
    all
}

/// The page.
pub(crate) fn home(app: &App, width: f32) -> El {
    let recent = &app.now.library.recent;
    let margin = app.layout.get().class.margin();
    let (columns, most) = if width >= metrics::COLUMNS {
        (4, 8)
    } else {
        (2, 6)
    };
    let mut content = col().w_full();
    if !recent.is_empty() {
        let shown = recent.get(..most.min(recent.len())).unwrap_or_default();
        // They grow by the part of a point that is left over. With other columns it is another box:
        // the tiles would have to cross one another to get from the one to the other.
        #[expect(clippy::cast_precision_loss, reason = "two or four columns")]
        let across = columns as f32;
        let least = ((width - 2.0 * margin - (across - 1.0) * space::S) / across).floor();
        let empty = shown.len().next_multiple_of(columns) - shown.len();
        app.shelves
            .stand_first(app.nav.number(), "tile", recent, shown.len(), None);
        let tiles = row()
            .flex_wrap()
            .w_full()
            .px(margin)
            .gap(space::S)
            .role("list")
            .label(tr!("Jump back in"))
            .focus_group()
            .mount_whole()
            .children(shown.iter().map(|group| tile(app, group).min_w(least)))
            .children((0..empty).map(|_| el().min_w(least).grow(1.0)));
        let arrangement = col().key(format!("jump back in {columns}")).w_full();
        content = content.child(
            app.lively(arrangement)
                .transition(motion::through())
                .child(tiles),
        );
    }
    let shelves = app.home_shelves();
    // What is pinned keeps still while the rest is on its way.
    let pinned = shelves.first().filter(|first| &*first.title == PINNED);
    let rest: Arc<[Shelf]> = shelves
        .iter()
        .skip(usize::from(pinned.is_some()))
        .cloned()
        .collect();
    let pinned = pinned.map(|one| shelf(app, "home Pinned", one, &PageRequest::Home));
    let is_new = recent.is_empty() && app.all_shelves().is_empty();
    let below = (!rest.is_empty()).then(|| shelf_list(app, "home", &rest, &PageRequest::Home));
    let column = col().w_full();
    // Moods are looked for online, so they stand where there is an answer from there.
    let (state, body) = match app.now.page(&PageRequest::Home) {
        Some(Loadable::Ready(_)) if is_new => ("home new", first_steps(app)),
        Some(Loadable::Ready(_)) => (
            "home shelves",
            column.children(below).child(moods(app, margin)),
        ),
        Some(Loadable::Failed(problem)) => (
            "home failed",
            // Over the mixes, so that nobody has to look for what is wrong.
            column
                .child(failed(app, problem, &PageRequest::Home))
                .children(below),
        ),
        _ => ("home waiting", waiting(app)),
    };
    page(
        app,
        content
            .children(import_offer(app))
            .children(pinned)
            .child(state_of(app, state, body)),
    )
}

pub(crate) fn moods(app: &App, margin: f32) -> El {
    let t = &app.theme();
    let moods = row()
        .w_full()
        .flex_wrap()
        .px(margin)
        .pt(space::S)
        .gap(space::S)
        .role("list")
        .label(tr!("Moods"))
        .focus_group()
        .children(MOODS.map(|(mood, words)| {
            el().role("listitem").child(
                chip(t, &format!("mood {mood}"), tr(mood), false)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.find_mood(words, tx)),
            )
        }));
    sinks(app, "moods", moods)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titled(title: &str, songs: usize) -> Shelf {
        let kind = sung_model::CollectionKind::Album;
        let items = (0..songs).map(|n| sung_testkit::collection(kind, n));
        Shelf {
            title: title.into(),
            items: items.collect(),
        }
    }

    /// Random pages, one after the other: what stands is where it was and as it was, everything
    /// else of the new page is there once and in its order, and what is the person's own is never
    /// an old one.
    #[test]
    fn what_stands_stays_and_the_rest_is_new() {
        let mut seed = 7_u64;
        let mut dice = move |sides: u64| {
            // xorshift64 (Marsaglia, 2003).
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % sides).unwrap()
        };
        let titles = [PINNED, "a", "b", "c", "d", "e", "f", MIXES];
        for _ in 0..2000 {
            let mut page = || -> Vec<Shelf> {
                let mut page = Vec::new();
                for title in titles {
                    if dice(3) > 0 {
                        let songs = 1 + dice(5);
                        page.insert(dice(page.len() as u64 + 1), titled(title, songs));
                    }
                }
                page
            };
            let (old, new) = (page(), page());
            let standing = old.get(..old.len().min(dice(5))).unwrap();
            let all = beneath(standing, new.clone());
            let own = |shelf: &&Shelf| matches!(&*shelf.title, PINNED | MIXES);
            let mut rest = all.iter();
            for one in standing {
                if own(&one) {
                    if let Some(now) = new.iter().find(|now| now.title == one.title) {
                        assert_eq!(rest.next(), Some(now));
                    }
                } else {
                    assert_eq!(rest.next(), Some(one));
                }
            }
            let stands = |shelf: &&Shelf| standing.iter().any(|one| one.title == shelf.title);
            let others: Vec<&Shelf> = new.iter().filter(|shelf| !stands(shelf)).collect();
            assert_eq!(rest.collect::<Vec<_>>(), others);
        }
    }

    #[test]
    fn every_shelf_that_may_be_seen_is_counted() {
        for (foot, height, least) in [(0.0, 300.0, 0), (1.0, 300.0, 1), (901.0, 300.0, 4)] {
            assert_eq!(in_sight(foot, height), least);
        }
    }
}
