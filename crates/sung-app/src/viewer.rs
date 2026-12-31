//! A cover by itself, as large as the window, to look at closely.

use rune::{
    Cx, Drag, El, Key, KeyEvent, Phase, SurfaceFit, Transition, Tx, WakeKey, WheelEvent, el, icon,
    text,
};
use sung_assets::{CLOSE, MINUS, PLUS};
use sung_language::tr;
use sung_model::Art;
use sung_theme::{metrics, motion, shape, space, state, type_scale};
use sung_ui::weighed;

use crate::App;
use crate::app::Overlay;
use crate::player;

/// Four times the window, as far as a cover of 3,000 pixels has anything more to show.
const MOST: f32 = 4.0;
/// One press of a button or a key.
const STEP: f32 = 1.25;
/// One notch of a wheel.
const NOTCH: f32 = 1.2;
/// Points a touchpad moves for the picture to grow by the factor e.
const GLIDE: f32 = 240.0;
/// What two clicks go to and back from.
const CLOSER: f32 = 2.5;
/// One press of an arrow key moves the picture by this share of the window.
const PAN: f32 = 0.2;

/// Less than any frame lasts, in seconds.
const SOON: f64 = 0.001;

/// How closely the cover is looked at, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Viewing {
    /// 1 shows all of it.
    zoom: f32,
    /// How far its middle is from the middle of the window.
    at: [f32; 2],
    /// Where that was when a drag began.
    held: Option<[f32; 2]>,
}

impl Default for Viewing {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            at: [0.0; 2],
            held: None,
        }
    }
}

/// A cover that is looked at, or was until a moment ago.
#[derive(Clone, Debug)]
pub(crate) struct Viewed {
    art: Art,
    title: String,
    /// Where it was when it was opened.
    from: Option<Rect>,
    /// Whether it has set out. It is drawn once where the cover is, because Rune lets nothing that
    /// comes in begin at less than half its size.
    out: bool,
    /// When it was first drawn.
    since: Option<f64>,
    /// Until when it is on its way back.
    until: Option<f64>,
}

/// Left, top, width and height.
type Rect = [f32; 4];

/// The side of the square a cover is drawn in when all of it is seen.
fn fitted([w, h]: [f32; 2]) -> f32 {
    (w.min(h) - 2.0 * space::XL).max(0.0)
}

impl Viewing {
    /// Zooms and leaves what is at `point` where it is, which is told from the window's middle.
    fn zoom(&mut self, zoom: f32, point: [f32; 2], window: [f32; 2]) {
        let zoom = if zoom.is_finite() {
            zoom.clamp(1.0, MOST)
        } else {
            1.0
        };
        let grown = zoom / self.zoom;
        for (at, point) in self.at.iter_mut().zip(point) {
            *at = point + (*at - point) * grown;
        }
        self.zoom = zoom;
        self.hold(window);
    }

    /// Moves it, never so far that the window shows more beside it than it must.
    fn move_to(&mut self, at: [f32; 2], window: [f32; 2]) {
        self.at = at;
        self.hold(window);
    }

    fn hold(&mut self, window: [f32; 2]) {
        let side = fitted(window) * self.zoom;
        for (at, room) in self.at.iter_mut().zip(window) {
            let over = ((side - room) * 0.5).max(0.0);
            *at = at.clamp(-over, over);
        }
    }

    /// Where the picture is in the window: left, top and side.
    fn place(&self, [w, h]: [f32; 2]) -> [f32; 3] {
        let side = fitted([w, h]) * self.zoom;
        [
            (w - side) * 0.5 + self.at[0],
            (h - side) * 0.5 + self.at[1],
            side,
        ]
    }
}

impl App {
    /// Opens a cover by itself.
    pub(crate) fn view_cover(&mut self, art: Art, title: String, tx: &mut Tx) {
        self.viewing = Viewing::default();
        self.viewed = Some(Viewed {
            art: art.clone(),
            title: title.clone(),
            from: None,
            out: false,
            since: None,
            until: None,
        });
        if let Some(cover) = self.cover_of(&art) {
            // The view knows it a frame later, and by then the picture has set out.
            tx.read_layout(cover, |app: &mut App, place, _| {
                if let Some(viewed) = &mut app.viewed {
                    viewed.from = place;
                }
            });
        }
        self.overlay = Some(Overlay::Cover { art, title });
    }

