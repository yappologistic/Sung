//! What a person connects: a music server, Apple Music through Cider, and `ListenBrainz`. One
//! dialog for all of them. It asks for what the thing needs, and once that works it says so and
//! shows what can be chosen there.

use std::sync::Arc;

use rune::{El, TextEdit, Tx, col};
use sung_model::{Cider, Command, Link, Listens, Secret, ServerQuality, Setting, Source};
use sung_theme::{Theme, space, type_scale};
use sung_ui::{Button, Look, TextField, dialog, loading, paragraph, segmented, switch};

use crate::App;
use crate::app::Overlay;
use crate::search::put;
use crate::words;

/// What is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The person's own server.
    Server,
    /// Apple Music.
    Cider,
    /// Where listens are reported to.
    Listens,
}

impl Kind {
    /// What a source is connected with.
    pub(crate) fn of(source: Source) -> Self {
        if source == Source::AppleMusic {
            Self::Cider
        } else {
            Self::Server
        }
    }

    /// What it is called.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Server => "Music server",
            Self::Cider => "Apple Music",
            Self::Listens => "ListenBrainz",
        }
    }
}

/// What was typed. It is forgotten with the dialog.
#[derive(Debug)]
pub(crate) struct Form {
    kind: Kind,
    /// Which sort of server.
    source: Source,
    address: TextEdit,
    user: TextEdit,
    /// A password or a token.
    secret: TextEdit,
}

/// The fields of it.
#[derive(Clone, Copy, Debug)]
enum Part {
    Address,
    User,
    Secret,
}

impl Form {
    fn part(&mut self, part: Part) -> &mut TextEdit {
        match part {
            Part::Address => &mut self.address,
            Part::User => &mut self.user,
            Part::Secret => &mut self.secret,
        }
    }
}

/// An address as it was typed, with what it has to begin with if that was left out. A name in the
/// house or a number is hardly ever reached by `https`, and a name out in the world should not be
/// told a password without it.
fn address(typed: &str) -> Arc<str> {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() || typed.contains("://") {
        return typed.into();
    }
    let host = typed.split(['/', ':']).next().unwrap_or_default();
    let number = |part: &str| part.parse::<u8>().is_ok();
    let near = !host.contains('.')
        || host.split('.').all(number)
        || [".local", ".lan", ".home"]
            .iter()
            .any(|end| host.ends_with(end));
    format!("{}://{typed}", if near { "http" } else { "https" }).into()
}

/// What is wrong with a connection and what helps, if something is.
pub(crate) fn trouble(app: &App, kind: Kind, link: &Link) -> Option<(String, Option<String>)> {
    let sources = &app.now.sources;
    let name = match kind {
        Kind::Server => app.source_name(sources.server.source),
        Kind::Cider => "Cider".to_owned(),
        Kind::Listens => kind.title().to_owned(),
    };
    match link {
        Link::Off | Link::Connecting | Link::Ready => None,
        Link::Absent => Some((
            format!("{name} does not answer"),
            (kind == Kind::Cider).then(|| "Open Cider, and it goes on by itself.".to_owned()),
        )),
        Link::Refused => Some((
            match kind {
                Kind::Server => "Wrong name or password".to_owned(),
                Kind::Cider if !sources.cider.has_token => "Cider asks for a token".to_owned(),
                Kind::Cider | Kind::Listens => format!("{name} refused the token"),
            },
            None,
        )),
        Link::Failed(problem) => Some((
            format!("{name} cannot be used"),
            Some(words::song_problem(problem)),
        )),
    }
}

