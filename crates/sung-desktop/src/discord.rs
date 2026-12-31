//! What Sung shows on Discord: the song that plays, as a Listening activity, over Discord's own
//! connection on this computer. Nothing goes over the network, and no account is needed.
//!
//! The worker is a thread of its own, fed by the engine through a one-slot mailbox, so that a
//! Discord that is not there, or does not answer, never holds up a song or a window.

mod activity;
mod ipc;
mod pace;
mod worker;

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::Mutex;
use sung_model::Snapshot;

use activity::Ask;
use worker::{Mailbox, Timing};

/// Sung's own application on Discord. Its owner registers it in the Developer Portal and puts the
/// numeric Application ID here; until then the setting stays hidden. `SUNG_DISCORD_APP_ID`
/// overrides it for a try without building it in.
const APPLICATION_ID: &str = "";
/// The variable that names a Discord application at a start.
const VARIABLE: &str = "SUNG_DISCORD_APP_ID";
/// The longest application id that is believed. Discord's are numbers of up to twenty digits.
const LONGEST: usize = 32;

/// What Sung needs to show the song on Discord: the application it appears under, and the places
/// where Discord's socket may be, in the order they are tried.
#[derive(Clone, Debug)]
pub struct Discord {
    pub(super) app: Arc<str>,
    pub(super) places: Arc<[PathBuf]>,
}

impl Discord {
    /// Looks for a Discord application: the one built into Sung, or the one `var` gives as
    /// `SUNG_DISCORD_APP_ID`. `None` when there is none, or what is there is no number.
    pub fn find(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let given = var(VARIABLE)
            .and_then(|value| value.into_string().ok())
            .map(|value| value.trim().to_owned())
            .filter(|value| is_app(value));
        let app = match given {
            Some(app) => app,
            None if is_app(APPLICATION_ID) => APPLICATION_ID.to_owned(),
            _ => return None,
        };
        let places = places(&var);
        (!places.is_empty()).then(|| Self {
            app: app.into(),
            places: places.into(),
        })
    }
}

fn is_app(value: &str) -> bool {
    !value.is_empty() && value.len() <= LONGEST && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// Where Discord may be. Windows has named pipes; elsewhere sockets in the folder of the session,
/// and in the folders that the Flatpak and Snap packages of Discord use.
#[cfg(windows)]
fn places(_var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    (0..=9)
        .map(|n| PathBuf::from(format!(r"\\?\pipe\discord-ipc-{n}")))
        .collect()
}

#[cfg(unix)]
fn places(var: &impl Fn(&str) -> Option<OsString>) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    for name in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        if let Some(dir) = var(name).filter(|dir| !dir.is_empty()) {
            bases.push(PathBuf::from(dir));
        }
    }
    bases.push(PathBuf::from("/tmp"));
    let mut places: Vec<PathBuf> = Vec::new();
    let mut add = |base: &PathBuf| {
        for n in 0..=9 {
            let place = base.join(format!("discord-ipc-{n}"));
            if !places.contains(&place) {
                places.push(place);
            }
        }
    };
    for base in &bases {
        add(base);
    }
    if let Some(xdg) = var("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
    {
        for under in [
            "app/com.discordapp.Discord",
            "snap.discord",
            "snap.discord-canary",
        ] {
            add(&xdg.join(under));
        }
    }
    places
}

/// The worker that keeps Discord up to date while the setting is on. Clones share it; dropping
/// the last one ends the worker and waits until it has said goodbye.
#[derive(Clone, Debug)]
pub struct Chat(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    mail: Arc<Mailbox>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Chat {
    /// Starts the worker for `discord`. It does nothing until the setting is turned on.
    pub fn start(discord: Discord) -> io::Result<Self> {
        let mail = Arc::new(Mailbox::default());
        let mine = Arc::clone(&mail);
        let thread = std::thread::Builder::new()
            .name("discord".into())
            .spawn(move || worker::run(&discord, &mine, Timing::USUAL, ipc::open))?;
        Ok(Self(Arc::new(Inner {
            mail,
            thread: Mutex::new(Some(thread)),
        })))
    }

    /// Leaves the newest state for the worker. Never waits for Discord.
    pub fn look(&self, now: &Snapshot) {
        self.0.mail.put(Ask::of(now));
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.mail.close();
        if let Some(thread) = self.thread.lock().take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn an_application_is_a_number_and_surrounding_space_does_not_count() {
        for good in ["1", "123456789012345678", " 123456789012345678 "] {
            let found = Discord::find(env(&[(VARIABLE, good)])).unwrap();
            assert_eq!(&*found.app, good.trim());
        }
        let built_in = is_app(APPLICATION_ID).then_some(APPLICATION_ID);
        for bad in ["", "   ", "abc", "123456789012345678901234567890123"] {
            let found = Discord::find(env(&[(VARIABLE, bad)]));
            assert_eq!(
                found.as_ref().map(|one| one.app.as_ref()),
                built_in,
                "{bad}"
            );
        }
        let found = Discord::find(env(&[]));
        assert_eq!(found.as_ref().map(|one| one.app.as_ref()), built_in);
    }

    #[test]
    fn discord_is_looked_for_where_its_package_puts_it() {
        let found = Discord::find(env(&[
            (VARIABLE, "1234"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("TMPDIR", "/tmp/one"),
        ]))
        .unwrap();
        let places = &found.places;
        let has = |place: &str| places.iter().any(|one| one == &PathBuf::from(place));
        #[cfg(windows)]
        {
            assert_eq!(places.len(), 10);
            assert!(has(r"\\?\pipe\discord-ipc-0"));
            assert!(has(r"\\?\pipe\discord-ipc-9"));
        }
        #[cfg(unix)]
        {
            assert!(places.len() <= 10 * 6);
            assert!(has("/run/user/1000/discord-ipc-0"));
            assert!(has("/run/user/1000/discord-ipc-9"));
            assert!(has("/tmp/one/discord-ipc-0"));
            assert!(has("/tmp/discord-ipc-0"));
            assert!(has(
                "/run/user/1000/app/com.discordapp.Discord/discord-ipc-0"
            ));
            assert!(has("/run/user/1000/snap.discord/discord-ipc-0"));
            assert!(has("/run/user/1000/snap.discord-canary/discord-ipc-9"));
            assert_eq!(
                places
                    .iter()
                    .filter(|one| **one == std::path::Path::new("/run/user/1000/discord-ipc-0"))
                    .count(),
                1
            );
        }
    }
}