    /// The cover on the page behind it or in the bar, if that is what is looked at.
    fn cover_of(&self, art: &Art) -> Option<&'static str> {
        let on = self.now.player.track.as_ref();
        let on = on.is_some_and(|track| track.art.as_ref() == Some(art));
        on.then_some(if self.full.is_some() {
            "page cover"
        } else {
            "bar cover"
        })
    }

    /// Where that cover is now.
    fn cover_place(&self, cx: &Cx<Self>, art: &Art) -> Option<Rect> {
        let place = cx.window_layout(self.cover_of(art)?);
        let place = place.or(self.viewed.as_ref().and_then(|viewed| viewed.from));
        place.filter(|from| from[2] > 0.0 && !self.still())
    }

    /// Lets go of a cover that was looked at once it is back. Returns whether it has just gone.
    pub(crate) fn follow_viewed(&mut self, clock: f64, key: WakeKey, tx: &mut Tx) -> bool {
        let looks = matches!(self.overlay, Some(Overlay::Cover { .. }));
        let Some(viewed) = &mut self.viewed else {
            return false;
        };
        if looks {
            let since = *viewed.since.get_or_insert(clock);
            if viewed.out {
                return false;
            }
            viewed.out = clock > since;
            if viewed.out {
                tx.animated();
            } else {
                tx.wake_at_key(key, since + SOON);
            }
            return viewed.out;
        }
        let until = *viewed.until.get_or_insert(clock + motion::THERE_SECONDS);
        if clock < until {
            tx.wake_at_key(key, until);
            return false;
        }
        self.viewed = None;
        true
    }

    fn window_size(&self) -> [f32; 2] {
        let layout = self.layout.get();
        [layout.width, layout.height]
    }

    /// Zooms about the middle.
    fn zoom_by(&mut self, factor: f32) {
        let window = self.window_size();
        self.viewing
            .zoom(self.viewing.zoom * factor, [0.0; 2], window);
    }

    /// A key while a cover is looked at. Escape closes it by itself.
    pub(crate) fn view_key(&mut self, key: &KeyEvent) -> bool {
        let window = self.window_size();
        let [x, y] = self.viewing.at;
        let step = PAN * window[0].min(window[1]);
        match &key.key {
            Key::Text(text) if text == "+" || text == "=" => self.zoom_by(STEP),
            Key::Text(text) if text == "-" => self.zoom_by(STEP.recip()),
            Key::Text(text) if text == "0" => self.viewing = Viewing::default(),
            Key::Left => self.viewing.move_to([x + step, y], window),
            Key::Right => self.viewing.move_to([x - step, y], window),
            Key::Up => self.viewing.move_to([x, y + step], window),
            Key::Down => self.viewing.move_to([x, y - step], window),
            _ => return false,
        }
        true
    }

    fn view_wheel(&mut self, turned: &WheelEvent, tx: &mut Tx) {
        let window = self.window_size();
        let factor = match turned.ticks {
            Some(notches) => NOTCH.powf(notches),
            None => (turned.dy / GLIDE).exp(),
        };
        let point = [turned.x - window[0] * 0.5, turned.y - window[1] * 0.5];
        self.viewing.zoom(self.viewing.zoom * factor, point, window);
        if turned.ticks.is_some() {
            tx.animated();
        }
    }

    /// The picture follows the pointer; two clicks go closer or back; one beside it closes.
    fn view_drag(&mut self, drag: &Drag, tx: &mut Tx) {
        let window = self.window_size();
        match drag.phase {
            Phase::Down => self.viewing.held = Some(self.viewing.at),
            Phase::Move => {
                if let Some([x, y]) = self.viewing.held {
                    self.viewing.move_to([x + drag.dx, y + drag.dy], window);
                }
            }
            Phase::Up => {
                let held = self.viewing.held.take();
                if drag.cancelled {
                    self.viewing.at = held.unwrap_or(self.viewing.at);
                    return;
                }
                if drag.dx.hypot(drag.dy) > metrics::DRAG_STARTS {
                    return;
                }
                tx.animated();
                let [left, top, side] = self.viewing.place(window);
                let on =
                    (left..left + side).contains(&drag.x) && (top..top + side).contains(&drag.y);
                if !on {
                    self.overlay = None;
                } else if drag.clicks == 2 {
                    let closer = if self.viewing.zoom > 1.0 { 1.0 } else { CLOSER };
                    let point = [drag.x - window[0] * 0.5, drag.y - window[1] * 0.5];
                    self.viewing.zoom(closer, point, window);
                }
            }
        }
    }
}

/// The cover, the button that closes it and the three that zoom.
pub(crate) fn view(app: &App, cx: &Cx<App>, art: &Art, title: &str) -> El {
    let from = app.cover_place(cx, art);
    draw(app, art, title, from, true).modal(true, |app: &mut App| app.overlay = None)
}

