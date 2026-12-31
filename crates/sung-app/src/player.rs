//! The player bar and what floats with it: the volume above it, and the navigation of a compact
//! window below it. All of it is one group of glass, so the pieces can join and part.

use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::{
    Anim, Color, Drag, El, HasPopup, Phase, PointerPress, Tx, WheelEvent, col, el, icon, row, text,
};
use rusty_glass::{Env, Glass, Group};
use sung_assets::{
    DISCOVER, DISCOVER_OUTLINE, Glyph, HEART, HEART_OUTLINE, HIDDEN, HOME, HOME_OUTLINE, LIBRARY,
    LIBRARY_OUTLINE, LYRICS, MUTE, NEXT, PREVIOUS, QUEUE, REPEAT, REPEAT_ONE, SEARCH, SHUFFLE,
    SPEAKER, VOLUME,
};
use sung_language::tr;
use sung_model::{Command, Edit, Repeat, Source, Status, Track};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};
use sung_ui::{
    IconButton, Play, Slider, bar_item, bar_marker, bar_sign, line, ring, value_at, weighed,
};

use crate::App;
use crate::app::{At, Face, Overlay, Side};
use crate::flying::{Goal, arrives};
use crate::fold::{Part, SEEK_GAP, fold};
use crate::handing::{Over, receives, taking};
use crate::keys::FINE_STEP;
use crate::layout::Span;
use crate::moving::Again;
use crate::nav::Destination;
use crate::parts::{COVER, Slot, song_cover};
use crate::{choosing, notice, words};

/// The glass everything floats on, and the theme for what stands on it: its ink, and a quieter
/// one that is still 4.5:1 over anything.
pub(crate) fn glass(app: &App) -> (Glass, Theme) {
    let glass = regular(&app.theme());
    (glass, on_glass(app, &glass))
}

/// Glass that carries text, in the colours of `t`.
fn regular(t: &Theme) -> Glass {
    let (tone, ink) = t.glass();
    let glass = Glass::regular(tone, ink);
    // A thin tone is no colour. Neutral glass takes that from what is behind it.
    if t.is_tinted() {
        glass.prominent()
    } else {
        glass
    }
}

/// The theme for what stands on a glass.
pub(crate) fn on_glass(app: &App, glass: &Glass) -> Theme {
    Theme {
        on_surface: glass.ink(),
        on_surface_variant: quiet_ink(&app.glass.env(), glass),
        // It would not show on glass of the same colour.
        tint: None,
        ..app.theme()
    }
}

/// The ink of second lines on glass. It can be read while the control they stand on is pressed,
/// and the clearer the glass, the stronger it is.
pub(crate) fn quiet_ink(env: &Env, glass: &Glass) -> Color {
    env.ink_on(glass, state::PRESS, QUIET)
}

/// How many seconds one notch of the wheel goes in the song: half of what an arrow key does, as a
/// wheel is seldom turned by one notch.
const NOTCH: f64 = 5.0;

/// How strong second lines are on glass: at 0.75 they keep 4.5:1 on a pressed surface at the
/// strength the glass was designed for.
const QUIET: f32 = 0.75;

/// The height of the strip that holds everything that floats: the navigation, the bar, the volume
/// above it, and over that the bar for chosen songs and a message.
fn strip(app: &App) -> f32 {
    let bar = app.layout.get().bar_bottom + metrics::PLAYER;
    bar + metrics::VOLUME_GAP + metrics::VOLUME.1 + choosing::ROOM + notice::ROOM
}

/// Everything that floats over the panes: a message, the bar for chosen songs, and with `controls` the player and the
/// navigation.
pub(crate) fn floating(app: &App, controls: bool) -> Option<El> {
    let mut layout = app.layout.get();
    if !controls {
        (layout.bar, layout.nav) = (None, None);
    }
    let mut group = app.glass.group("controls");
    let height = strip(app);
    let mut pieces = Vec::new();
    pieces.extend(notice::piece(app, &mut group));
    pieces.extend(choosing::piece(app, &mut group));
    if pieces.is_empty() && layout.bar.is_none() && layout.nav.is_none() {
        return None;
    }
    if let Some(track) = &app.now.player.track
        && let Some(span) = layout.bar
    {
        let top = height - layout.bar_bottom - metrics::PLAYER;
        pieces.push(bar(app, &mut group, track, span).absolute(span.x, top));
        let (wide, high) = metrics::VOLUME;
        let wide = wide.min(span.width);
        let volume = volume(app, &mut group, wide);
        pieces.push(volume.absolute(span.end() - wide, top - metrics::VOLUME_GAP - high));
    }
    if let Some(span) = layout.nav {
        let top = height - metrics::NAV_EDGE - metrics::NAV_BAR;
        pieces.push(navigation(app, &mut group, span).absolute(span.x, top));
    }
    Some(
        group
            .el(el().w_full().h_full().children(pieces))
            .pin(Some(0.0), None, Some(0.0), Some(0.0))
            .h(height),
    )
}