/// How a connection is doing, in the few words of a line in Settings.
pub(crate) fn state(app: &App, kind: Kind) -> String {
    let sources = &app.now.sources;
    let link = app.link_of(kind);
    if let Some((title, _)) = trouble(app, kind, link) {
        return title;
    }
    match (link, kind) {
        (Link::Off, Kind::Server) => "Navidrome or Jellyfin".to_owned(),
        (Link::Off, Kind::Cider) => "Through Cider".to_owned(),
        (Link::Off, Kind::Listens) => "Reports what you listen to".to_owned(),
        (Link::Connecting, _) => "Connecting".to_owned(),
        (_, Kind::Server) => format!(
            "{}, {}",
            app.source_name(sources.server.source),
            sources.server.user
        ),
        (_, Kind::Cider) => "Connected through Cider".to_owned(),
        (_, Kind::Listens) => match sources.listens.waiting {
            0 => format!("Connected as {}", sources.listens.user),
            waiting => format!("{} wait to be sent", words::songs(waiting)),
        },
    }
}

/// The dialog.
pub(crate) fn dialog_of(app: &App, form: &Form) -> El {
    let t = &app.theme();
    let kind = form.kind;
    let link = app.link_of(kind);
    let close = |key: &str, label: &str| {
        Button::new(t, key, label, Look::Text)
            .build()
            .on_press(|app: &mut App| app.overlay = None)
    };
    let mut buttons = Vec::new();
    // What does not work can be taken away as well.
    if *link != Link::Off {
        let gone = match kind {
            Kind::Server => Command::DisconnectServer,
            Kind::Cider => Command::DisconnectCider,
            Kind::Listens => Command::DisconnectListens,
        };
        let off = Button::new(t, "disconnect", "Disconnect", Look::Text)
            .build()
            .on_press(move |app: &mut App| {
                app.overlay = None;
                app.send(gone.clone());
            });
        buttons.push(off);
    }
    let body = if *link == Link::Ready {
        buttons.push(close("done", "Done").autofocus());
        connected(app, t, kind)
    } else {
        buttons.push(close("cancel", "Cancel"));
        let asking = *link == Link::Connecting;
        let ready = form.is_ready() && !asking;
        let go = Button::new(t, "connect", "Connect", Look::Filled)
            .enabled(ready)
            .build();
        buttons.push(if ready { go.on_press(App::connect) } else { go });
        fields(app, t, form, link)
    };
    // The one is not a changed version of the other.
    let body = col()
        .key(if *link == Link::Ready { "is" } else { "asks" })
        .w_full()
        .child(body);
    dialog(t, "dialog", kind.title(), body, buttons).modal(true, |app: &mut App| app.overlay = None)
}

impl Form {
    /// Whether there is enough to try it with.
    fn is_ready(&self) -> bool {
        let some = |edit: &TextEdit| !edit.text.trim().is_empty();
        match self.kind {
            Kind::Server => some(&self.address) && some(&self.user),
            // A Cider that asks for no token works without one.
            Kind::Cider => true,
            Kind::Listens => some(&self.secret),
        }
    }
}

fn field<'a>(
    t: &'a Theme,
    key: &str,
    label: &'a str,
    edit: &'a TextEdit,
    part: Part,
) -> TextField<'a> {
    TextField::new(t, key, label, edit).wired(move |input| {
        input
            .on_edit_opt(move |app: &mut App| match &mut app.overlay {
                Some(Overlay::Connect(form)) => Some(form.part(part)),
                _ => None,
            })
            .on_submit(|app: &mut App, _: &mut Tx| app.connect())
    })
}

