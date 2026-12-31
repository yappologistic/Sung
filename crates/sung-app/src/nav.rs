//! Which page is shown, and the way back.

use std::sync::Arc;

use sung_language::mark;
use sung_model::{Collection, CollectionId, Explore, PageRequest, Source, View};

/// The four places the navigation goes to. Each keeps its own way back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Destination {
    /// What to play now.
    #[default]
    Home,
    /// Everything there is.
    Search,
    /// What is kept.
    Library,
    /// What there is to be found, the same for everybody.
    Discover,
}

impl Destination {
    /// All of them, in order.
    pub const ALL: [Self; 4] = [Self::Home, Self::Search, Self::Library, Self::Discover];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Home => mark!("Home"),
            Self::Search => mark!("Search"),
            Self::Library => mark!("Library"),
            Self::Discover => mark!("Discover"),
        }
    }
}

/// A page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Page {
    /// The first page of a destination.
    Root(Destination),
    /// A shelf laid out as a grid.
    Shelf {
        /// The page it stands on.
        from: PageRequest,
        /// Its heading there.
        title: Arc<str>,
    },
    /// An album, a playlist, an artist or the liked songs.
    Collection(CollectionId),
    /// A part of what is on this computer, on a server or on Apple Music.
    Source {
        /// Where.
        source: Source,
        /// Which part.
        view: View,
    },
    /// A part of what there is to discover.
    Explore {
        /// Which.
        what: Explore,
        /// Its heading.
        title: Arc<str>,
    },
    /// The artists and podcasts that are followed.
    Following,
    /// What was listened to.
    Statistics,
    /// The queues that were put away.
    Sessions,
    /// How the music sounds.
    Sound,
    /// Settings.
    Settings,
}

impl Page {
    /// Whether it is Settings, or a page that a row of Settings opens.
    pub fn is_of_settings(&self) -> bool {
        matches!(self, Self::Settings | Self::Sound)
    }

    /// What has to be loaded for it.
    pub fn request(&self) -> Option<PageRequest> {
        match self {
            Self::Root(Destination::Home) => Some(PageRequest::Home),
            Self::Root(Destination::Discover) => Some(PageRequest::Explore(Explore::Front)),
            Self::Explore { what, .. } => Some(PageRequest::Explore(what.clone())),
            Self::Root(_)
            | Self::Statistics
            | Self::Following
            | Self::Sessions
            | Self::Sound
            | Self::Settings => None,
            Self::Shelf { from, .. } => Some(from.clone()),
            Self::Collection(id) => Some(PageRequest::Collection(id.clone())),
            Self::Source { source, view } => Some(PageRequest::Browse {
                source: *source,
                view: *view,
            }),
        }
    }
}

/// The cover a page was opened by. It flies to its place on the page and home again.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    /// The key of the tile or card it stands on.
    pub key: String,
    /// The name it flies under.
    pub name: String,
    /// Its lower edge in the window. Behind the glass there it is not in sight.
    pub foot: f32,
    /// The size it has there, which is the size its picture is loaded in already.
    pub size: f32,
    /// The pane's left edge and width, and the height of the window. In another pane the tiles
    /// are laid out anew, and this one may be anywhere.
    pub pane: [f32; 3],
}

/// How a page is come to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    /// The key of the control that led there, to come back to.
    pub focus: Option<String>,
    /// What is known of the page before it is loaded, to be shown at once.
    pub known: Option<Collection>,
    /// The cover that was pressed, if it was one.
    pub cover: Option<Origin>,
}

/// A page on the way back, and where it was left.
#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    /// The page.
    pub page: Page,
    /// Tells this visit from another one to the same page, so each scrolls by itself.
    pub number: u64,
    /// How far it was scrolled when it was left.
    pub offset: f32,
    /// The key of the control that led away from it.
    pub focus: Option<String>,
    /// The row of covers that led away from it, and how far along that was.
    pub strip: Option<(String, f32)>,
    /// What was known of it before it was loaded.
    pub known: Option<Collection>,
    /// The cover it was opened by.
    pub cover: Option<Origin>,
    /// Where it stands beside the other pages of its destination, in pages from the first. One
    /// that a cover flew to stands where the one before it does.
    pub place: i16,
}

impl Visit {
    fn new(page: Page, number: u64) -> Self {
        Self {
            page,
            number,
            offset: 0.0,
            focus: None,
            strip: None,
            known: None,
            cover: None,
            place: 0,
        }
    }
}

/// Pages kept on the way back of one destination. Going from artist to album to artist for
/// longer than this forgets the first of them.
const DEPTH: usize = 32;

/// The four ways back.
#[derive(Clone, Debug)]
pub struct Nav {
    at: Destination,
    stacks: [Vec<Visit>; 4],
    next: u64,
}

impl Default for Nav {
    fn default() -> Self {
        let root = |at: Destination, number| vec![Visit::new(Page::Root(at), number)];
        let [home, search, library, discover] = Destination::ALL;
        Self {
            at: Destination::Home,
            stacks: [
                root(home, 0),
                root(search, 1),
                root(library, 2),
                root(discover, 3),
            ],
            next: 4,
        }
    }
}

impl Nav {
    /// The destination being shown.
    pub fn at(&self) -> Destination {
        self.at
    }

    fn stack(&self) -> &Vec<Visit> {
        let [home, search, library, discover] = &self.stacks;
        match self.at {
            Destination::Home => home,
            Destination::Search => search,
            Destination::Library => library,
            Destination::Discover => discover,
        }
    }