/// The button of the bar that opens a pane.
fn button(side: Side) -> &'static str {
    match side {
        Side::Lyrics => "bar lyrics",
        Side::Queue => "bar queue",
    }
}

/// The player bar (M `/components/toolbars`, docked, with rounded ends).
fn bar(app: &App, group: &mut Group, track: &Track, span: Span) -> El {
    let (glass, t) = glass(app);
    let t = &t;
    let fold = fold(span.width);
    let has = |part| fold.has(part);
    let buttons = Buttons {
        app,
        t,
        page: false,
    };
    let controls = row()
        .size(span.width, metrics::PLAYER)
        // What the bar has no room for yet it uncovers as it grows.
        .clip_rounded(shape::full(metrics::PLAYER))
        .frame_motion(app.bar_motion())
        .px(space::S)
        .center_y()
        .role("region")
        .label(tr!("Player"))
        .child(stands(app, song(app, t, track, fold.title, !has(Part::Seek))))
        .child(el().w(space::M))
        .children(has(Part::Like).then(|| part(app, buttons.like(track))))
        .children(has(Part::Shuffle).then(|| part(app, buttons.shuffle())))
        .children(has(Part::Previous).then(|| part(app, buttons.previous())))
        .child(stands(app, buttons.play().mx(space::XS)))
        .children(has(Part::Next).then(|| part(app, buttons.next())))
        .children(has(Part::Repeat).then(|| part(app, buttons.repeat())))
        .children(has(Part::Seek).then(|| part(
                app,
                // With a name of its own it stays the same one when others leave before it.
                seek(app, t, track, fold.seek, false)
                    .key("bar times")
                    .ml(SEEK_GAP),
            )))
        .children(has(Part::Lyrics).then(|| part(app, buttons.lyrics())))
        .children(has(Part::Queue).then(|| part(app, buttons.queue())))
        .children(has(Part::Volume).then(|| part(app, buttons.volume())))
        .on_secondary_press(|app: &mut App, at: PointerPress, _: &mut Tx| {
            app.song_menu(At::Point([at.x, at.y]));
        });
    group
        .piece("player", glass)
        .size(span.width, metrics::PLAYER)
        .pill()
        .shown(app.has_controls())
        .child(controls)
        .el()
        // On the spring of the panes, whose edges it stands beside.
        .frame_motion(app.bar_motion())
}

/// A control of the bar, in its place on the spring of the bar. Without that it would go there on
/// the one its press has, which is faster, and run ahead of the bar's end.
fn stands(app: &App, control: El) -> El {
    control.frame_motion(app.bar_motion())
}

/// A control the bar may lose as it narrows. It leaves at once, because the others close up over
/// where it stood. They go there on the spring of the bar, so the ones at its end hang on that
/// end; and because all are on one spring and in one order, none passes over another. One that
/// joins is seen once the others have made room.
fn part(app: &App, control: El) -> El {
    stands(app, control)
        .transition(motion::through())
        .transition_motion(motion::DEFAULT_EFFECTS, Anim::INSTANT)
}

