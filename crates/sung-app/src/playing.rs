//! The now playing page: the cover, and controls of glass on it.
//!
//! The cover is the page. Previous, play and next float over its lower part; three seconds after
//! a pause the two at the sides go back into play and leave the picture alone, and they come out
//! again for a pointer, a key, focus or play itself. Everything else on the page is still.

use std::sync::Arc;

use rune::{Edge, El, SurfaceFit, Tx, col, el, icon, row};
use rusty_glass::Glass;
use sung_assets::{CHEVRON, Glyph, MORE, NEXT, PAUSE, PLAY, PREVIOUS};
use sung_language::tr;
use sung_model::{Command, Status, Track};
use sung_theme::{Theme, glow, metrics, motion, shape, space, state, type_scale};
use sung_ui::{line, loading_in};

use crate::App;
use crate::app::{At, Face, Overlay, SIDES, Side};
use crate::layout::Layout;
use crate::moving::Again;
use crate::nav::Page;
use crate::parts::{COVER, Room, Slot, song_cover};
use crate::player::{self, Buttons, seek};
use crate::pulling::Pull;
use crate::{ring, stage, tops, words};

/// Everything on the page under the cover: the title, the slider, the row of buttons and the
/// gaps between them.
const BELOW: f32 = space::XL
    + 2.0 * space::XL
    + space::S
    + metrics::TARGET
    + space::S
    + metrics::TARGET
    + space::XL;

/// How far the glyph of an icon button stands in from the side of its target. The buttons at the
/// ends of a row reach out by this, so that what one sees stands on the edges of the cover.
const GLYPH_IN: f32 = (metrics::TARGET - metrics::GLYPH) * 0.5;

/// How large the cover is on the page.
pub(crate) fn cover_size(layout: &Layout) -> f32 {
    let height = layout.height - metrics::HEADER - BELOW;
    let width = if layout.class.panes() > 1 {
        (layout.width - 3.0 * space::HUGE) * 0.5
    } else {
        layout.width - 2.0 * layout.class.margin()
    };
    let room = height.min(width).min(metrics::PLAYING_COVER);
    room.max(metrics::PLAYING_COVER_LEAST)
}

/// Where the page is when it is open. This stays, so that it can say how fast a page goes that was
/// let go a moment ago: the page itself could only have said so before.
pub(crate) fn room(app: &App) -> El {
    let room = el().absolute(0.0, 0.0).w_full().h_full();
    let room = room.children(page(app));
    if app.still() {
        room
    } else {
        room.child_exit_motion(app.pull.out(app.layout.get().height))
    }
}

