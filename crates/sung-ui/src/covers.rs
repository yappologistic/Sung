//! Where covers come from and how many are kept.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Deref;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::{Image, ImageCache, ImageError, Live, Waker};

use crate::early::{Early, Wanted};

/// Gets the file behind an address. Called on a worker thread with the pixels wanted and the
/// most bytes the answer may have. It may block. The error is a sentence for a log.
pub type Fetch = Arc<dyn Fn(&str, u32, usize) -> Result<Arc<[u8]>, String> + Send + Sync>;

/// Pictures kept after nothing draws them any more, so a list scrolled back does not flash.
/// The largest cover in a list is 200 points, 625 KiB decoded at twice the scale, and a row's
/// is 36 KiB, so the worst mix of these stays under 60 MiB and the usual one under 8.
const RECENT: usize = 96;

/// How many are asked for ahead of a page at once. The page that is shown keeps the other half of
/// [`RECENT`].
const AHEAD: usize = RECENT / 2;

/// How many pictures may fail before no more are fetched for another day: there may be no network.
const FAILURES: usize = 3;

/// How many of [`RECENT`] may be larger than any in a list. Each is up to 5 MiB at twice the scale,
/// and only the song that is on and the ones beside it are gone back to.
const RECENT_LARGE: usize = 4;

/// The most all of them may hold, decoded. At twice the scale the two counts above stay under it
/// by themselves. An interface drawn twice as large on such a screen has four times the pixels.
const RECENT_BYTES: usize = 80 << 20;

/// The largest cover in a list.
const LISTED: f32 = 200.0;

/// The longest side, in pixels, of a picture that Rune puts on a page shared with others and
/// uploads within the frame that first shows it (`rune_image::STANDALONE_IMAGE_THRESHOLD`).
/// A larger one is uploaded beside the frames, and drawn as nothing until that is done.
const SHARED: u32 = 512;

/// The largest cover, in points, that is always left to the frame that first shows it. That costs
/// next to nothing for these, and half a millisecond for each larger one, so a shelf that is
/// scrolled fast would stutter. The larger ones are sent ahead, beside the frames.
const IN_FRAME: f32 = 112.0;

/// How long a picture that is decoded waits for its texture. A graphics card takes a few
/// milliseconds. One that takes longer than this is gone: the window may begin on a card and go on
/// without, as it does where the only one is a program (`rune::CpuFirst`), and then nothing says
/// so. The picture is drawn all the same.
const PATIENCE: Duration = Duration::from_millis(500);

/// Loads covers off the interface thread, at the size they are drawn.
///
/// A picture lives as long as an element draws it, and up to 96 of them, or 80 MiB, a little
/// longer.
/// Everything else is let go, however far a list is scrolled.
pub struct Covers {
    cache: ImageCache,
    fetch: Fetch,
    recent: RefCell<VecDeque<Kept>>,
    coming: RefCell<Vec<Coming>>,
    card: RefCell<Card>,
    early: Early,
    errand: RefCell<Errand>,
}

/// Whether the thread that [`Covers::fetch`] started is to go on. Letting go of this ends it after
/// the picture it is at.
#[derive(Default)]
struct Errand(Arc<AtomicBool>);

impl Drop for Errand {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Whether pictures can be sent to a graphics card ahead of the frame that shows them.
enum Card {
    /// Nothing was sent yet.
    Unknown,
    /// The first picture was sent. In the window's first moments, and where there is no card, it
    /// does not get there.
    Tried(Image),
    /// This one did not get there in time, so none waits for that until it has.
    Gone(Image),
    Found,
}

impl Card {
    fn try_with(&mut self, image: &Image) {
        if matches!(self, Self::Unknown) {
            *self = Self::Tried(image.clone());
        }
    }