/// The cover, the title and the artist: one button that opens the now playing page.
fn song(app: &App, t: &Theme, track: &Track, width: f32, progress: bool) -> El {
    // Opaque, because a shade of ink over the glass would add to what shines through it, and
    // the words on it could not be read over every picture.
    let (env, (glass, _)) = (app.glass.env(), glass(app));
    let picture = song_cover(app, track.art.as_ref(), metrics::PLAYER_COVER, Slot::Bar);
    let (second, ink) = match &app.now.player.status {
        Status::Failed(problem) => (words::song_problem(problem), t.on_surface),
        _ => (track.artist_line(), t.on_surface_variant),
    };
    let mut spoken = format!("{}, {second}", track.title);
    if app.now.player.private {
        spoken = tr!("{song}, private listening", song = spoken);
    }
    let words = col()
        .key(format!("bar words {}", track.id.0))
        .transition(motion::through())
        .frame_motion(app.bar_motion())
        .w(width)
        .child(line(
            &*track.title,
            type_scale::BODY_MEDIUM_NOW,
            t.on_surface,
        ))
        .child(unseen(app, t, line(second, type_scale::BODY_SMALL, ink)))
        .children(progress.then(|| {
            let bar = |ink: Color| {
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .radius(metrics::PROGRESS)
                    .fill(ink)
            };
            el().w_full()
                .h(metrics::PROGRESS)
                .mt(space::XS)
                .a11y_hidden()
                .child(bar(t.on_surface.alpha(sung_ui::REST)))
                .child(
                    bar(t.accent)
                        .origin(0.0, 0.5)
                        .live_w_frac(&app.transport.share),
                )
        }));
    let face = row()
        .key("player song")
        .h(metrics::PLAYER_COVER)
        .gap(space::M)
        .center_y()
        .radius(shape::full(metrics::PLAYER_COVER))
        .role("button")
        .label(spoken)
        .description_static(tr!("Opens the now playing page"))
        .focusable(true)
        .motion(motion::FAST_EFFECTS)
        .hover_fill(env.fill(&glass, state::HOVER))
        .press_fill(env.fill(&glass, state::PRESS))
        .child(if app.has_cover_on_stage() {
            // The one that flies is on the page over which this bar stands.
            picture.round().build().key("bar cover")
        } else {
            picture
                .round()
                .build()
                .key("bar cover")
                .matched(COVER)
                .matched_motion(motion::DEFAULT_SPATIAL)
        })
        .child(words)
        .on_press(|app: &mut App, tx: &mut Tx| app.show_full(Face::Cover, tx));
    ring(t, face)
}

/// The line under a title, behind a sign while nothing is remembered of what is played: it is
/// switched on in Settings and would be forgotten there.
pub(crate) fn unseen(app: &App, t: &Theme, words: El) -> El {
    if !app.now.player.private {
        return words;
    }
    let size = type_scale::BODY_SMALL.line_height;
    let sign = icon(HIDDEN.at(size), size)
        .key("private")
        .color(t.on_surface_variant)
        .role("img")
        .label(tr!("Private listening"));
    row()
        .w_full()
        .min_w(0.0)
        .gap(space::XS)
        .center_y()
        .child(sign)
        .child(words.min_w(0.0))
}

/// The buttons that act on the song and the order, the same in the bar and on the page.
pub(crate) struct Buttons<'a> {
    /// The application.
    pub app: &'a App,
    /// The theme of what they stand on.
    pub t: &'a Theme,
    /// Whether they stand on the now playing page, which gives them other keys.
    pub page: bool,
}