/// A cover that was looked at, on its way back to the one it came out of. What leaves by itself
/// is only faded by Rune, with all that is in it, so it stays until it has arrived.
pub(crate) fn going_back(app: &App, cx: &Cx<App>) -> Option<El> {
    if matches!(app.overlay, Some(Overlay::Cover { .. })) {
        return None;
    }
    let Viewed { art, title, .. } = app.viewed.as_ref()?;
    let from = app.cover_place(cx, art)?;
    Some(draw(app, art, title, Some(from), false).inert())
}

fn draw(app: &App, art: &Art, title: &str, from: Option<Rect>, open: bool) -> El {
    let (glass, t) = player::glass(app);
    let window = app.window_size();
    let out = app.viewed.as_ref().is_none_or(|viewed| viewed.out);
    let [left, top, side] = app.viewing.place(window);
    // It is laid out where it is looked at and only drawn elsewhere, so what is in it is of one
    // size with it at every moment.
    let away = from.filter(|_| !(open && out));
    let (scale, aside, round) = match away {
        Some([x, y, wide, tall]) => {
            let scale = wide / side;
            let round = if app.full.is_some() {
                shape::LARGE / scale
            } else {
                shape::full(side)
            };
            let middle = side * 0.5;
            let aside = [
                x + wide * 0.5 - left - middle,
                y + tall * 0.5 - top - middle,
            ];
            (scale, aside, round)
        }
        None => (1.0, [0.0; 2], shape::LARGE),
    };
    let layers = {
        let small = app.covers.get(&art.0, metrics::VIEW_FIRST, app.scale.get());
        let large = app.covers.once(&art.0, metrics::VIEW, app.scale.get());
        let ready = large.is_here();
        let layer = |image: &rune::Image, key: &str| {
            el().key(key.to_owned())
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(image.pixels(), SurfaceFit::Fit)
                // What holds them has the name.
                .a11y_hidden()
        };
        // The large one comes in over the one that is there already.
        [
            layer(&small, "view small"),
            layer(&large, "view large")
                .opacity(if ready { 1.0 } else { 0.0 })
                .opacity_motion(motion::DEFAULT_EFFECTS),
        ]
    };
    let picture = el()
        .key("view picture")
        .absolute(left, top)
        .size(side, side)
        // A clip by itself changes its corners at once, and those of an element glide.
        .radius(round)
        .clip_rounded(round)
        .role("img")
        .label(tr!("Cover of {title}", title))
        .scale(scale)
        .offset(aside[0], aside[1])
        .motion(motion::DEFAULT_SPATIAL)
        // Not on the picture itself, which would then have no way in either.
        .child(el().w_full().h_full().mount_whole().children(layers));
    let picture = match from {
        // It moves the whole way itself.
        Some(_) => picture.transition(Transition::none()),
        None => motion::grow(picture),
    };

    let env = app.glass.env();
    let high = metrics::TARGET;
    let mut group = app.glass.group("view");
    let close = group
        .piece("close view", glass)
        .size(high, high)
        .pill()
        .arrives()
        .label(tr!("Close"))
        .on_press(|app: &mut App| app.overlay = None)
        .inked(icon(CLOSE.at(metrics::GLYPH), metrics::GLYPH))
        .el()
        .autofocus()
        .absolute(window[0] - high - space::S, space::S);
    let (hover, press) = (
        env.fill(&glass, state::HOVER),
        env.fill(&glass, state::PRESS),
    );
    let button = |key: &str, label: &str, inside: El, wide: f32, on: bool| {
        let button = el()
            .key(key.to_owned())
            .size(wide, high)
            .center()
            .radius(shape::full(high))
            .role("button")
            .label(label)
            .child(inside.opacity(if on { 1.0 } else { state::DISABLED }));
        if on {
            sung_ui::ring(
                &t,
                button.focusable(true).hover_fill(hover).press_fill(press),
            )
        } else {
            button.disabled(true)
        }
    };
    let zoom = app.viewing.zoom;
    let glyph = |glyph: &'static sung_assets::Glyph| {
        icon(glyph.at(metrics::GLYPH), metrics::GLYPH).color(t.on_surface)
    };
    let percent = format!("{:.0}%", zoom * 100.0);
    let all = tr!("{percent}, show all", percent);
    let percent = text(percent)
        .font(weighed(type_scale::tabular(type_scale::LABEL_LARGE)))
        .color(t.on_surface);
    let (out, reset, closer) = (zoom > 1.0, app.viewing != Viewing::default(), zoom < MOST);
    let buttons = [
        button("view out", tr!("Zoom out"), glyph(&MINUS), high, out)
            .on_press(|app: &mut App| app.zoom_by(STEP.recip())),
        button("view reset", &all, percent, metrics::VIEW_PERCENT, reset)
            .on_press(|app: &mut App| app.viewing = Viewing::default()),
        button("view in", tr!("Zoom in"), glyph(&PLUS), high, closer)
            .on_press(|app: &mut App| app.zoom_by(STEP)),
    ];
    let wide = 2.0 * high + metrics::VIEW_PERCENT;
    let zooms = group
        .piece("view zoom", glass)
        .size(wide, high)
        .pill()
        .arrives()
        .child(
            rune::row()
                .role("toolbar")
                .label(tr!("Zoom"))
                .children(buttons),
        )
        .el()
        .absolute(
            ((window[0] - wide) * 0.5).round(),
            window[1] - high - space::L,
        );
    // They lie where the page has glass of its own, so on the way back they are gone at once.
    let pieces = [close, zooms].into_iter().filter(|_| open);
    let ground = el()
        .key("view ground")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(t.surface)
        .transition(motion::fade());
    // Without a place to go back to all of it fades together.
    let way = Transition::asymmetric(
        Transition::none(),
        if open {
            motion::fade()
        } else {
            Transition::none()
        },
    );
    el().key("dialog")
        .absolute(0.0, 0.0)
        .size(window[0], window[1])
        .role("dialog")
        .label(tr!("Cover of {title}", title))
        .transition(way)
        .children(open.then_some(ground))
        .child(
            el().key("view")
                // Rune fades in whatever is new and says nothing about it, and the picture has a
                // way of its own.
                .transition(Transition::none())
                .absolute(0.0, 0.0)
                .size(window[0], window[1])
                .on_drag(|app: &mut App, drag, tx| app.view_drag(drag, tx))
                .child(picture),
        )
        .child(group.el(el().w_full().h_full().children(pieces)))
        // Over the buttons as well, which float over the picture.
        .on_wheel(|app: &mut App, turned: WheelEvent, tx: &mut Tx| {
            app.view_wheel(&turned, tx);
            true
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS: [[f32; 2]; 5] = [
        [420.0, 760.0],
        [1200.0, 800.0],
        [1800.0, 600.0],
        [800.0, 800.0],
        [40.0, 30.0],
    ];

    /// Every mix of zooms and points, one after the other, as a hand would leave them.
    fn walk(mut then: impl FnMut(Viewing, Viewing, [f32; 2], [f32; 2])) {
        for window in WINDOWS {
            let mut now = Viewing::default();
            for i in 0..400_u16 {
                let part = |by: f32| (f32::from(i) * by).fract() - 0.5;
                let point = [part(0.618) * window[0], part(0.414) * window[1]];
                let factor = 1.0 + part(0.732);
                let before = now;
                now.zoom(now.zoom * factor, point, window);
                then(before, now, point, window);
            }
        }
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let mut held = 0;
        walk(|before, now, point, window| {
            for axis in 0..2 {
                let over = (fitted(window) * now.zoom - window[axis]) * 0.5;
                // At its edge the picture stays in the window instead.
                if now.at[axis].abs() < over - 0.01 {
                    let was = (point[axis] - before.at[axis]) / before.zoom;
                    let is = (point[axis] - now.at[axis]) / now.zoom;
                    assert!((was - is).abs() < 0.05, "{before:?} {now:?} {point:?}");
                    held += 1;
                }
            }
        });
        assert!(held > 500, "only {held} looked at");
    }

    #[test]
    fn the_window_shows_nothing_beside_a_picture_that_is_larger() {
        walk(|_, now, _, window| {
            assert!((1.0..=MOST).contains(&now.zoom), "{now:?}");
            let [left, top, side] = now.place(window);
            for (at, room) in [(left, window[0]), (top, window[1])] {
                if side >= room {
                    assert!(
                        at <= 0.01 && at + side >= room - 0.01,
                        "{now:?} in {window:?}"
                    );
                } else {
                    assert!(
                        (at - (room - side) * 0.5).abs() < 0.01,
                        "{now:?} in {window:?}"
                    );
                }
            }
        });
    }

    #[test]
    fn a_wheel_gone_mad_shows_all_of_it() {
        for zoom in [f32::NAN, f32::INFINITY, -3.0, 0.0] {
            let mut now = Viewing::default();
            now.zoom(2.0, [30.0, 40.0], WINDOWS[1]);
            now.zoom(zoom, [30.0, 40.0], WINDOWS[1]);
            assert_eq!(now.place(WINDOWS[1]), Viewing::default().place(WINDOWS[1]));
        }
    }
}