/// The page, if it is open.
fn page(app: &App) -> Option<El> {
    let face = app.full?;
    let track = app.now.player.track.as_ref()?;
    let layout = app.layout.get();
    let t = &app.theme();
    let wide = layout.class.panes() > 1;
    let staged = app.is_staged();
    let all = [
        (Face::Cover, tr(app.scene().name())),
        (Face::Lyrics, tr!("Lyrics")),
        (Face::Queue, tr!("Queue")),
    ];
    // Another setting than the cover can have the page to itself on a wide window too.
    let faces = if wide && !staged { &all[1..] } else { &all };
    let shown = if wide && !staged && face == Face::Cover {
        Face::Lyrics
    } else {
        face
    };
    let cover = cover_size(&layout);
    // In the middle of the height there is, and from the top once it has to scroll.
    let standing = |column: El| {
        faceless(col())
            .min_h(layout.height)
            .pt(metrics::HEADER)
            .shrink_by(0.0)
            .justify_center()
            .child(column)
    };
    let mut choice = Choice {
        faces,
        shown,
        cell: metrics::FACES,
    };
    let body = if staged && (wide || shown == Face::Cover) {
        choice.cell = cell(&layout, faces);
        stage::body(app, t, track, |room| beside_cover(app, t, shown, room))
    } else if wide {
        let beside = (layout.width - cover - 3.0 * space::HUGE).min(metrics::LYRICS_MAX);
        let room = Room {
            top: 0.0,
            bottom: crate::notice::room(app),
        };
        let text = beside_cover(app, t, shown, room);
        let shine = if app.now.settings.stage.glow {
            // As far as the edge of the page.
            glow::BLUR
        } else {
            space::XL
        };
        row()
            .w_full()
            .h_full()
            .px(space::HUGE)
            .gap(space::HUGE)
            .justify_center()
            .child(
                col()
                    .h_full()
                    .shrink_by(0.0)
                    .scroll(rune::ScrollSpec::default())
                    // Room for the shadow, which the scroll area would cut.
                    .px(shine)
                    .mx(-shine)
                    .child(standing(column(app, t, track, cover))),
            )
            .child(col().w(beside).h_full().pt(metrics::HEADER).child(text))
    } else {
        choice.cell = cell(&layout, faces);
        if shown == Face::Cover {
            faceless(col())
                .key("face cover")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .items_center()
                .child(standing(column(app, t, track, cover)))
        } else {
            let room = Room {
                top: 0.0,
                bottom: space::L + crate::notice::room(app),
            };
            col()
                .key("face words")
                .transition(motion::fade())
                .transition_motion(motion::DEFAULT_EFFECTS, words_leave(app))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .pt(metrics::HEADER)
                .pb(layout.floating())
                .items_center()
                .child(beside_cover(app, t, shown, room).max_w(metrics::LYRICS_MAX))
        }
    };
    let page = col()
        .key("now playing")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .role("main")
        .label(tr!("Now playing"))
        .child(
            // The spring carries the page a little past the top, so its ground reaches below it.
            el().absolute(0.0, 0.0)
                .w_full()
                .h(layout.height + space::HUGE)
                .fill(t.surface)
                .children(background(app))
                .children(app.weather([0.0; 2], [layout.width, layout.height])),
        )
        // Before what it lies over, because it stands above it, and above what closes the choice.
        .child(top(app, &layout, &choice).paint_order(2))
        // A press beside the choice of a stage closes it.
        .children(app.scenery.sheet.then(|| {
            let beside = el()
                .key("beside stages")
                .label(tr!("Close"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .paint_order(1);
            beside.on_press(|app: &mut App, tx: &mut Tx| {
                app.close_stages(tx);
            })
        }))
        // What cannot be pressed under that is nothing to stop at with the keyboard either.
        .child(if app.scenery.sheet { body.inert() } else { body })
        .on_pointer_move(|app: &mut App, _: rune::PointerPress| app.untuck())
        .on_drag(App::pull);
    // Dark in a light window, the page has its colour itself too: whoever reads the contrast of a
    // text looks for the ground in what holds it, and would find the window's.
    let page = if app.is_page_dark() {
        page.fill(t.surface)
    } else {
        page
    };
    let page = app.pull.place(page);
    // It comes up from the bar and goes back there.
    Some(motion::slide(page, Edge::Bottom, app.still()))
}

/// How wide the choice of a face is for each of them.
fn cell(layout: &Layout, faces: &[(Face, &str)]) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "two or three faces")]
    let count = faces.len() as f32;
    // What the circles, the gaps beside them and the padding leave.
    let circles = if layout.compact() { 1.0 } else { 3.0 };
    let side = edge(layout) + circles * (metrics::TARGET + space::S) + space::XS;
    ((layout.width - 2.0 * side) / count)
        .floor()
        .min(metrics::FACES)
}

/// Which face to show: the marks in the middle of the page's top.
struct Choice<'a> {
    faces: &'a [(Face, &'static str)],
    shown: Face,
    /// The width of one.
    cell: f32,
}

impl Choice<'_> {
    fn cells(&self) -> Vec<(&'static str, f32)> {
        let name = |(_, name): &(Face, &'static str)| (*name, self.cell);
        self.faces.iter().map(name).collect()
    }

    fn width(&self) -> f32 {
        tops::marks_width(&self.cells())
    }
}

/// From the window's sides to the circles at the top. On a narrow window they stand on the line
/// of the cover, the words and the player bar.
fn edge(layout: &Layout) -> f32 {
    if layout.compact() {
        layout.class.margin()
    } else {
        metrics::PANE_GAP
    }
}