    fn look(&mut self) {
        if let Self::Tried(image) | Self::Gone(image) = self {
            image.warm();
            if image.is_resident() {
                *self = Self::Found;
            }
        }
    }
}

/// A picture that was asked for and cannot be drawn yet.
struct Coming {
    image: Image,
    /// Whether it is sent to the card ahead of the frame that shows it.
    ahead: bool,
    /// Since when it lacks only its texture.
    since: Option<Instant>,
    /// How much of it is seen: nothing until it is here.
    seen: Live<f32>,
    /// Whether something else than its opacity depends on it, so the view is built again for it.
    told: bool,
}

impl Coming {
    /// Whether it can be drawn whole from the next frame on. One that lacks only its texture is
    /// sent for it; one that is on its way is not sent twice.
    fn is_here(&self) -> bool {
        if !self.is_whole() {
            return false;
        }
        if self.waits_for_card() && !self.image.is_resident() {
            self.image.warm();
            return false;
        }
        true
    }

    /// The same, where the `card` may have gone.
    fn is_here_with(&self, card: &Card) -> bool {
        self.is_here() || matches!(card, Card::Gone(_)) && self.is_whole()
    }

    /// Whether it is decoded.
    fn is_whole(&self) -> bool {
        self.image.is_ready() && self.image.error().is_none()
    }

    fn waits_for_card(&self) -> bool {
        let size = self.image.size();
        self.ahead || size.is_some_and(|[w, h]| w.max(h) > SHARED)
    }

    /// When it is drawn at the latest, if it lacks only its texture `now`.
    fn due(&mut self, now: Instant) -> Option<Instant> {
        let begins = self.since.or_else(|| self.is_whole().then_some(now));
        self.since = begins;
        Some(begins? + PATIENCE)
    }
}

/// A picture, and whether it was there when it was asked for.
#[derive(Clone)]
pub struct Picture {
    image: Image,
    here: bool,
    seen: Option<Live<f32>>,
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Picture")
            .field("here", &self.here)
            .finish_non_exhaustive()
    }
}

impl Picture {
    /// Whether it is drawn from the next frame on, and not as nothing for a while longer. If not,
    /// [`Covers::arrived`] says when to ask for it again.
    pub fn is_here(&self) -> bool {
        self.here
    }

    /// How much of it is to be seen, for one that is on its way: nothing, and all of it from the
    /// moment it is here, without the view being built again.
    pub(crate) fn seen(&self) -> Option<&Live<f32>> {
        self.seen.as_ref()
    }
}

impl Deref for Picture {
    type Target = Image;

    fn deref(&self) -> &Image {
        &self.image
    }
}

/// A picture that is kept.
struct Kept {
    image: Image,
    /// Whether it is larger than any in a list.
    large: bool,
    /// What it holds once it is decoded, if its file is as large as the place asks.
    bytes: usize,
}

impl fmt::Debug for Covers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Covers")
            .field("recent", &self.recent.borrow().len())
            .finish_non_exhaustive()
    }
}

impl Covers {
    /// Loads through `fetch`. `waker` is called when a picture is ready to be drawn.
    ///
    /// Rune can keep textures off screen within a budget. That is left off: with one a picture
    /// counts as ready only once a graphics card has a copy of it 64 pixels wide, so a window that
    /// has just opened shows empty places, and then soft pictures before sharp ones.
    pub fn new(waker: Waker, fetch: Fetch) -> Self {
        Self {
            cache: ImageCache::new(waker),
            fetch,
            recent: RefCell::new(VecDeque::with_capacity(RECENT)),
            coming: RefCell::default(),
            card: RefCell::new(Card::Unknown),
            early: Early::default(),
            errand: RefCell::default(),
        }
    }

    /// The picture at `address` for a square of `points` on a screen of `scale`.
    pub fn get(&self, address: &str, points: f32, scale: f32) -> Picture {
        let picture = self.once(address, points, scale);
        self.keep(&picture, points, scale);
        picture
    }

    /// The same for a [`Cover`](crate::Cover), where nothing else depends on whether it is here. It
    /// shows itself, so nothing is built again when the picture arrives: down a long list hundreds
    /// do, and each time would cost more than the frame it falls in.
    pub fn quiet(&self, address: &str, points: f32, scale: f32) -> Picture {
        let picture = self.ask(address, points, scale, false);
        self.keep(&picture, points, scale);
        picture
    }