impl Buttons<'_> {
    fn key(&self, name: &str) -> String {
        if self.page {
            format!("page {name}")
        } else {
            format!("bar {name}")
        }
    }

    fn icon(&self, name: &str, glyph: &'static Glyph, label: &str) -> IconButton<'_> {
        IconButton::new(self.t, self.key(name), glyph, label)
    }

    /// Likes the song, or takes that back.
    pub(crate) fn like(&self, track: &Track) -> El {
        let liked = self.app.now.likes(&track.id);
        let (glyph, label) = if liked {
            (&HEART, tr!("Liked"))
        } else {
            (&HEART_OUTLINE, tr!("Like"))
        };
        // The heart itself fills, so it needs no square behind it.
        self.icon("like", glyph, label)
            .build()
            .checked(liked)
            .on_press(App::like)
    }

    /// Opens the choice of stars.
    pub(crate) fn star(&self, track: &Arc<Track>) -> El {
        let button = self.icon(
            "stars",
            crate::taste::star_glyph(self.app, track),
            tr!("Rate"),
        );
        crate::taste::star(self.app, button, &self.key("stars"), track)
    }

    /// Shuffle.
    pub(crate) fn shuffle(&self) -> El {
        let on = self.app.now.player.shuffle;
        self.icon("shuffle", &SHUFFLE, tr!("Shuffle"))
            .on(on)
            .build()
            .on_press(move |app: &mut App| app.send(Command::Shuffle(!on)))
    }

    /// Repeat: off, all, one.
    pub(crate) fn repeat(&self) -> El {
        let repeat = self.app.now.player.repeat;
        let (glyph, label) = match repeat {
            Repeat::Off => (&REPEAT, tr!("Repeat")),
            Repeat::All => (&REPEAT, tr!("Repeat all")),
            Repeat::One => (&REPEAT_ONE, tr!("Repeat one song")),
        };
        self.icon("repeat", glyph, label)
            .on(repeat != Repeat::Off)
            .build()
            .on_press(App::cycle_repeat)
    }

    /// The song before.
    pub(crate) fn previous(&self) -> El {
        self.icon("previous", &PREVIOUS, tr!("Previous"))
            .build()
            .on_press(|app: &mut App| app.send(Command::Previous))
    }

    /// The next song.
    pub(crate) fn next(&self) -> El {
        self.icon("next", &NEXT, tr!("Next"))
            .build()
            .on_press(|app: &mut App| app.send(Command::Next))
    }

    /// Play and pause.
    pub(crate) fn play(&self) -> El {
        let player = &self.app.now.player;
        Play::new(self.t, self.key("play"))
            .playing(player.status == Status::Playing)
            .waiting(player.status == Status::Loading)
            .pressed(self.app.play_held)
            .build()
            .on_pressing_change(|app: &mut App, held, _: &mut Tx| app.play_held = held)
            .on_press(|app: &mut App| app.send(Command::Toggle))
    }

    /// Opens the lyrics beside the page, or on the now playing page where there is no room.
    pub(crate) fn lyrics(&self) -> El {
        self.icon("lyrics", &LYRICS, tr!("Lyrics"))
            .on(self.app.side_shown() == Some(Side::Lyrics))
            .build()
            .on_press(|app: &mut App, tx: &mut Tx| app.toggle_side(Side::Lyrics, tx))
    }

    /// Opens the queue in the same places.
    pub(crate) fn queue(&self) -> El {
        let button = self
            .icon("queue", &QUEUE, tr!("Queue"))
            .on(self.app.side_shown() == Some(Side::Queue))
            .build()
            .radius(shape::full(metrics::TARGET))
            .on_press(|app: &mut App, tx: &mut Tx| app.toggle_side(Side::Queue, tx));
        let button = taking(self.t, button, self.app.drop_at == Some(Over::Queue));
        receives(self.app.takes(Goal::Queue, button), |_| Over::Queue)
    }

    /// Opens the volume.
    pub(crate) fn volume(&self) -> El {
        let silent = self.app.now.player.muted;
        let glyph = if silent { &MUTE } else { &VOLUME };
        self.icon("volume", glyph, tr!("Volume"))
            .on(self.app.volume_open)
            .build()
            .expanded(self.app.volume_open)
            .on_wheel(App::turn_volume)
            .on_press(|app: &mut App, tx: &mut Tx| {
                app.volume_open = !app.volume_open;
                if app.volume_open && tx.by_keys() {
                    tx.focus_when_shown("bar volume level", true);
                }
            })
    }

    /// Silences the sound, or brings it back.
    pub(crate) fn mute(&self) -> El {
        let muted = self.app.now.player.muted;
        let (glyph, label) = if muted {
            (&MUTE, tr!("Unmute"))
        } else {
            (&VOLUME, tr!("Mute"))
        };
        self.icon("mute", glyph, label)
            .on(muted)
            .build()
            .on_press(move |app: &mut App| app.send(Command::Mute(!muted)))
    }

    /// The volume itself.
    pub(crate) fn volume_slider(&self, width: f32) -> El {
        let transport = &self.app.transport;
        let place = if self.page {
            &transport.page_volume
        } else {
            &transport.volume
        };
        Slider::new(self.t, self.key("volume level"), tr!("Volume"), width)
            .spoken(tr!(
                "{percent} percent",
                percent = format!("{:.0}", place.value() * 100.0)
            ))
            .build(place)
            .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
                app.hold(drag, tx);
                app.set_volume(value_at(drag, width), tx);
            })
            .on_step(|app: &mut App, steps, tx: &mut Tx| app.louder(steps, tx))
            .on_wheel(App::turn_volume)
            .on_set_value(|app: &mut App, value, tx: &mut Tx| {
                #[expect(clippy::cast_possible_truncation, reason = "a share")]
                app.set_volume(value as f32, tx);
            })
    }

    /// Where the sound comes out.
    pub(crate) fn outputs(&self) -> El {
        let key = self.key("outputs");
        self.icon("outputs", &SPEAKER, tr!("Output"))
            .build()
            .has_popup(HasPopup::Menu)
            .on_press(move |app: &mut App| {
                app.overlay = Some(Overlay::Outputs(At::Control(key.clone())));
            })
    }
}