/// Close, the choice of a face and More: three pieces of glass that the page scrolls beneath.
fn top(app: &App, layout: &Layout, choice: &Choice<'_>) -> El {
    let (glass, on_glass) = player::glass(app);
    let edge = edge(layout);
    let high = metrics::TARGET;
    let shown = app.has_controls();
    let mut group = app.glass.group("page top");
    let close = group
        .piece("close page", glass)
        .size(high, high)
        .pill()
        .label(tr!("Close"))
        .shown(shown)
        .on_press(App::close_full)
        .inked(icon(CHEVRON.at(metrics::GLYPH), metrics::GLYPH).rotate(std::f32::consts::FRAC_PI_2))
        .el()
        .autofocus()
        .absolute(edge, space::S);
    let chosen = choice
        .faces
        .iter()
        .position(|(face, _)| *face == choice.shown);
    let faces: Vec<Face> = choice.faces.iter().map(|(face, _)| *face).collect();
    let cells = choice.cells();
    let marks = tops::marks(app, &glass, "faces", tr!("Show"), &cells, chosen);
    let marks = marks.on_choose(move |app: &mut App, i, tx: &mut Tx| {
        if let Some(face) = faces.get(i) {
            app.turn(*face, tx);
        }
    });
    let choices = group
        .piece("page faces", glass)
        .size(choice.width(), high)
        .pill()
        .shown(shown)
        .child(marks)
        .el()
        // In the middle between Close and More at every width, not over what stands beneath them.
        .absolute(((layout.width - choice.width()) * 0.5).round(), space::S);
    let open = matches!(&app.overlay, Some(Overlay::Song { at: At::Control(key), .. }) if key == "playing more");
    let more = group
        .piece("playing more", glass)
        .size(high, high)
        .pill()
        .label(tr!("More"))
        .shown(shown)
        .on_press(|app: &mut App| app.song_menu(At::Control("playing more".to_owned())))
        .inked(icon(MORE.at(metrics::GLYPH), metrics::GLYPH))
        .el()
        .has_popup(rune::HasPopup::Menu)
        .expanded(open)
        .absolute(layout.width - edge - high, space::S);
    // Before More, whose menu has the same where there is no room for it.
    let buttons = stage::has_button(app).then(|| {
        let x = |nth: f32| layout.width - edge - high - nth * (high + space::S);
        [
            // From left to right, as the keyboard goes.
            stage::fill_button(app, &mut group, glass, x(2.0)),
            stage::button(app, &mut group, glass, x(1.0)),
        ]
    });
    let panel = stage::panel(app, &mut group, glass, &on_glass);
    group
        .el(el()
            .w_full()
            .h_full()
            .children([close, choices])
            .children(buttons.into_iter().flatten())
            .child(more)
            .child(panel))
        .absolute(0.0, 0.0)
        .size(layout.width, metrics::HEADER + stage::panel_room(app))
}

/// Whether the player bar floats over the page: where the cover and its controls are not shown.
pub(crate) fn wants_bar(app: &App) -> bool {
    match app.full {
        None => true,
        Some(_) if app.is_staged() => true,
        Some(Face::Cover) => false,
        Some(_) => app.layout.get().class.panes() == 1,
    }
}

/// The cover's colours behind everything, changing slowly with the song.
pub(crate) fn background(app: &App) -> Option<El> {
    if let Some(other) = stage::background(app, &app.theme()) {
        return Some(other);
    }
    wash(app)
}

/// The same without what was chosen for this page alone.
pub(crate) fn wash(app: &App) -> Option<El> {
    let background = app.background.borrow();
    let (name, pixels) = background.picture()?;
    Some(
        el().key(format!("wash {name} {}", app.theme().dark))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .pixels_fit(pixels, SurfaceFit::Stretch)
            .inert()
            .a11y_hidden()
            .transition(motion::over(motion::SLOW_EFFECTS)),
    )
}

/// The words or the queue. One is gone before the other can be read, as in the pane beside a
/// page. They end between the controls and the player: glass covers only a part of a line, and the
/// rest of it would stand out around it.
fn beside_cover(app: &App, t: &Theme, face: Face, room: Room) -> El {
    let (name, content) = match face {
        Face::Queue => ("page face queue", crate::queue::content(app, t, true, room)),
        Face::Cover | Face::Lyrics => (
            "page face lyrics",
            crate::lyrics::content(app, t, true, room),
        ),
    };
    let shown = el().key(name).absolute(0.0, 0.0).w_full().h_full();
    let content = col().w_full().h_full().mount_whole().child(content);
    el().w_full().h_full().child(
        app.lively(shown)
            .transition(motion::through())
            .child(app.steady(content)),
    )
}

/// How the words or the queue go when the cover comes. It flies over them, unless motion is reduced:
/// then it is there, and they would be read on it.
fn words_leave(app: &App) -> rune::Anim {
    if app.still() {
        rune::Anim::INSTANT
    } else {
        motion::FAST_EFFECTS.into()
    }
}

/// `holder` is there and gone at once, and what it holds comes in by itself. The transport is glass,
/// which cannot be drawn within something that fades, and the cover flies. When the face with them
/// goes, its title goes too, so it is not read through the words that come.
fn faceless(holder: El) -> El {
    holder.transition(rune::Transition::none())
}

