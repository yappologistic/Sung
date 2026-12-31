//! Where the colour of buttons and bars comes from.

use rune::{Color, El, col, icon, row};
use sung_assets::{DISC, FILE, MINI};
use sung_language::{mark, tr};
use sung_model::{Colour, Command, Setting};
use sung_theme::hct::Rgb;
use sung_theme::{ACCENTS, Theme, metrics, shape, space, type_scale};
use sung_ui::{paragraph, swatch};

use crate::App;
use crate::parts::picture;
use crate::picking;
use crate::settings::{Entry, row_key};

/// The colour in effect, if there is one, and whether the person chose it. `cover` is that of the
/// song that is on, and what is written down differs between a `dark` window and a light one.
pub(crate) fn source(app: &App, cover: Option<Rgb>, dark: bool) -> Option<(Rgb, bool)> {
    match app.now.settings.colour {
        Colour::Plain => None,
        Colour::Cover => cover.map(|cover| (cover, false)),
        Colour::Own(rgb) => Some((Rgb::from_u32(rgb), true)),
        Colour::Desktop => app.desktop_colour().map(|rgb| (Rgb::from_u32(rgb), true)),
        Colour::File => {
            let own = app.now.own_colours.as_ref()?;
            own.shades(dark)
                .accent
                .map(|rgb| (Rgb::from_u32(rgb), true))
        }
    }
}

/// The colour of the glass on the now playing page. That page is the cover's, so without a colour
/// in effect it is that of the song.
pub(crate) fn of_page(app: &App, cover: Option<Rgb>, dark: bool) -> Option<Rgb> {
    source(app, cover, dark).map(|(seed, _)| seed).or(cover)
}

impl App {
    /// The colour of the desktop, if it has one. Windows and macOS always do.
    pub(crate) fn desktop_colour(&self) -> Option<u32> {
        self.now.desktop_colour.or(self.accent.get())
    }

    /// Looks at the one that was chosen in the settings of the system. A Linux desktop writes a
    /// palette down for programs instead, which the engine reads.
    pub(crate) fn see_accent(&self, accent: Color) {
        if cfg!(not(target_os = "linux")) {
            // "#rrggbbaa"
            let hex = accent.hex();
            let rgb = hex
                .get(1..7)
                .and_then(|rgb| u32::from_str_radix(rgb, 16).ok());
            self.accent.set(rgb);
        }
    }
}

/// `theme` in the colour in effect.
pub(crate) fn wear(app: &App, theme: &Theme, cover: Option<Rgb>) -> Theme {
    let written = app
        .now
        .own_colours
        .filter(|_| app.now.settings.colour == Colour::File);
    let theme = written.map_or(*theme, |own| {
        let shades = own.shades(theme.dark);
        theme.with_own(
            shades.surface.map(Rgb::from_u32),
            shades.text.map(Rgb::from_u32),
        )
    });
    match source(app, cover, theme.dark) {
        Some((seed, true)) => theme.with_accent(seed),
        Some((seed, false)) => theme.with_cover(seed),
        None => theme,
    }
}

/// What a choice is called.
fn name(colour: Colour) -> &'static str {
    match colour {
        Colour::Plain => tr!("None"; "of the colours"),
        Colour::Cover => tr!("From the cover, for play and the seek bar"),
        Colour::Desktop => tr!("From the system"),
        Colour::File => tr!("From your colours.toml"),
        Colour::Own(rgb) => ACCENTS
            .iter()
            .find_map(|(name, one)| (*one == rgb).then_some(tr(name)))
            .unwrap_or(tr!("Your own")),
    }
}

/// All there is to choose from. The desktop's is offered while it has one, what is written down
/// while there is the file, and one that is not in
/// the list, from an older Sung, for as long as it is chosen.
fn choices(app: &App) -> Vec<Colour> {
    let now = app.now.settings.colour;
    let mut all = vec![Colour::Plain, Colour::Cover];
    if app.desktop_colour().is_some() || now == Colour::Desktop {
        all.push(Colour::Desktop);
    }
    if app.now.own_colours.is_some() || now == Colour::File {
        all.push(Colour::File);
    }
    all.extend(ACCENTS.map(|(_, rgb)| Colour::Own(rgb)));
    if !all.contains(&now) {
        all.push(now);
    }
    all
}

/// The discs. Each has the colour that buttons will have, not the one it is made from.
fn swatches(app: &App) -> El {
    let t = &app.theme();
    let plain = Theme::neutral(t.dark, t.high_contrast);
    let now = app.now.settings.colour;
    let discs = choices(app).into_iter().map(|choice| {
        let of = |rgb: u32| {
            let theme = plain.with_accent(Rgb::from_u32(rgb));
            (theme.primary, theme.on_primary)
        };
        let glyph = |glyph: &'static sung_assets::Glyph, ink: Color| {
            icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(ink)
        };
        let quiet = (t.surface_container_highest, t.on_surface);
        let (key, ink, on) = match choice {
            Colour::Plain => ("plain".to_owned(), (plain.primary, plain.on_primary), None),
            Colour::Cover => {
                let track = app.now.player.track.as_ref();
                let art = track.and_then(|track| track.art.as_ref());
                let on = art.map_or_else(
                    || glyph(&DISC, quiet.1),
                    |art| {
                        let round = shape::full(metrics::BUTTON);
                        picture(app, Some(art), metrics::BUTTON)
                            .radius(round)
                            .build()
                    },
                );
                ("cover".to_owned(), quiet, Some(on))
            }
            Colour::Desktop => {
                let ink = app.desktop_colour().map_or(quiet, of);
                ("desktop".to_owned(), ink, Some(glyph(&MINI, ink.1)))
            }
            Colour::File => {
                let own = app.now.own_colours;
                let accent = own.and_then(|own| own.shades(t.dark).accent);
                let ink = accent.map_or(quiet, of);
                ("file".to_owned(), ink, Some(glyph(&FILE, ink.1)))
            }
            Colour::Own(rgb) => (format!("{rgb:06x}"), of(rgb), None),
        };
        let key = format!("colour {key}");
        swatch(t, &key, name(choice), ink, on, choice == now)
            .on_press(move |app: &mut App| app.send(Command::Set(Setting::Colour(choice))))
    });
    row()
        .key("colours")
        .w_full()
        .flex_wrap()
        // The discs stand on the margin, not their targets.
        .mx((metrics::BUTTON - metrics::TARGET) * 0.5)
        .role("radiogroup")
        .label(tr!("Colour"))
        .focus_group()
        .children(discs)
        .child(picking::button(t))
}

/// The line in Settings.
pub(crate) fn setting(app: &App) -> Entry {
    let t = &app.theme();
    let now = name(app.now.settings.colour);
    let words = paragraph(now, type_scale::BODY_MEDIUM, t.on_surface_variant);
    let body = col()
        .w_full()
        .gap(space::XS)
        .child(words)
        .child(swatches(app));
    Entry::new(
        mark!("Colour"),
        Some(now),
        sung_ui::setting_over(t, tr!("Colour"), None, body).key(row_key(mark!("Colour"))),
    )
    .with(&[tr!("Any colour")])
}