/// The room for each time beside the slider: more for a recording that counts in hours.
fn time_room(longest: Duration) -> f32 {
    const HOUR: u64 = 3600;
    match longest.as_secs() {
        0..HOUR => metrics::SEEK_TIME,
        HOUR..36_000 => metrics::SEEK_HOURS,
        _ => metrics::SEEK_TENS,
    }
}

/// The time gone, the slider and the length, `width` wide together.
pub(crate) fn seek(app: &App, t: &Theme, track: &Track, width: f32, page: bool) -> El {
    let player = &app.now.player;
    let playing = player.status == Status::Playing;
    let at = app.transport.position(player, Instant::now());
    // A stream may have no length and still have gone on for hours.
    let room = time_room(track.duration.unwrap_or(at));
    let width = width - 2.0 * room;
    let spoken = match track.duration {
        Some(all) => tr!(
            "{at} of {all}",
            at = words::spoken(at),
            all = words::spoken(all)
        ),
        None => words::spoken(at),
    };
    let place = if page {
        &app.transport.page
    } else {
        &app.transport.bar
    };
    let slider = Slider::new(
        t,
        if page { "page seek" } else { "bar seek" },
        tr!("Seek"),
        width,
    )
    .wave(playing && !app.rests())
    .swell(app.swell())
    .ink(t.accent)
    .known(track.duration.is_some())
    .spoken(spoken)
    .build(place);
    let slider = if track.duration.is_some() {
        slider
            .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
                app.hold(drag, tx);
                app.drag_seek(drag, width, tx);
            })
            .on_step(|app: &mut App, steps, tx: &mut Tx| app.seek_by(f64::from(steps) * 10.0, tx))
            .on_wheel(|app: &mut App, turned: WheelEvent, tx: &mut Tx| {
                let step = if turned.mods.shift { FINE_STEP } else { NOTCH };
                let steps = app.transport.wheel.steps(&turned);
                if steps != 0 {
                    app.seek_by(f64::from(steps) * step, tx);
                }
                true
            })
            .on_set_value(|app: &mut App, share, tx: &mut Tx| {
                #[expect(clippy::cast_possible_truncation, reason = "a share of the song")]
                app.seek_share(share as f32, tx);
            })
    } else {
        slider
    };
    // On the page they end where the cover does.
    let [first, last] = if page {
        [rune::Align::Start, rune::Align::End]
    } else {
        [rune::Align::Center; 2]
    };
    let time = |words: String, align: rune::Align| {
        text(words)
            .font(weighed(type_scale::tabular(type_scale::LABEL_MEDIUM)))
            .color(t.on_surface)
            .align(align)
            .w(room)
            .a11y_hidden()
    };
    row()
        .center_y()
        .child(time(words::time(at), first).live_text(&app.transport.elapsed))
        .child(slider)
        .child(time(words::length(track.duration), last))
}

/// The volume, which grows out of the bar above its button.
fn volume(app: &App, group: &mut Group, width: f32) -> El {
    let (glass, t) = glass(app);
    let t = &t;
    let slider = width - 2.0 * space::S - 3.0 * metrics::TARGET - space::S;
    let buttons = Buttons {
        app,
        t,
        page: false,
    };
    let controls = row()
        .size(width, metrics::VOLUME.1)
        .px(space::S)
        .center_y()
        .child(buttons.mute())
        .child(buttons.volume_slider(slider).mx(space::XS))
        .child(crate::volume::number(app, t))
        .child(buttons.outputs());
    group
        .piece("volume panel", glass)
        .size(width, metrics::VOLUME.1)
        .pill()
        .behind("player")
        .shown(app.volume_open)
        .child(controls)
        .el()
}