/// The cover with the transport on it, and under it the title, the slider and the rest.
fn column(app: &App, t: &Theme, track: &Arc<Track>, cover: f32) -> El {
    let page = Buttons { app, t, page: true };
    let queue = &app.now.queue;
    let next = queue.items.get(queue.current.map_or(0, |at| at + 1));
    if let Some(art) = next.and_then(|item| item.track.art.as_ref()) {
        // The next song's is loaded while this one plays, so the two change without a wait.
        app.covers.song(&art.0, cover, app.scale.get());
    }
    let ringed = app.is_ringed();
    let side = if ringed { ring::inner(cover) } else { cover };
    let art = song_cover(app, track.art.as_ref(), side, Slot::Page)
        .radius(if ringed { 0.0 } else { shape::LARGE })
        .build()
        .key("page cover")
        .matched(COVER)
        .matched_motion(motion::DEFAULT_SPATIAL)
        .children(app.film());
    let art = if ringed {
        ring::around(app, art, cover)
    } else {
        ring::back(app, art.shadow(8.0, 24.0, rune::Color::BLACK.alpha(0.2)))
    };
    let (second, id) = match &app.now.player.status {
        Status::Failed(problem) => (words::song_problem(problem), None),
        _ => (
            track.artist_line(),
            track.artists.first().and_then(|artist| artist.id.clone()),
        ),
    };
    let mut artist = line(second, type_scale::BODY_LARGE, t.on_surface_variant);
    if let Some(id) = id {
        let to = sung_model::CollectionId {
            kind: sung_model::CollectionKind::Artist,
            id,
        };
        artist = sung_ui::ring(
            t,
            artist
                .key("page artist")
                .role("link")
                .focusable(true)
                .radius(shape::EXTRA_SMALL)
                .hover_fill(state::hover(t.on_surface))
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.open(Page::Collection(to.clone()), tx);
                }),
        );
    }
    let title = row()
        .w_full()
        .h(2.0 * space::XL)
        .center_y()
        .child(
            col()
                .key(format!("page words {}", track.id.0))
                .transition(motion::through())
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .child(line(&*track.title, type_scale::TITLE_LARGE, t.on_surface))
                .child(player::unseen(app, t, artist)),
        )
        .children((app.now.settings.desk.stars).then(|| resting(app, page.star(track))))
        .child(resting(app, page.like(track).mr(-GLYPH_IN)));
    // The volume takes what the four buttons leave, if that is enough to aim at.
    let level = cover + 2.0 * GLYPH_IN - 4.0 * metrics::TARGET - 2.0 * space::S;
    let rest = row()
        .w_full()
        .justify_between()
        .child(page.shuffle().ml(-GLYPH_IN))
        .child(page.repeat())
        .child(page.mute())
        .children((level >= metrics::VOLUME_LEAST).then(|| page.volume_slider(level)))
        .child(page.outputs().mr(-GLYPH_IN));
    faceless(col())
        .w(cover)
        .shrink_by(0.0)
        .child(
            faceless(el())
                .size(cover, cover)
                .children(stage::glow(app, t, cover, side))
                .child(art)
                .child(transport(app, cover)),
        )
        .child(el().h(space::XL))
        .child(title)
        .child(el().h(space::S))
        .child(resting(app, seek(app, t, track, cover, true)))
        .child(el().h(space::S))
        .child(resting(app, rest))
        .children(crate::sounds::told(app))
}

/// Controls under the cover, which rest with those on the glass.
fn resting(app: &App, controls: El) -> El {
    let there = app.has_controls();
    let controls = controls
        .opacity(if there { 1.0 } else { 0.0 })
        .opacity_motion(motion::DEFAULT_EFFECTS);
    if there { controls } else { controls.inert() }
}

