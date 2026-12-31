//! The way out of this network that every request takes, where there is no other: a proxy. It is
//! told to everything through the environment, helper programs included, which is why it counts
//! from the next start.

use std::borrow::Cow;
use std::ffi::OsString;

use rune::{El, HasPopup, TextEdit, Tx};
use sung_language::{mark, tr};
use sung_model::{Command, DeskChoice, Setting, proxy_address};
use sung_state::Way;
use sung_ui::{Button, Look, TextField, dialog};

use crate::App;
use crate::app::Overlay;
use crate::settings::{Entry, entry};

/// The name of the setting.
pub(crate) const TITLE: &str = mark!("Proxy");

/// Every name under which programs look for one.
const NAMES: [&str; 6] = [
    "ALL_PROXY",
    "all_proxy",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
];
/// What stays on this computer goes straight.
const HERE: &str = "localhost,127.0.0.1,::1";
/// Where nobody answers. No program goes past a proxy that is not there, but all of them go
/// straight if they are told something that is no address.
const NOWHERE: &str = "http://127.0.0.1:1";

/// What to add to the environment so that every request goes that way, or none goes out if it is
/// blocked. `var` looks up a variable. Nothing if the program has begun with it already.
pub fn proxied(var: impl Fn(&str) -> Option<OsString>, way: &Way) -> Vec<(&'static str, OsString)> {
    let address = &*match way {
        Way::Straight => return Vec::new(),
        Way::Through(address) => named(address),
        Way::Blocked => NOWHERE.into(),
    };
    if NAMES
        .iter()
        .all(|name| var(name).is_some_and(|it| it == address))
    {
        return Vec::new();
    }
    let straight = ["NO_PROXY", "no_proxy"].map(|name| {
        // What this network may be asked directly counts only beside a proxy that works.
        let before = var(name).filter(|before| !before.is_empty() && *way != Way::Blocked);
        let all = before.map_or_else(
            || HERE.into(),
            |mut before| {
                before.push(",");
                before.push(HERE);
                before
            },
        );
        (name, all)
    });
    let through = NAMES.map(|name| (name, address.into()));
    through.into_iter().chain(straight).collect()
}

/// The same address, told in a way that has the proxy look up names. Under `socks5` programs look
/// them up here, which tells this network what is asked for and may find an address of a kind that
/// the proxy cannot reach.
fn named(address: &str) -> Cow<'_, str> {
    address.strip_prefix("socks5://").map_or_else(
        || address.into(),
        |place| format!("socks5h://{place}").into(),
    )
}

/// An address without the name and the password that may be in it.
fn plain(address: &str) -> String {
    match (address.split_once("://"), address.rsplit_once('@')) {
        (Some((kind, _)), Some((_, place))) => format!("{kind}://{place}"),
        _ => address.to_owned(),
    }
}

/// The row in Settings.
pub(crate) fn setting(app: &App) -> Entry {
    let proxy = app.now.settings.desk.proxy.clone();
    let detail = proxy.as_deref().map_or_else(
        || tr!("None: every request goes straight").to_owned(),
        |address| {
            // What is no address may still hold a password.
            proxy_address(address).map_or_else(
                || tr!("This is no address, so nothing is asked of the internet").to_owned(),
                |address| tr!("{address} for every request", address = plain(&address)),
            )
        },
    );
    let change = Button::new(&app.theme(), "change proxy", tr!("Change"), Look::Tonal)
        .build()
        .has_popup(HasPopup::Dialog)
        .on_press(move |app: &mut App| {
            let edit = TextEdit::new(proxy.as_deref().unwrap_or_default());
            app.overlay = Some(Overlay::Proxy(Box::new(edit)));
        });
    entry(&app.theme(), TITLE, Some(&detail), change)
}

/// The dialog that asks for its address.
pub(crate) fn draw(app: &App, edit: &TextEdit) -> El {
    let t = &app.theme();
    let is_sound = edit.text.trim().is_empty() || proxy_address(&edit.text).is_some();
    let field = TextField::new(t, "proxy", tr!("Address"), edit)
        .first()
        .help(tr!(
            "As in socks5://10.0.0.2:1080, or nothing for none. From the next start of Sung."
        ));
    let field = field.wired(|input| {
        input
            .max_len(300)
            .on_edit_opt(|app: &mut App| match &mut app.overlay {
                Some(Overlay::Proxy(edit)) => Some(&mut **edit),
                _ => None,
            })
            .on_submit(|app: &mut App, _: &mut Tx| app.go_through())
    });
    let save = Button::new(t, "save proxy", tr!("Save"), Look::Filled)
        .enabled(is_sound)
        .build();
    let save = if is_sound {
        save.on_press(App::go_through)
    } else {
        save
    };
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr(TITLE), field.build(), vec![cancel, save])
        .modal(true, |app: &mut App| app.overlay = None)
}

impl App {
    /// Keeps what was typed. What is no address leaves the dialog open.
    fn go_through(&mut self) {
        let Some(Overlay::Proxy(edit)) = &self.overlay else {
            return;
        };
        let address = proxy_address(&edit.text);
        if address.is_some() || edit.text.trim().is_empty() {
            self.overlay = None;
            self.send(Command::Set(Setting::Desk(DeskChoice::Proxy(address))));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn everything_is_told_the_way_once() {
        let nothing = |_: &str| None;
        assert_eq!(proxied(nothing, &Way::Straight), []);
        let through = |address: &str| Way::Through(address.into());
        let way = &through("socks5://ann:pw@10.0.0.2:1080");
        let own = |name: &str| (name == "NO_PROXY").then(|| "music.home".into());
        let added = proxied(own, way);
        let told: HashMap<_, _> = added.iter().cloned().collect();
        for name in NAMES {
            assert_eq!(told[name], "socks5h://ann:pw@10.0.0.2:1080", "{name}");
        }
        assert_eq!(told["NO_PROXY"], "music.home,localhost,127.0.0.1,::1");
        assert_eq!(told["no_proxy"], HERE);
        // Begun again with it, there is nothing left to do.
        let var = |name: &str| told.get(name).cloned();
        assert_eq!(proxied(var, way), []);
        // Another way does count, and is told as it is.
        let other = proxied(var, &through("http://10.0.0.3:80"));
        assert_eq!(other[0], ("ALL_PROXY", "http://10.0.0.3:80".into()));
    }

    /// Everything is told of a proxy that is not there, also what may go straight otherwise.
    #[test]
    fn nothing_goes_out_if_the_way_is_not_known() {
        let own = |name: &str| (name == "NO_PROXY").then(|| "*".into());
        let told: HashMap<_, _> = proxied(own, &Way::Blocked).into_iter().collect();
        for name in NAMES {
            assert_eq!(told[name], NOWHERE, "{name}");
        }
        assert_eq!(
            (&told["NO_PROXY"], &told["no_proxy"]),
            (&HERE.into(), &HERE.into())
        );
        assert_eq!(
            proxied(|name: &str| told.get(name).cloned(), &Way::Blocked),
            []
        );
    }

    #[test]
    fn a_password_is_not_shown() {
        assert_eq!(
            plain("socks5://ann:p@w@10.0.0.2:1080"),
            "socks5://10.0.0.2:1080"
        );
        assert_eq!(plain("http://10.0.0.2:80"), "http://10.0.0.2:80");
    }
}