/// The glyphs of a destination, at rest and chosen.
pub(crate) fn glyph(to: Destination, chosen: bool) -> &'static Glyph {
    match (to, chosen) {
        (Destination::Home, true) => &HOME,
        (Destination::Home, false) => &HOME_OUTLINE,
        (Destination::Search, _) => &SEARCH,
        (Destination::Library, true) => &LIBRARY,
        (Destination::Library, false) => &LIBRARY_OUTLINE,
        (Destination::Discover, true) => &DISCOVER,
        (Destination::Discover, false) => &DISCOVER_OUTLINE,
    }
}

/// The navigation of a compact window: a bar, or, folded beside the player, a circle that shows
/// where you are and opens the bar again.
fn navigation(app: &App, group: &mut Group, span: Span) -> El {
    let (glass, t) = glass(app);
    let t = &t;
    let at = app.nav.at();
    let folded = app.layout.get().folded;
    let count = Destination::ALL.len();
    let place = Destination::ALL.iter().position(|to| *to == at);
    let place = place.unwrap_or(0);
    let wide = span.width - 2.0 * space::XS;
    // It goes between its place in the bar and the middle of the circle: one sign, not two.
    let sign = bar_sign(
        t,
        glyph(at, true),
        (!folded).then_some((place, count, wide)),
    )
    .key(format!("sign of {}", at.name()))
    .transition(rune::Transition::none())
    .frame_motion(app.bar_motion());
    let content = if folded {
        let env = app.glass.env();
        let circle = col()
            .key("unfold")
            .size(metrics::NAV_BAR, metrics::NAV_BAR)
            .center()
            .radius(shape::full(metrics::NAV_BAR))
            .role("button")
            .label(tr!("Navigation, {place}", place = tr(at.name())))
            .focusable(true)
            .hover_fill(env.fill(&glass, state::HOVER))
            .press_fill(env.fill(&glass, state::PRESS))
            .on_press(App::press_circle);
        ring(t, circle)
    } else {
        let marker = bar_marker(t, place, count, wide);
        let bar = row()
            .size(span.width, metrics::NAV_BAR)
            .px(space::XS)
            .center_y()
            .role("tablist")
            .label(tr!("Navigation"))
            .focus_group()
            .child(marker)
            .children(Destination::ALL.map(|to| {
                let key = format!("nav {}", to.name());
                let item = bar_item(t, &key, glyph(to, to == at), tr(to.name()), to == at)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.go(to, tx));
                arrives(app, to, item)
            }));
        col().role("navigation").child(bar)
    };
    group
        .piece("navigation", glass)
        .size(span.width, metrics::NAV_BAR)
        .pill()
        .child(
            // As in the bar: what it holds is in its place at once, and the glass uncovers it.
            el().size(span.width, metrics::NAV_BAR)
                .clip_rounded(shape::full(metrics::NAV_BAR))
                .frame_motion(app.bar_motion())
                .child(
                    el().child(content)
                        .key(if folded {
                            "navigation circle"
                        } else {
                            "navigation places"
                        })
                        .absolute(0.0, 0.0)
                        .transition(motion::fade())
                        .frame_motion(Anim::INSTANT),
                )
                .child(sign),
        )
        .el()
        .frame_motion(app.bar_motion())
}

impl App {
    /// Whether movement is to be avoided.
    pub(crate) fn still(&self) -> bool {
        self.now.settings.reduce_motion || self.glass.env().reduced_motion
    }

    fn drag_seek(&mut self, drag: &Drag, width: f32, tx: &mut Tx) {
        let share = value_at(drag, width);
        match drag.phase {
            Phase::Up if drag.cancelled() => self.transport.release(),
            Phase::Up => self.seek_share(share, tx),
            Phase::Down | Phase::Move => {
                self.transport.hold(share);
            }
        }
        // The handle and the time are live; nothing else in the window knows about a drag.
        self.transport.show(&self.now.player, Instant::now());
        tx.instant();
        tx.live_only();
    }

    /// Goes to a share of the song.
    fn seek_share(&mut self, share: f32, tx: &mut Tx) {
        let track = self.now.player.track.as_ref();
        if let Some(all) = track.and_then(|track| track.duration) {
            self.seek_to(all.mul_f32(share.clamp(0.0, 1.0)), tx);
        } else {
            self.transport.release();
        }
    }

    /// Goes some seconds on, or back if they are negative.
    pub(crate) fn seek_by(&mut self, seconds: f64, tx: &mut Tx) {
        if self.now.player.track.is_none() {
            return;
        }
        let at = self.transport.position(&self.now.player, Instant::now());
        let by = Duration::from_secs_f64(seconds.abs());
        let to = if seconds < 0.0 {
            at.saturating_sub(by)
        } else {
            at + by
        };
        self.seek_to(to, tx);
    }