fn fields(app: &App, t: &Theme, form: &Form, link: &Link) -> El {
    let kind = form.kind;
    let place = field(t, "address", "Address", &form.address, Part::Address);
    let trouble = trouble(app, kind, link).map(|(title, detail)| match detail {
        Some(detail) => format!("{title}. {detail}"),
        None => title,
    });
    let refused = *link == Link::Refused;
    let (label, help) = match kind {
        Kind::Server => ("Password", None),
        Kind::Cider => (
            "Token",
            Some("In Cider: Settings, Connectivity, Manage External Application Access"),
        ),
        Kind::Listens => ("User token", Some("On listenbrainz.org, in your settings")),
    };
    let secret = field(t, "secret", label, &form.secret, Part::Secret).secret();
    let secret = match (&trouble, help) {
        (Some(trouble), _) if refused => secret.wrong(trouble),
        (_, Some(help)) => secret.help(help),
        _ => secret,
    };
    let place = match &trouble {
        Some(trouble) if !refused => place.wrong(trouble),
        _ => place,
    };
    // The keyboard begins where something is to be typed: at what is wrong, else at the first thing
    // that is not known. After a refusal that is the password, which is not kept here.
    let begins_above = !refused && (kind == Kind::Server || trouble.is_some());
    let (place, secret) = if begins_above {
        (place.first(), secret)
    } else {
        (place, secret.first())
    };
    let body = col().w_full().gap(space::L);
    let body = match kind {
        Kind::Server => {
            const KINDS: [Source; 2] = [Source::Subsonic, Source::Jellyfin];
            let chosen = KINDS.iter().position(|source| *source == form.source);
            let which = segmented(
                t,
                "server kind",
                "Kind",
                &["Navidrome", "Jellyfin"],
                chosen.unwrap_or(0),
                |el, i| {
                    let source = KINDS.get(i).copied().unwrap_or_default();
                    el.on_press(move |app: &mut App| {
                        if let Some(Overlay::Connect(form)) = &mut app.overlay {
                            form.source = source;
                        }
                    })
                },
            );
            body.child(which)
                .child(place.build())
                .child(field(t, "user", "Name", &form.user, Part::User).build())
                .child(secret.build())
        }
        Kind::Cider | Kind::Listens => body.child(place.build()).child(secret.build()),
    };
    let waits = (*link == Link::Connecting).then(|| col().w_full().center().child(loading(t)));
    body.children(waits)
}