    fn stack_mut(&mut self) -> &mut Vec<Visit> {
        let [home, search, library, discover] = &mut self.stacks;
        match self.at {
            Destination::Home => home,
            Destination::Search => search,
            Destination::Library => library,
            Destination::Discover => discover,
        }
    }

    /// The page being shown.
    pub fn page(&self) -> &Page {
        self.stack()
            .last()
            .map_or(&Page::Root(Destination::Home), |visit| &visit.page)
    }

    /// The visit being shown, which names its scroll position.
    pub fn number(&self) -> u64 {
        self.stack().last().map_or(0, |visit| visit.number)
    }

    /// Whether there is a page to go back to.
    pub(crate) fn can_go_back(&self) -> bool {
        self.stack().len() > 1
    }

    /// The visit being shown.
    pub fn visit(&self) -> Option<&Visit> {
        self.stack().last()
    }

    /// The page [`Self::back`] leads to.
    pub fn before(&self) -> Option<&Page> {
        let under = self.stack().len().checked_sub(2)?;
        self.stack().get(under).map(|visit| &visit.page)
    }

    /// The first page of the destination being shown.
    pub fn first(&self) -> Option<&Page> {
        self.stack().first().map(|visit| &visit.page)
    }

    /// How far that one is scrolled, or was when it was left.
    pub(crate) fn first_offset(&self) -> f32 {
        self.stack().first().map_or(0.0, |visit| visit.offset)
    }

    /// Where the page being shown stands beside the others, in pages from the first.
    pub fn place(&self) -> i16 {
        self.visit().map_or(0, |visit| visit.place)
    }

    /// Remembers where the lower edge of the cover was that visit `number` was opened by.
    pub(crate) fn cover_at(&mut self, number: u64, foot: f32) {
        let visit = self.stack_mut().iter_mut().find(|v| v.number == number);
        if let Some(cover) = visit.and_then(|visit| visit.cover.as_mut()) {
            cover.foot = foot;
        }
    }

    /// Remembers that the page was opened from here on the one before it, if what opened it was only
    /// there for that.
    pub fn came_from(&mut self, focus: String) {
        if let Some(visit) = self.stack_mut().iter_mut().rev().nth(1) {
            visit.focus = Some(focus);
        }
    }

    /// Remembers how far along a row of covers was when visit `number` was left by it.
    pub fn strip_at(&mut self, number: u64, key: String, along: f32) {
        let visit = self.stack_mut().iter_mut().find(|v| v.number == number);
        if let Some(visit) = visit {
            visit.strip = Some((key, along));
        }
    }

    /// Remembers how far the page being shown is scrolled.
    pub fn scrolled(&mut self, offset: f32) {
        if let Some(visit) = self.stack_mut().last_mut() {
            visit.offset = offset;
        }
    }

    /// Goes into a page.
    pub fn open(&mut self, page: Page, way: Way) {
        if *self.page() == page {
            return;
        }
        let number = self.next;
        self.next += 1;
        let mut place = self.place();
        if way.cover.is_none() {
            place += 1;
        }
        let stack = self.stack_mut();
        if let Some(visit) = stack.last_mut() {
            visit.focus = way.focus;
        }
        if stack.len() == DEPTH {
            // The root stays: it is where a destination begins.
            stack.remove(1);
        }
        stack.push(Visit {
            known: way.known,
            cover: way.cover,
            place,
            ..Visit::new(page, number)
        });
    }

    /// Shows another part of the page being shown. That is no step to go back.
    pub fn turn(&mut self, page: Page) {
        if let Some(visit) = self.stack_mut().last_mut() {
            visit.page = page;
        }
    }

    /// Goes back one page and returns where it was left. `flies` says that the cover the page was
    /// opened by flies home, so that nothing has to slide.
    pub fn back(&mut self, flies: bool) -> Option<Visit> {
        if !self.can_go_back() {
            return None;
        }
        let from = self.place();
        self.stack_mut().pop();
        self.step_back(from, flies);
        self.visit().cloned()
    }

    /// Puts the page now shown before the place that was left, unless a cover flies between them.
    fn step_back(&mut self, from: i16, flies: bool) {
        let past = self.place() - from;
        if past < 0 || flies {
            return;
        }
        for visit in self.stack_mut() {
            visit.place -= past + 1;
        }
    }

    /// Goes to a destination, or, from there, to its first page. Returns the visit now shown
    /// and whether anything changed. Settings belong to no destination, so they are not what is
    /// found on coming back. `flies` is that of [`Self::back`].
    pub fn go(&mut self, to: Destination, flies: bool) -> (Option<Visit>, bool) {
        while self.at != to && self.page().is_of_settings() {
            self.stack_mut().pop();
        }
        let changed = if self.at == to {
            let deep = self.can_go_back();
            let from = self.place();
            self.stack_mut().truncate(1);
            if deep {
                self.step_back(from, flies);
            }
            deep
        } else {
            self.at = to;
            true
        };
        (self.stack().last().cloned(), changed)
    }

    /// Every page on a way back, the one being shown first, then nearest first.
    pub fn pages(&self) -> impl Iterator<Item = &Page> {
        let others = self
            .stacks
            .iter()
            .filter(|stack| !std::ptr::eq(*stack, self.stack()));
        std::iter::once(self.stack())
            .chain(others)
            .flat_map(|stack| stack.iter().rev())
            .map(|visit| &visit.page)
    }
}