    /// Goes to a time.
    pub(crate) fn seek_to(&mut self, to: Duration, tx: &mut Tx) {
        let track = self.now.player.track.as_ref();
        let to = track
            .and_then(|track| track.duration)
            .map_or(to, |all| to.min(all));
        let now = Instant::now();
        self.transport.ask(to, &self.now.player, now);
        self.transport.show(&self.now.player, now);
        self.in_words.leave();
        self.send(Command::Seek(to));
        tx.request_poll();
    }

    /// Turns the volume up by so many of the steps chosen in Settings, or down.
    pub(crate) fn louder(&mut self, steps: i32, tx: &mut Tx) {
        #[expect(clippy::cast_precision_loss, reason = "at most a hundred")]
        let by = steps as f32 * f32::from(self.now.settings.volume_step) / 100.0;
        self.set_volume(self.transport.volume.value() + by, tx);
    }

    /// Follows the wheel over the volume. Returns that nothing else is to scroll by it.
    fn turn_volume(&mut self, turned: WheelEvent, tx: &mut Tx) -> bool {
        let steps = self.transport.wheel.steps(&turned);
        if steps != 0 {
            self.louder(steps, tx);
        }
        true
    }

    /// Sets the volume. Turning it up undoes a mute.
    pub(crate) fn set_volume(&mut self, to: f32, tx: &mut Tx) {
        self.turn_to(to);
        tx.instant();
        tx.live_only();
    }

    /// The same for who builds the view again.
    pub(crate) fn turn_to(&mut self, to: f32) {
        let to = to.clamp(0.0, 1.0);
        self.transport.show_volume(to);
        if self.now.player.muted && to > 0.0 {
            self.send(Command::Mute(false));
        }
        self.send(Command::Volume(to));
    }

    /// Likes the song that is playing, or takes that back.
    pub(crate) fn like(&mut self) {
        if let Some(track) = self.now.player.track.clone() {
            let liked = self.now.likes(&track.id);
            self.send(Command::Edit(Edit::Like(track, !liked)));
        }
    }