/// What there is to know and to choose once it works.
fn connected(app: &App, t: &Theme, kind: Kind) -> El {
    let sources = &app.now.sources;
    let settings = &app.now.settings;
    let said = |words: &str| paragraph(words, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let body = col().w_full().gap(space::L);
    match kind {
        Kind::Server => {
            const QUALITIES: [ServerQuality; 4] = [
                ServerQuality::Original,
                ServerQuality::High,
                ServerQuality::Medium,
                ServerQuality::Low,
            ];
            let server = &sources.server;
            let chosen = QUALITIES
                .iter()
                .position(|quality| *quality == settings.server_quality);
            let quality = segmented(
                t,
                "server quality",
                "Quality in kbit/s",
                &["Original", "320", "192", "128"],
                chosen.unwrap_or(0),
                |el, i| {
                    let quality = QUALITIES.get(i).copied().unwrap_or_default();
                    el.on_press(move |app: &mut App| {
                        app.send(Command::Set(Setting::ServerQuality(quality)));
                    })
                },
            );
            let reports = settings.server_reports;
            body.child(said(&format!("{}, as {}", server.address, server.user)))
                .child(
                    col()
                        .w_full()
                        .gap(space::XS)
                        .child(paragraph(
                            "Quality in kbit/s",
                            type_scale::BODY_LARGE,
                            t.on_surface,
                        ))
                        .child(quality),
                )
                .child(crate::tuning::in_dialog(
                    app,
                    switch(t, "server reports", "Tell it what is played", None, reports).on_press(
                        move |app: &mut App| {
                            app.send(Command::Set(Setting::ServerReports(!reports)));
                        },
                    ),
                ))
        }
        Kind::Cider => body.child(said(&format!(
            "Cider plays it, at {}",
            sources.cider.address
        ))),
        Kind::Listens => {
            let listens = &sources.listens;
            let waits = (listens.waiting > 0).then(|| {
                rune::row()
                    .w_full()
                    .gap(space::S)
                    .center_y()
                    .child(
                        said(&format!(
                            "{} wait to be sent",
                            words::songs(listens.waiting)
                        ))
                        .grow(1.0)
                        .min_w(0.0),
                    )
                    .child(
                        Button::new(t, "send listens", "Send now", Look::Tonal)
                            .build()
                            .on_press(|app: &mut App| app.send(Command::SendListens)),
                    )
            });
            body.child(said(&format!("{}, as {}", listens.address, listens.user)))
                .children(waits)
        }
    }
}

impl App {
    /// How a connection is doing.
    pub(crate) fn link_of(&self, kind: Kind) -> &Link {
        let sources = &self.now.sources;
        match kind {
            Kind::Server => &sources.server.link,
            Kind::Cider => &sources.cider.link,
            Kind::Listens => &sources.listens.link,
        }
    }

    /// Opens the dialog, with what is known already.
    pub(crate) fn ask_connection(&mut self, kind: Kind) {
        let sources = &self.now.sources;
        let server = &sources.server;
        let filled = |text: &str| {
            let mut edit = TextEdit::default();
            put(&mut edit, text, false);
            edit
        };
        let (place, user) = match kind {
            Kind::Server => (filled(&server.address), filled(&server.user)),
            Kind::Cider => (filled(&sources.cider.address), TextEdit::default()),
            Kind::Listens => (filled(&sources.listens.address), TextEdit::default()),
        };
        self.overlay = Some(Overlay::Connect(Box::new(Form {
            kind,
            source: server.source,
            address: place,
            user,
            secret: TextEdit::default(),
        })));
    }

    /// Tries what was typed.
    fn connect(&mut self) {
        let Some(Overlay::Connect(form)) = &self.overlay else {
            return;
        };
        if !form.is_ready() || matches!(self.link_of(form.kind), Link::Connecting | Link::Ready) {
            return;
        }
        let typed = form.secret.text.trim();
        let secret = (!typed.is_empty()).then(|| Secret::new(typed));
        let place = address(&form.address.text);
        // An empty address is the usual one.
        let or = |usual: &str| {
            Some(if place.is_empty() {
                usual.into()
            } else {
                Arc::clone(&place)
            })
        };
        let command = match form.kind {
            Kind::Server => Command::ConnectServer {
                source: form.source,
                address: Arc::clone(&place),
                user: form.user.text.trim().into(),
                password: secret,
            },
            Kind::Cider => Command::ConnectCider {
                address: or(Cider::ADDRESS),
                // A Cider that asks for none is told an empty one the first time.
                token: secret
                    .or_else(|| (!self.now.sources.cider.has_token).then(|| Secret::new(""))),
            },
            Kind::Listens => Command::ConnectListens {
                address: or(Listens::ADDRESS),
                token: secret,
            },
        };
        self.send(command);
    }

    /// Tries again with what is kept.
    pub(crate) fn connect_again(&self, kind: Kind) {
        let server = &self.now.sources.server;
        self.send(match kind {
            Kind::Server => Command::ConnectServer {
                source: server.source,
                address: Arc::clone(&server.address),
                user: Arc::clone(&server.user),
                password: None,
            },
            Kind::Cider => Command::ConnectCider {
                address: None,
                token: None,
            },
            Kind::Listens => Command::ConnectListens {
                address: None,
                token: None,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_gets_the_beginning_it_was_typed_without() {
        for (typed, whole) in [
            (" https://music.example.org/ ", "https://music.example.org"),
            ("http://music.example.org", "http://music.example.org"),
            ("music.example.org", "https://music.example.org"),
            (
                "music.example.org/navidrome",
                "https://music.example.org/navidrome",
            ),
            ("192.168.1.4:4533", "http://192.168.1.4:4533"),
            ("localhost:8096", "http://localhost:8096"),
            ("nas.local", "http://nas.local"),
            ("nas", "http://nas"),
            // Not a number for all that it begins like one.
            ("1.example.org", "https://1.example.org"),
            ("", ""),
            ("   ", ""),
        ] {
            assert_eq!(&*address(typed), whole, "{typed:?}");
        }
    }
}