    /// Asks for the pictures of a page that comes next, the ones it begins with first, so that they
    /// are there or on their way when it is drawn. Each is for a square of `points` on a screen of
    /// `scale`, as [`Self::get`] will ask. Nothing has to be built again when they arrive. More than
    /// 48 are left for the page to ask for.
    pub fn ahead<'a>(&self, addresses: impl IntoIterator<Item = &'a str>, points: f32, scale: f32) {
        let first: Vec<&str> = addresses.into_iter().take(AHEAD).collect();
        // Rune loads the newest first, so that a list that is scrolled fast shows what it stops at.
        for address in first.into_iter().rev() {
            self.keep(&self.request(address, points, scale), points, scale);
        }
    }

    /// Has the files of pictures fetched, so that they are on the disk when somebody asks for them
    /// another day: the last list first, and each from its beginning. They come one after the other
    /// on a thread of their own, and nothing is decoded or kept in memory. What was asked for this
    /// way before is given up.
    pub fn fetch<L>(&self, wanted: L, scale: f32)
    where
        L: IntoIterator<Item = (Vec<Arc<str>>, f32), IntoIter: DoubleEndedIterator>,
    {
        let mut pictures: Vec<(Arc<str>, u32)> = Vec::new();
        for (addresses, points) in wanted.into_iter().rev() {
            let pixels = side(bucket(points), scale);
            pictures.extend(addresses.into_iter().map(|address| (address, pixels)));
        }
        pictures.truncate(RECENT);
        let errand = Errand::default();
        let (is_over, fetch) = (Arc::clone(&errand.0), Arc::clone(&self.fetch));
        self.errand.replace(errand);
        let most = usize::try_from(self.cache.default_limits().max_encoded_bytes());
        let most = most.unwrap_or(usize::MAX);
        // Without the thread they are fetched when they are asked for, as any others.
        let _ = std::thread::Builder::new()
            .name("covers".into())
            .spawn(move || {
                let mut failures = 0;
                for (address, pixels) in pictures {
                    if is_over.load(Ordering::Relaxed) || failures == FAILURES {
                        return;
                    }
                    failures += usize::from(fetch(&address, pixels, most).is_err());
                }
            });
    }

    fn keep(&self, image: &Image, points: f32, scale: f32) {
        let mut recent = self.recent.borrow_mut();
        if let Some(at) = recent.iter().position(|kept| kept.image.id() == image.id()) {
            recent.remove(at);
        }
        if image.error().is_none() {
            let large = points > LISTED;
            if large && recent.iter().filter(|kept| kept.large).count() == RECENT_LARGE {
                let oldest = recent.iter().position(|kept| kept.large);
                oldest.and_then(|at| recent.remove(at));
            }
            let bytes = 4 * (side(bucket(points), scale) as usize).pow(2);
            let mut held = bytes + recent.iter().map(|kept| kept.bytes).sum::<usize>();
            while recent.len() == RECENT || held > RECENT_BYTES {
                let Some(oldest) = recent.pop_front() else {
                    break;
                };
                held -= oldest.bytes;
            }
            recent.push_back(Kept {
                image: image.clone(),
                large,
                bytes,
            });
        }
    }

    /// The same without keeping it any longer than it is drawn, for one as large as the window.
    pub fn once(&self, address: &str, points: f32, scale: f32) -> Picture {
        self.ask(address, points, scale, true)
    }

    fn ask(&self, address: &str, points: f32, scale: f32, told: bool) -> Picture {
        let image = self.request(address, points, scale);
        let (here, seen) = self.look(&image, bucket(points), told);
        Picture { image, here, seen }
    }

    fn request(&self, address: &str, points: f32, scale: f32) -> Image {
        let points = bucket(points);
        let pixels = side(points, scale);
        let most = usize::try_from(self.cache.default_limits().max_encoded_bytes());
        let most = most.unwrap_or(usize::MAX);
        let file = Arc::new(Wanted::new(address, pixels, most, &self.fetch));
        // A picture that was asked for before lets go of this at once.
        let wanted = Arc::downgrade(&file);
        let image = self
            .cache
            .fetch_keyed_scaled(key(address), points, scale, move |_| {
                file.file().map_err(ImageError)
            });
        self.early.begin(&wanted);
        image
    }

    /// Whether `image` is here, and how much of it is seen if that is not simply all of it.
    fn look(&self, image: &Image, points: f32, told: bool) -> (bool, Option<Live<f32>>) {
        if image.error().is_some() {
            return (false, None);
        }
        let mut coming = self.coming.borrow_mut();
        let known = coming.iter_mut().find(|one| one.image.id() == image.id());
        if let Some(coming) = known {
            coming.told |= told;
            let here = coming.is_here_with(&self.card.borrow());
            if here {
                coming.seen.set(1.0);
            }
            return (here, Some(coming.seen.clone()));
        }
        // One that is decoded already is shown at once, though its texture may have been let go.
        let ahead =
            !image.is_ready() && points > IN_FRAME && matches!(*self.card.borrow(), Card::Found);
        if ahead {
            image.warm();
        }
        let one = Coming {
            image: image.clone(),
            ahead,
            since: None,
            seen: Live::new(0.0),
            told,
        };
        if one.is_here_with(&self.card.borrow()) {
            return (true, None);
        }
        let seen = one.seen.clone();
        if one.image.error().is_none() {
            coming.push(one);
        }
        (false, Some(seen))
    }

    /// Whether what shows a picture has to be built again, because one that was asked for has
    /// arrived or failed since the last call. One that is [`quiet`](Self::quiet) comes in without.
    pub fn arrived(&self, now: Instant) -> bool {
        let (mut told, mut failed) = (false, false);
        self.coming.borrow_mut().retain_mut(|coming| {
            let mut card = self.card.borrow_mut();
            if coming.due(now).is_some_and(|due| now >= due) && !coming.is_here() {
                *card = Card::Gone(coming.image.clone());
            }
            if coming.is_here_with(&card) {
                card.try_with(&coming.image);
                coming.seen.set(1.0);
                told |= coming.told;
                return false;
            }
            let fails = coming.image.error().is_some();
            failed |= fails;
            !fails
        });
        self.card.borrow_mut().look();
        if failed {
            // Once nothing draws a failure any more, asking again tries again.
            let mut recent = self.recent.borrow_mut();
            recent.retain(|kept| kept.image.error().is_none());
        }
        told | failed
    }

    /// How long until [`Self::arrived`] has something to say even if nothing wakes the window.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        let mut coming = self.coming.borrow_mut();
        let first = coming.iter_mut().filter_map(|one| one.due(now)).min()?;
        Some(first.saturating_duration_since(now))
    }

    /// How many pictures are kept beyond the ones being drawn.
    pub fn kept(&self) -> usize {
        self.recent.borrow().len()
    }
}

/// The size a cover of `points` is loaded at. A few sizes shared by many places mean one file is
/// decoded once for a row, the player and a menu.
fn bucket(points: f32) -> f32 {
    const SIZES: [f32; 5] = [48.0, 112.0, 200.0, 320.0, 480.0];
    SIZES
        .into_iter()
        .find(|size| points <= *size)
        .unwrap_or(points)
}

/// The side of a picture for a place of `points`, in pixels.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cover's side is a few thousand pixels at most"
)]
fn side(points: f32, scale: f32) -> u32 {
    (points * scale).ceil() as u32
}

fn key(address: &str) -> [u8; 32] {
    let mut out = [0; 32];
    for (salt, part) in (0_u64..).zip(out.as_chunks_mut::<8>().0) {
        let mut hasher = DefaultHasher::new();
        salt.hash(&mut hasher);
        address.hash(&mut hasher);
        *part = hasher.finish().to_le_bytes();
    }
    out
}