    /// Goes on to the next thing that can happen at the end.
    pub(crate) fn cycle_repeat(&mut self) {
        self.send(Command::Repeat(match self.now.player.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }));
    }

    /// Opens the now playing page.
    pub(crate) fn show_full(&mut self, face: Face, tx: &mut Tx) {
        if self.now.player.track.is_some() {
            self.turn(face, tx);
            self.volume_open = false;
            self.untuck();
        }
    }

    /// The pane that stands beside the page. One that is open waits where the window has no room for
    /// it or the now playing page covers it, and until it is back it counts as closed.
    pub(crate) fn side_shown(&self) -> Option<Side> {
        let room = self.full.is_none() && self.layout.get().class.panes() > 1;
        self.side.filter(|_| room)
    }

    /// Opens or closes the queue or the lyrics: a pane where there is room for one, else a face
    /// of the now playing page.
    pub(crate) fn toggle_side(&mut self, side: Side, tx: &mut Tx) {
        if self.layout.get().class.panes() == 1 || self.full.is_some() {
            let face = match side {
                Side::Lyrics => Face::Lyrics,
                Side::Queue => Face::Queue,
            };
            // Where the page has a setting to itself, the button that took it brings it back.
            let back = self.is_staged() && self.full == Some(face);
            self.show_full(if back { Face::Cover } else { face }, tx);
        } else if self.side == Some(side) {
            self.close_side(tx);
        } else {
            if self.side.is_none() {
                self.guard(Again::Side(side), tx);
            }
            self.side = Some(side);
            self.reveal(side, tx);
            // The bar may be too narrow for the button now, and the keyboard would go on to the one
            // that stands there instead. Whatever opens a thing closes it when it is pressed again.
            if tx.focused() == Some(button(side)) && !self.bar_offers(side) {
                tx.focus_when_shown("close side", tx.by_keys());
            }
        }
    }

    /// Whether the bar has the button of this pane, with the panes as they are now.
    fn bar_offers(&self, side: Side) -> bool {
        let now = self.layout.get();
        let bar = self.lay_out(now.width, now.height).bar;
        let part = match side {
            Side::Lyrics => Part::Lyrics,
            Side::Queue => Part::Queue,
        };
        bar.is_some_and(|bar| fold(bar.width).has(part))
    }

    /// Closes the pane beside the page. The keyboard goes back to the button that opened it.
    pub(crate) fn close_side(&mut self, tx: &mut Tx) {
        self.guard(Again::Nothing, tx);
        let side = self.side.take();
        if let Some(side) = side.filter(|_| tx.focused() == Some("close side")) {
            tx.focus_when_shown(button(side), tx.by_keys());
        }
    }

    /// Puts the queue or the lyrics, which are just coming on screen, at the song or the line that
    /// is on. They are there from the start: what they stand on moves already.
    pub(crate) fn reveal(&mut self, side: Side, tx: &mut Tx) {
        self.in_words.leave();
        self.in_queue.leave();
        match side {
            Side::Lyrics => {
                if let Some(line) = self.line {
                    let full = self.full.is_some();
                    let list = crate::lyrics::scroll_key(full);
                    tx.scroll_center_in_instant(list, crate::lyrics::key(line, full));
                }
            }
            Side::Queue => {
                let queue = &self.now.queue;
                if let Some(item) = queue.current.and_then(|at| queue.items.get(at)) {
                    let full = self.full.is_some();
                    if full && queue.current == Some(0) {
                        // Nothing was played before it, so all of the list is in sight.
                        tx.scroll_to_instant(crate::queue::scroll_key(full), 0.0, 0.0);
                    } else {
                        // On the page the glass lies over the beginning of the list.
                        let clear = metrics::HEADER + space::S;
                        let clear = if full { clear } else { 0.0 };
                        tx.scroll_key_to(crate::queue::key(item.key, full), clear);
                    }
                }
            }
        }
    }

    /// Goes to a destination. From inside it, to its first page; from its first page, to the top.
    pub(crate) fn go(&mut self, to: Destination, tx: &mut Tx) {
        self.overlay = None;
        self.full = None;
        self.leave_inside();
        let flies = self.nav.at() == to && self.flies_home(self.nav.first());
        self.fly_home(flies);
        let (visit, changed) = self.nav.go(to, flies);
        let Some(mut visit) = visit else {
            return;
        };
        if changed {
            self.show(&visit, tx);
        } else {
            self.unfold();
            tx.scroll_to(crate::parts::page_key(visit.number), 0.0, 0.0);
            visit.offset = 0.0;
        }
        if to == Destination::Search {
            tx.focus_when_shown("search", false);
            if self.search.source == Source::YouTube {
                self.send(Command::ExpectSearch);
            }
        }
    }

    fn press_circle(&mut self) {
        if self.layout.get().height < metrics::NAV_FOLD_HEIGHT {
            // There is no room for the bar, so the circle opens the places as a menu.
            self.overlay = Some(Overlay::Places);
        } else {
            self.unfold();
        }
    }

    /// Opens the menu of the song that is playing.
    pub(crate) fn song_menu(&mut self, at: At) {
        if let Some(track) = self.now.player.track.clone() {
            self.overlay = Some(Overlay::Song {
                track,
                from: None,
                row: None,
                at,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use sung_theme::contrast;
    use sung_theme::hct::Rgb;

    use super::*;

    #[test]
    fn second_lines_on_glass_can_be_read_at_every_strength() {
        let covers = [
            None,
            Some(0xc6_2828),
            Some(0xff_ee00),
            Some(0x10_1080),
            Some(0x80_8080),
        ];
        for (dark, high, cover) in [(false, false), (true, false), (false, true), (true, true)]
            .into_iter()
            .flat_map(|(dark, high)| covers.map(|cover| (dark, high, cover)))
        {
            let t = Theme::neutral(dark, high);
            let t = cover.map_or(t, |rgb| t.with_tint(Rgb::from_u32(rgb)));
            let glass = regular(&t);
            for percent in 0..=100_u8 {
                let env = Env {
                    strength: f32::from(percent) / 100.0,
                    increased_contrast: high,
                    ..Env::default()
                };
                let ink = quiet_ink(&env, &glass);
                for share in [state::HOVER, state::PRESS] {
                    let ratio = contrast::ratio(ink, env.fill(&glass, share));
                    assert!(ratio >= contrast::TEXT, "{ratio} at {percent}, dark {dark}");
                }
            }
        }
    }
}
