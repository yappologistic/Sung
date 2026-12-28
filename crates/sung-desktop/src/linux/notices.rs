//! Says in a notification of the desktop which song has begun, or why there is no window, as
//! <https://specifications.freedesktop.org/notification-spec/latest/> has it.

use std::collections::HashMap;
use std::sync::mpsc::channel;

use sung_model::Status;
use zbus::{Connection, Variant, block_on};

use super::metadata::track_id;
use super::mpris::{ANSWER, join};
use crate::identity::Identity;
use crate::view::{View, file_address};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// How long it stays, in milliseconds.
const STAYS: i32 = 5_000;
/// The longest line, in letters. Nobody reads more of a title in five seconds.
const LETTERS: usize = 200;

/// Remembers what was said.
#[derive(Debug, Default)]
pub(crate) struct Notices {
    /// The row of the queue it was about, and also one that nobody was told of.
    last: Option<String>,
    /// The notification, which the next one takes the place of. 0 is none.
    id: u32,
}

impl Notices {
    /// Says what plays if another song has begun and that is wanted.
    pub(crate) async fn look(&mut self, bus: &Connection, who: Identity, now: &View) {
        let shown = &now.snapshot;
        if shown.player.status != Status::Playing {
            return;
        }
        let Some(track) = &shown.player.track else {
            return;
        };
        let row = track_id(now);
        if self.last.as_ref() == Some(&row) {
            return;
        }
        // The song that plays while they are turned on, or while private listening ends, is
        // nothing new.
        self.last = Some(row);
        if !shown.notifications || shown.player.private {
            return;
        }
        let mut hints = HashMap::from([
            ("desktop-entry", Variant::from(who.desktop_entry)),
            ("transient", Variant::from(true)),
            ("suppress-sound", Variant::from(true)),
            // Low: it does not come up over a film.
            ("urgency", Variant::from(0_u8)),
        ]);
        if let Some(art) = &now.art {
            hints.insert("image-path", Variant::from(file_address(art)));
        }
        let title = short(&track.title);
        let artist = plain(&track.artist_line());
        let actions: &[&str] = &[];
        let what = (
            who.name,
            self.id,
            who.desktop_entry,
            title,
            artist,
            actions,
            hints,
            STAYS,
        );
        // Without a program that shows them there is nothing to say.
        self.id = match notify(bus, &what).await {
            Ok(answer) => answer.body().deserialize().unwrap_or(0),
            Err(_) => 0,
        };
    }
}

/// Says `title` and `body` on the session bus, or on the one at `address`, for a program that ends
/// before it has a window to say it in. It stays as long as the desktop keeps such things. Returns
/// whether it was said, after two seconds at the latest.
pub fn tell(who: Identity, address: Option<&str>, title: &str, body: &str) -> bool {
    let address = address.map(str::to_owned);
    let (title, body) = (short(title), plain(body));
    let (done, answer) = channel();
    // A bus may take the call and say nothing, and only a call on it has a limit, not joining it.
    // The thread ends with the program then.
    let thread = std::thread::Builder::new().name("last words".into());
    let thread = thread.spawn(move || {
        let said: zbus::Result<_> = block_on(async {
            let bus = join(address.as_deref()).build().await?;
            let actions: &[&str] = &[];
            let hints = HashMap::from([("desktop-entry", Variant::from(who.desktop_entry))]);
            let icon = who.desktop_entry;
            // -1 leaves to the desktop how long it stays.
            let what = (who.name, 0_u32, icon, title, body, actions, hints, -1_i32);
            notify(&bus, &what).await
        });
        let _ = done.send(said.is_ok());
    });
    thread.is_ok() && answer.recv_timeout(ANSWER).unwrap_or(false)
}

/// Asks the program that shows notifications for one.
async fn notify(
    bus: &Connection,
    what: &(impl serde::Serialize + zbus::DynamicType),
) -> zbus::Result<zbus::Message> {
    bus.call_method(Some(NAME), PATH, Some(NAME), "Notify", what)
        .await
}

/// The body of a notification may hold tags, so what looks like one has to be told from them.
fn plain(text: &str) -> String {
    short(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn short(text: &str) -> String {
    text.chars().take(LETTERS).collect()
}
