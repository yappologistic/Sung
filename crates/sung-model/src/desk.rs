//! What a person can choose about the desktop, the library and the keyboard.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{Chord, Keys, Shortcut};

/// These choices together. One field of [`Settings`](crate::Settings).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a switch of its own in Settings"
)]
pub struct Desk {
    /// The keys that differ from the usual ones.
    #[serde(skip_serializing_if = "usual_keys")]
    pub keys: Arc<Keys>,
    /// The music goes on when the window is closed.
    pub background: bool,
    /// Ask before the window is closed while music plays.
    pub ask_closing: bool,
    /// Keep the computer from going to sleep by itself while music plays.
    pub awake: bool,
    /// Nothing moves for show while the computer runs on its battery.
    pub save_power: bool,
    /// Show the song that plays on Discord, as Listening to Sung.
    pub discord: bool,
    /// Stars from 1 to 5 can be given beside the heart, whatever a song is from.
    pub stars: bool,
    /// Songs their source calls explicit have a letter beside their name.
    pub mark_explicit: bool,
    /// The library is exported without what is chosen here.
    pub bare_export: bool,
    /// What every request goes through, as [`proxy_address`] writes it. It counts from the next
    /// start. What is written in the file and is no address stays, and then nothing goes out: it
    /// was meant to be one, and to go straight would tell this network what it was to be kept from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy: Option<Arc<str>>,
}

/// On a Mac a closed window ends no program, least of all one that plays.
const GOES_ON: bool = cfg!(target_os = "macos");

impl Default for Desk {
    fn default() -> Self {
        Self {
            keys: Arc::default(),
            background: GOES_ON,
            ask_closing: false,
            awake: false,
            save_power: false,
            discord: false,
            stars: false,
            mark_explicit: false,
            bare_export: false,
            proxy: None,
        }
    }
}

/// The longest address of a proxy that is taken.
const PROXY_LONGEST: usize = 300;

/// The address of a proxy as every program understands it, or `None` if this is not one. Without
/// a word about its kind it is one for HTTP.
pub fn proxy_address(typed: &str) -> Option<Arc<str>> {
    let typed = typed.trim().trim_end_matches('/');
    let (kind, rest) = typed.split_once("://").unwrap_or(("http", typed));
    let kind = kind.to_ascii_lowercase();
    let port = match &*kind {
        "http" => 80,
        "socks5" | "socks5h" => 1080,
        _ => return None,
    };
    // A password may hold an @, a host may not.
    let (who, place) = match rest.rsplit_once('@') {
        Some((who, place)) => (Some(who), place),
        None => (None, rest),
    };
    let (host, port) = match place.rsplit_once(':') {
        // An address of the newer kind stands in brackets, because it is full of colons.
        Some((host, digits)) if !digits.ends_with(']') => {
            let digits = Some(digits).filter(|it| it.bytes().all(|one| one.is_ascii_digit()));
            (host, digits?.parse::<u16>().ok().filter(|port| *port > 0)?)
        }
        _ => (place, port),
    };
    let is_named = |host: &str| {
        let plain = |one: u8| one.is_ascii_alphanumeric() || b"-._".contains(&one);
        !host.is_empty() && host.bytes().all(plain)
    };
    let is_newer = |host: &str| {
        let inner = host.strip_prefix('[').and_then(|it| it.strip_suffix(']'));
        inner.is_some_and(|inner| inner.parse::<std::net::Ipv6Addr>().is_ok())
    };
    let can_be_sent = |who: &str| {
        // The rest has no place in an address, and a program that cannot read one goes straight.
        let plain = |one: u8| one.is_ascii_graphic() && !b"/?#@\"<>[\\]^`{|}".contains(&one);
        !who.is_empty() && who.bytes().all(plain)
    };
    if !(is_named(host) || is_newer(host)) || !who.is_none_or(can_be_sent) {
        return None;
    }
    let who = who.map_or_default(|who| format!("{who}@"));
    let address = format!("{kind}://{who}{host}:{port}");
    (address.len() <= PROXY_LONGEST).then(|| address.into())
}

/// What is kept of an address that somebody wrote. If it is none it is still none afterwards.
fn kept_address(written: &str) -> Option<Arc<str>> {
    let written = written.trim();
    if written.is_empty() {
        return None;
    }
    Some(proxy_address(written).unwrap_or_else(|| {
        let mut kept: String = written
            .chars()
            .map(|one| if one.is_control() { '?' } else { one })
            .take(PROXY_LONGEST)
            .collect();
        // Cut short it could be another address.
        if written.chars().nth(PROXY_LONGEST).is_some() {
            kept.pop();
            kept.push('…');
        }
        kept.into()
    }))
}

fn usual_keys(keys: &Arc<Keys>) -> bool {
    keys.is_usual()
}

/// One of them being made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeskChoice {
    /// Gives a shortcut these keys, at most [`Keys::EACH`]. Whatever had one of them loses it.
    Keys(Shortcut, Vec<Chord>),
    /// Gives one its usual keys back, or all of them.
    UsualKeys(Option<Shortcut>),
    /// Whether the music goes on when the window is closed.
    Background(bool),
    /// Whether to ask before the window is closed while music plays.
    AskClosing(bool),
    /// Whether the computer stays awake while music plays.
    Awake(bool),
    /// Whether to save power on the battery.
    SavePower(bool),
    /// Whether the song that plays is shown on Discord.
    Discord(bool),
    /// Whether stars can be given.
    Stars(bool),
    /// Whether explicit songs are marked.
    MarkExplicit(bool),
    /// Whether the library is exported without the settings.
    BareExport(bool),
    /// What every request goes through from the next start on. With what is no address, nothing
    /// goes out.
    Proxy(Option<Arc<str>>),
}

impl Desk {
    /// Brings every number and every list within its limits.
    pub(crate) fn bounded(self) -> Self {
        Self {
            proxy: self.proxy.as_deref().and_then(kept_address),
            ..self
        }
    }

    pub(crate) fn apply(&mut self, choice: DeskChoice) {
        match choice {
            DeskChoice::Keys(shortcut, chords) => {
                Arc::make_mut(&mut self.keys).choose(shortcut, &chords);
            }
            DeskChoice::UsualKeys(shortcut) => Arc::make_mut(&mut self.keys).restore(shortcut),
            DeskChoice::Background(on) => self.background = on,
            DeskChoice::AskClosing(on) => self.ask_closing = on,
            DeskChoice::Awake(on) => self.awake = on,
            DeskChoice::SavePower(on) => self.save_power = on,
            DeskChoice::Discord(on) => self.discord = on,
            DeskChoice::Stars(on) => self.stars = on,
            DeskChoice::MarkExplicit(on) => self.mark_explicit = on,
            DeskChoice::BareExport(on) => self.bare_export = on,
            DeskChoice::Proxy(address) => {
                self.proxy = address.as_deref().and_then(kept_address);
            }
        }
    }
}
