//! The message at the bottom of the window (M `/components/snackbar/guidelines`): one at a time,
//! on glass of the inverse colours, out from behind the player and back there.
//!
//! It is a piece of the group of the player, because it stands 8 from it, and glass that close
//! belongs together.

use rune::{El, LiveRegion, Tx, col, row, text};
use rusty_glass::{Glass, Group};
use sung_assets::CLOSE;
use sung_language::tr;
use sung_model::{Command, Notice, NoticeKind};
use sung_theme::{metrics, motion, space, type_scale};
use sung_ui::{Button, IconButton, Look, weighed};

use crate::App;
use crate::choosing;
use crate::layout::Span;
use crate::{player, playing};

/// The room for the highest one, with its answer under two lines, and the gap under it.
pub(crate) const ROOM: f32 =
    metrics::SNACKBAR_LINES - metrics::SNACKBAR_PAD + metrics::TARGET + 2.0 * space::S;

/// Where things stand that come out of the player.
pub(crate) struct Stand {
    /// The player, or the part of the window they are in the middle of without one.
    span: Span,
    /// From the window's foot to the player's top.
    floats: f32,
    player: bool,
}

impl Stand {
    pub(crate) fn of(app: &App) -> Self {
        let layout = app.layout.get();
        let over = playing::wants_bar(app);
        // Beside the cover and its controls where they have a side to themselves.
        let side = if layout.class.panes() > 1 {
            layout.width * 0.5
        } else {
            0.0
        };
        let whole = Span {
            x: side,
            width: layout.width - side,
        };
        let bar = layout.bar.filter(|_| over);
        Self {
            span: bar.unwrap_or(if app.full.is_some() {
                whole
            } else {
                layout.main
            }),
            floats: if over { layout.floating() } else { 0.0 },
            player: bar.is_some(),
        }
    }

    /// The most room there is across.
    pub(crate) fn most(&self) -> f32 {
        let margin = if self.player { 0.0 } else { space::L };
        self.span.width - 2.0 * margin
    }

    /// In the middle, or ending with it if there is not enough room.
    pub(crate) fn place(&self, width: f32) -> Span {
        let beside = self.span.width - width;
        let x = self.span.x + if beside < 0.0 { beside } else { beside * 0.5 };
        Span {
            x: x.round(),
            width,
        }
    }

    /// Whether there is a player to come out of.
    pub(crate) fn on_player(&self) -> bool {
        self.player
    }

    /// How far over the window's foot something stands that ends at `end`. The volume stands over
    /// the end of the player, and what would touch it goes above it.
    pub(crate) fn up(&self, app: &App, end: f32) -> f32 {
        let wide = metrics::VOLUME.0.min(self.span.width);
        let touches = self.player && end + space::S > self.span.end() - wide;
        let volume = if app.volume_open && touches {
            metrics::VOLUME_GAP + metrics::VOLUME.1
        } else {
            0.0
        };
        let foot = if self.floats > 0.0 {
            self.floats + space::S
        } else {
            app.layout.get().gutter + space::L
        };
        foot + volume
    }
}

/// The message, or the last one on its way back, in the strip of the player.
pub(crate) fn piece(app: &App, group: &mut Group) -> Option<El> {
    let shown = app.now.notices.last();
    if let Some(notice) = shown {
        *app.told.borrow_mut() = Some(notice.clone());
    }
    let told = app.told.borrow();
    let notice = told.as_ref()?;
    let t = app.theme();
    let glass = Glass::regular(t.inverse_surface, t.inverse_on_surface).prominent();
    let stand = Stand::of(app);
    let wanted = if notice.offer.is_some() {
        metrics::SNACKBAR_WIDE
    } else {
        metrics::SNACKBAR_WIDTH
    };
    // On a narrow window its sides are those of the bar.
    let width = if stand.most() < wanted + space::XXL {
        stand.most()
    } else {
        wanted
    };
    let left = stand.place(width).x;
    let mut up = stand.up(app, left + width);
    if app.chosen.is_some() {
        up += choosing::ROOM;
    }
    let mut piece = group
        .piece("snackbar", glass)
        .radius(metrics::SNACKBAR * 0.5)
        .shown(shown.is_some())
        .quick()
        .arrives()
        .child(words(app, &glass, notice, width));
    if stand.on_player() {
        piece = piece.behind("player");
    }
    Some(
        piece
            .el()
            .w(width)
            .role("status")
            .live_region(LiveRegion::Polite)
            .pin(Some(left), None, None, Some(up))
            .frame_motion(motion::DEFAULT_SPATIAL),
    )
}

/// What it says, with the buttons that answer it: one that does something, as Material allows no
/// more, and Dismiss. The words of another message fade through.
fn words(app: &App, glass: &Glass, notice: &Notice, width: f32) -> El {
    let t = &player::on_glass(app, glass);
    let id = notice.id;
    let button = |key: &str, label: &str, command: Command| {
        Button::new(t, key, label, Look::Text)
            .ink(t.on_surface)
            .build()
            .on_press(move |app: &mut App, _: &mut Tx| app.send(command.clone()))
    };
    let mut answers = Vec::new();
    if let Some(offer) = &notice.offer {
        answers.push(button("offer", &offer.label, (*offer.command).clone()));
    } else if notice.kind == NoticeKind::Undoable {
        answers.push(button("undo", tr!("Undo"), Command::Undo));
    }
    if stays(notice) {
        answers.push(
            IconButton::new(t, "dismiss", &CLOSE, tr!("Dismiss"))
                .build()
                .on_press(move |app: &mut App| app.send(Command::Dismiss(id))),
        );
    }
    let long = space::XL - space::XS;
    let says = text(notice.text.to_string())
        .font(weighed(type_scale::BODY_MEDIUM))
        .color(t.on_surface)
        .wrap()
        .max_lines(2)
        .min_w(0.0);
    let pad = metrics::SNACKBAR_PAD;
    // An answer of several words leaves no room beside it on a narrow window and goes under
    // (S `Snackbar.kt`, `actionOnNewLine`).
    let line = if notice.offer.is_some() && width < metrics::SNACKBAR_WIDE {
        col()
            .child(says.px(long).pt(pad))
            .child(row().justify_end().pr(space::XS).children(answers))
            .pb(space::XS)
    } else {
        let end = if answers.is_empty() { long } else { space::XS };
        row()
            .min_h(metrics::SNACKBAR)
            .pl(long)
            .pr(end)
            .gap(space::S)
            .center_y()
            .child(says.grow(1.0).py(pad))
            .children(answers)
    };
    let line = line.key(format!("notice {id}")).w_full();
    app.lively(line).transition(motion::through())
}

/// Whether a message waits for an answer. The others go away by themselves.
pub(crate) fn stays(notice: &Notice) -> bool {
    notice.kind == NoticeKind::Undoable || notice.offer.is_some()
}

/// The room a list leaves at its end for a message and for the bar of chosen songs, so that they
/// cover nothing for good.
pub(crate) fn room(app: &App) -> f32 {
    let notice = if app.now.notices.is_empty() {
        0.0
    } else {
        ROOM
    };
    let chosen = if app.chosen.is_some() {
        choosing::ROOM
    } else {
        0.0
    };
    notice + chosen
}
