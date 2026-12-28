//! Says in a notification of the system which song has begun.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use sung_model::Track;
#[cfg(windows)]
use sung_native::toast::Toasts;

use super::presence::Ask;
#[cfg(target_os = "macos")]
use super::toast::Toasts;
use crate::identity::Identity;
use crate::order::Wish;
use crate::saying::{Begun, short};
use crate::view::View;

/// How long it is kept. The system decides how much of that it is seen.
const STAYS: Duration = Duration::from_secs(5);

/// Remembers what was said.
pub(super) struct Notices {
    begun: Begun,
    who: Identity,
    wish: Ask,
    /// From the first one on.
    toasts: Option<Toasts>,
}

impl Notices {
    pub(super) fn new(who: Identity, wish: Ask) -> Self {
        Self {
            begun: Begun::default(),
            who,
            wish,
            toasts: None,
        }
    }

    /// Says what plays if another song has begun and that is wanted.
    pub(super) fn look(&mut self, now: &View) {
        if let Some(track) = self.begun.song(now) {
            // Where the system shows none there is nothing to say.
            let _ = self.say(track, now);
        }
    }

    fn say(&mut self, track: &Track, now: &View) -> io::Result<()> {
        let toasts = match &mut self.toasts {
            Some(toasts) => toasts,
            none => {
                let wish = Arc::clone(&self.wish);
                let pressed = move || wish(Wish::Open(None));
                none.insert(Toasts::new(self.who.desktop_entry, pressed)?)
            }
        };
        let cover = now.art.as_deref();
        #[cfg(windows)]
        let cover = cover.map(crate::view::file_address);
        #[cfg(windows)]
        let cover = cover.as_deref();
        let (title, artist) = (short(&track.title), short(&track.artist_line()));
        toasts.show(&title, &artist, cover, STAYS)
    }
}