/// Previous, play and next over the cover's lower part.
fn transport(app: &App, cover: f32) -> El {
    let t = if app.is_ringed() {
        app.theme()
    } else {
        app.on_cover.get()
    };
    let player = &app.now.player;
    let playing = player.status == Status::Playing;
    let (tone, ink) = t.glass();
    let quiet = Glass::icon(tone, ink);
    let quiet = if t.is_tinted() {
        quiet.prominent()
    } else {
        quiet
    };
    let loud = Glass::icon(t.accent, t.on_accent).prominent();
    let (side_w, side_h) = metrics::SIDE_PAGE;
    let (play_w, play_h) = metrics::PLAY_PAGE;
    let mut group = app.glass.group("transport");
    let (aboard, shown) = (app.has_boarded(), app.has_controls());
    // They come out of play with the page, and after a pause at their own pace.
    let brisk = app.travels();
    let side = |group: &mut rusty_glass::Group,
                key: &str,
                label: &str,
                glyph: &'static Glyph,
                command: Command| {
        let piece = group
            .piece(key, quiet)
            .size(side_w, side_h)
            .pill()
            .behind("page play")
            .shown(aboard && shown && !app.tucked);
        let piece = if brisk { piece.quick() } else { piece };
        piece
            .label(label)
            .on_press(move |app: &mut App| {
                app.untuck();
                app.send(command.clone());
            })
            .inked(icon(glyph.at(metrics::GLYPH_LARGE), metrics::SIDE_GLYPH))
            .el()
    };
    let [previous, following] = SIDES;
    let back = side(
        &mut group,
        previous,
        tr!("Previous"),
        &PREVIOUS,
        Command::Previous,
    );
    let next = side(&mut group, following, tr!("Next"), &NEXT, Command::Next);
    // Each has a key of its own: a sign that took the other's place would have no ink until the
    // glass changes its colour.
    let sign = if player.status == Status::Loading {
        loading_in(t.on_accent, metrics::GLYPH_LARGE).key("page waits")
    } else {
        let glyph = if playing { &PAUSE } else { &PLAY };
        icon(glyph.at(metrics::GLYPH_LARGE), metrics::GLYPH_LARGE).key("page sign")
    };
    let play = group
        .piece("page play", loud)
        .size(play_w, play_h)
        // Round when stopped and squarer while it plays, as play in the bar changes shape.
        .radius(if playing {
            shape::EXTRA_LARGE
        } else {
            shape::full(play_h)
        })
        .shown(aboard && shown)
        .label(if playing { tr!("Pause") } else { tr!("Play") })
        .on_press(|app: &mut App| {
            app.untuck();
            app.send(Command::Toggle);
        })
        .inked(sign)
        .el();
    let room = (cover - play_w - 2.0 * side_w - 2.0 * space::S) * 0.5;
    let group = group
        .el(row().gap(space::S).child(back).child(play).child(next))
        .pin(Some(room.round()), None, None, Some(space::L));
    // The cover flies over everything else in the window, and these stay on it.
    if app.travels() && app.overlay.is_none() {
        group.raise()
    } else {
        group
    }
}

impl App {
    /// Closes the now playing page.
    fn close_full(&mut self, tx: &mut Tx) {
        self.guard(Again::Nothing, tx);
        self.leave_full(tx);
    }

    /// Goes back from the now playing page to what is beneath it, and the keyboard to where it was
    /// there (WCAG 2.4.3). Without that it would land on whatever comes last on the page.
    pub(crate) fn leave_full(&mut self, tx: &mut Tx) {
        self.full = None;
        let before = self.beneath.take();
        if tx.by_keys() {
            tx.focus_when_shown(before.unwrap_or_else(|| "player song".to_owned()), true);
        }
    }

    /// Opens the now playing page at a face, or turns it to another.
    pub(crate) fn turn(&mut self, face: Face, tx: &mut Tx) {
        if self.full.is_none() {
            self.guard(Again::Nothing, tx);
            self.pull = Pull::default();
            self.beneath = tx.focused().map(str::to_owned);
            // The page is not yet where the cover is, and would cut it off at its upper edge.
            tx.unclipped_flights();
        }
        self.full = Some(face);
        self.paned = None;
        if face == Face::Cover {
            self.untuck();
        }
    }

    /// The list that stands on the now playing page, alone or beside the cover.
    fn list_on_page(&self) -> Option<Side> {
        let wide = self.layout.get().class.panes() > 1;
        match self.full? {
            // Where there is room the words stand beside the cover.
            Face::Cover => (wide && !self.is_staged()).then_some(Side::Lyrics),
            Face::Lyrics => Some(Side::Lyrics),
            Face::Queue => Some(Side::Queue),
        }
    }

    /// Puts a list that has come on the page at the line or the song that is on, whatever brought
    /// it: a button, another stage, a video that is not there or a wider window.
    pub(crate) fn follow_pane(&mut self, tx: &mut Tx) {
        let pane = self.list_on_page();
        if std::mem::replace(&mut self.paned, pane) != pane
            && let Some(side) = pane
        {
            self.reveal(side, tx);
        }
    }
}
