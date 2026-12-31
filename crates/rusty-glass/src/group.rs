//! The elements an app writes.

use std::fmt;
use std::rc::Rc;

use rune::el::PressFn;
use rune::{Color, El, IntoPressHandler, Live, TextStyle, Tx, TxHandler};

use crate::colour;
use crate::material::Glass;
use crate::piece::{Spec, Travel, length};
use crate::render::BLEED;
use crate::stage::{Stage, flat};

/// Tags of this crate's slots. An app with slots of its own must not use them.
pub(crate) const GROUP: u32 = 0x676c_6101;
pub(crate) const PIECE: u32 = 0x676c_6102;

/// Width of the focus ring, and how far it starts from the glass, in points. Material 3's `Focus`
/// state asks for a ring outside of the container.
const RING: f32 = 2.0;
/// Width of its second stroke, which lies between the ring and the glass.
const INVERSE: f32 = 1.0;

/// A group under construction: pieces that share one surface. See [`Stage::group`].
///
/// Make the pieces, lay out their elements in any container, and hand that to [`el`](Self::el).
///
/// ```
/// use rune::{Color, El, row};
/// use rusty_glass::material3::{Scheme, type_scale::LABEL_LARGE};
/// use rusty_glass::Stage;
///
/// struct App { glass: Stage, scheme: Scheme, playing: bool }
///
/// fn transport(app: &App) -> El {
///     let mut group = app.glass.group("transport");
///     let play = group
///         .piece("play", app.scheme.glass_prominent())
///         .size(128.0, 64.0)
///         .radius(28.0)
///         .text("Play", LABEL_LARGE)
///         .on_press(|app: &mut App| app.playing = !app.playing)
///         .el();
///     // Slides out from behind the other while something plays, and back when nothing does.
///     let next = group
///         .piece("next", app.scheme.glass())
///         .size(80.0, 64.0)
///         .pill()
///         .behind("play")
///         .shown(app.playing)
///         .text("Next", LABEL_LARGE)
///         .on_press(|_: &mut App| {})
///         .el();
///     group.el(row().gap(8.0).child(play).child(next))
/// }
/// ```
///
/// # Order and number
///
/// Pieces are written back to front. A piece that comes out from behind another lies behind it
/// wherever it is written. The first [`MAX_PIECES`](crate::MAX_PIECES) written are glass. Any further ones are opaque.
#[derive(Debug)]
pub struct Group {
    stage: Stage,
    id: u32,
    alive: Rc<()>,
    seen: Vec<u32>,
    /// Whether something in it is as narrow, or as low, as it has to be.
    yields: [bool; 2],
    /// How far its glass can lie outside of its container, on every side.
    reach: [f32; 2],
    /// Whether it lies over what comes after it in its parent.
    over: bool,
}

/// `key` with the name of the group before it.
pub(crate) fn scoped(group: u32, key: &str) -> String {
    format!("glass {group}/{key}")
}

impl Group {
    pub(crate) fn new(stage: Stage, id: u32, alive: Rc<()>) -> Self {
        Self {
            stage,
            id,
            alive,
            seen: Vec::new(),
            yields: [false; 2],
            reach: [0.0; 2],
            over: false,
        }
    }

    /// Starts a piece of `glass`. `key` tells the pieces of the group apart, and is the key of
    /// the element too.
    pub fn piece(&mut self, key: &str, glass: Glass) -> Piece<'_> {
        Piece {
            spec: Spec {
                radii: [0.0; 4],
                turns: false,
                pressed: None,
                glass,
                other: None,
                behind: None,
                shown: true,
                turn: (0, 1),
                travel: Travel::Slides,
                quick: false,
                arrives: false,
                disabled: false,
            },
            group: self,
            key: key.into(),
            root: rune::effect(PIECE),
            content: Vec::new(),
            press: None,
        }
    }

    /// `key` with the name of this group before it, for what knows all keys of the window.
    pub(crate) fn scoped(&self, key: &str) -> String {
        scoped(self.id, key)
    }

    /// What is written here becomes narrower, or lower if it is `vertical`, where there is less room,
    /// so the container has to as well: Rune makes one in the middle of a row or a column as large as
    /// what is in it wants.
    pub(crate) fn yields(&mut self, vertical: bool) {
        let [narrower, lower] = &mut self.yields;
        *(if vertical { lower } else { narrower }) = true;
    }

    /// Has the group lie over what comes after it in the same parent.
    pub(crate) fn lies_over(&mut self) {
        self.over = true;
    }

    /// Whether glass of the piece `key` can be seen, also while it goes.
    pub(crate) fn shows(&self, key: &str) -> bool {
        self.stage.shows(self.id, key)
    }

    /// Has the surface go on for `points` past the container on every side, for a piece that has no
    /// place in the layout. What lies past the surface is not drawn.
    pub(crate) fn reaches(&mut self, points: [f32; 2]) {
        for (reach, points) in self.reach.iter_mut().zip(points) {
            *reach = reach.max(points);
        }
    }

    /// The stage this group is drawn on.
    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// The colour for what stands on the piece `key`, at every moment, also while its glass
    /// changes colour. Give it to `live_text_color`. `None` before the piece was written.
    pub fn ink(&self, key: &str) -> Option<Live<Color>> {
        self.stage.lives(self.id, key).map(|lives| lives.ink)
    }

    /// Lets a drag that starts on one piece move over to the others.
    ///
    /// The piece nearest to the pointer is pressed, and `choose` gets its key when the pointer is
    /// let go, wherever that is. Pieces that are away or disabled are passed over. `container`
    /// holds the pieces and goes on to [`el`](Self::el).
    ///
    /// A piece with an [`on_press`](Piece::on_press) of its own, which the keyboard needs, keeps
    /// what starts on it. Give what this returns
    /// [`claims_drag_axis`](rune::El::claims_drag_axis) as well: a press is one on the piece then,
    /// and becomes a sweep once it moves along the row.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn sweep<S: 'static>(
        &self,
        container: El,
        choose: impl Fn(&mut S, &str, &mut Tx) + 'static,
    ) -> El {
        let (stage, group) = (self.stage.clone(), self.id);
        let sweeper = stage.sweeper(group);
        container.on_drag(move |state: &mut S, drag, tx| {
            let _: &Rc<()> = &sweeper;
            if drag.cancelled() {
                stage.end_sweep(group);
                return;
            }
            let key = stage.sweep(group, [drag.x, drag.y]);
            if drag.phase == rune::Phase::Up {
                stage.end_sweep(group);
                if let Some(key) = key {
                    choose(state, &key, tx);
                }
            }
        })
    }

    /// Finishes the group. `container` holds the elements of the pieces, in any layout, and is
    /// large enough for all of them at their places. The glass is drawn first in it, over
    /// everything the window painted before. With a bar or choices in it, which become as narrow as
    /// they have to, it is not wider or higher than its parent unless it says so itself.
    ///
    /// Do not fade the container or a parent of it: Rune paints a faded element on a surface of
    /// its own, and the glass would have nothing behind it. Hide the pieces instead, with
    /// [`Piece::shown`].
    ///
    /// Rune fades whatever comes and goes unless told otherwise. So this turns the transition of
    /// the container off, and the group is there at once and gone at once. A `transition` set on
    /// what this returns has a say in the going only.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self, mut container: El) -> El {
        let there = self.stage.commit(self.id, &self.seen);
        let alive = self.alive;
        leave_to_parent(&mut container, false);
        let [wide, high] = self.reach;
        let surface = rune::effect(GROUP)
            .pin(Some(-wide), Some(-high), Some(-wide), Some(-high))
            .inert()
            .a11y_hidden()
            .effect_data([f32::from_bits(self.id), wide, high, 0.0])
            .effect_bleed(BLEED)
            .effect_backdrop(true)
            .effect_backdrop_bounded(true)
            .live_opacity(&there)
            .on_layout_any(move |_, tx| {
                // The handler exists to hold this: the stage forgets the group when the element
                // and with it the handler is dropped.
                let _: &Rc<()> = &alive;
                tx.live_only();
            });
        container.children.insert(0, surface);
        if self.over {
            // Not `raise`: glass is not painted in what Rune has taken out of a rounded clip.
            container = container.paint_order(1);
        }
        // What the app says goes.
        let (most, [narrower, lower]) = (container.style.max_size(), self.yields);
        if narrower && most.width.is_auto() {
            container = container.max_w_full();
        }
        if lower && most.height.is_auto() {
            container = container.max_h_full();
        }
        container.mount_whole().transition(rune::Transition::none())
    }
}

/// A piece of glass under construction. See [`Group::piece`], and [`components`](crate::components)
/// for the usual controls ready made.
///
/// It has a size, corners and content like any element, and a few words on how it comes and goes:
///
/// | | how it comes | for |
/// |---|---|---|
/// | [`shown`](Self::shown) alone | forms where it stands | a bar, a badge |
/// | [`behind`](Self::behind) | slides out from behind another piece | a second button |
/// | `behind` and [`unrolls`](Self::unrolls) | the same as a circle, and spreads at the end | rows under a button |
/// | `behind` and [`opens`](Self::opens) | a drop leaves the button and becomes a panel | a menu |
/// | [`quick`](Self::quick) | at the pace of a menu, with any of these | a title, a message |
pub struct Piece<'g> {
    group: &'g mut Group,
    key: Rc<str>,
    spec: Spec,
    root: El,
    content: Vec<El>,
    press: Option<TxHandler>,
}

impl fmt::Debug for Piece<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Piece")
            .field("key", &self.key)
            .field("spec", &self.spec)
            .finish_non_exhaustive()
    }
}

impl Piece<'_> {
    /// Size in points. Without it the layout decides, as for any element.
    #[must_use]
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.root = self.root.size(length(width), length(height));
        self
    }

    /// It gives way in a parent that is narrower than it, or lower if it is `vertical`, down to
    /// `least`.
    pub(crate) fn yields(mut self, vertical: bool, least: f32) -> Self {
        self.group.yields(vertical);
        self.root = if vertical {
            self.root.max_h_full().min_h(least)
        } else {
            self.root.max_w_full().min_w(least)
        };
        self
    }

    /// Corner radius in points. A radius that changes with the state moves there on a spring.
    #[must_use]
    pub fn radius(self, radius: f32) -> Self {
        self.corners([radius; 4])
    }

    /// Four corner radii: top left, top right, bottom right, bottom left.
    #[must_use]
    pub fn corners(mut self, radii: [f32; 4]) -> Self {
        self.root = self.root.corners(radii);
        self.spec.radii = radii;
        self
    }

    /// Corner radii at the start and at the end of the line, which change places with everything
    /// else where that runs from right to left.
    pub(crate) fn sides(mut self, [start, end]: [f32; 2]) -> Self {
        self.spec.turns = true;
        self.corners([start, end, end, start])
    }

    /// Corner radii at the start and at the end under a press, for a piece that stands too near to
    /// the next one to grow.
    pub(crate) fn pressed_sides(mut self, [start, end]: [f32; 2]) -> Self {
        self.spec.pressed = Some([start, end, end, start]);
        self
    }

    /// Ends as half circles.
    #[must_use]
    pub fn pill(self) -> Self {
        self.radius(4096.0)
    }

    /// Whether the piece is there. When it changes the piece comes or goes on its own. Keep
    /// writing a piece that is away, or it cannot leave. Its room in the layout stays, so that
    /// nothing jumps: where the others should close up, lay it over them with `absolute`.
    #[must_use]
    pub fn shown(mut self, shown: bool) -> Self {
        self.spec.shown = shown;
        self
    }

    /// The piece comes out from behind the piece `parent`, and goes back there. Without this it
    /// forms where it stands.
    ///
    /// When everything of its own height has gone back into it, the parent is a pill, whatever
    /// radius it has while they are out: a closed row and an open one are two clear shapes.
    ///
    /// While the group has no piece `parent`, and for a piece that is given itself, it is as if
    /// this was not called.
    #[must_use]
    pub fn behind(mut self, parent: &str) -> Self {
        self.spec.behind = (*parent != *self.key).then(|| parent.into());
        self
    }

    /// The piece travels as a circle and spreads to its full length at the end.
    #[must_use]
    pub fn unrolls(mut self) -> Self {
        self.spec.travel = Travel::Unrolls;
        self
    }

    /// The piece opens like a menu, with [`behind`](Self::behind).
    ///
    /// A drop leaves the parent, a button, hangs on it by a neck, lets go and spreads to its size,
    /// all in a sixth of a second. Closing, it goes back into it. It stands where the layout puts
    /// it, usually beside the button, and what is written on it appears once the glass is a third
    /// of the way. It answers from the first moment, as far as the glass has come.
    ///
    /// The parent may be a piece that is never shown, laid over an ordinary button or around the
    /// pointer.
    #[must_use]
    pub fn opens(mut self) -> Self {
        self.spec.travel = Travel::Opens;
        self
    }

    /// The piece comes and goes at the pace of a menu, for a title or a message. The ordinary pace
    /// is that of a row of buttons opening, which is a movement to look at.
    ///
    /// Without [`behind`](Self::behind) it stands there at its full size from the first frame and
    /// only gains strength, for a menu at the pointer.
    #[must_use]
    pub fn quick(mut self) -> Self {
        self.spec.quick = true;
        self
    }

    /// Place `index` in a row of `count` that come out one after the other. They go back in the
    /// opposite order. From the last piece that can be glass on ([`MAX_PIECES`](crate::MAX_PIECES)) they come
    /// together.
    #[must_use]
    pub fn stagger(mut self, index: usize, count: usize) -> Self {
        self.spec.turn = (index, count);
        self
    }

    /// The piece comes, as if it had been away, when it is written for the first time. Without this
    /// it stands there then. For what is only written while it is open, such as a menu; to let it
    /// go back, write it with `shown(false)` until it has.
    #[must_use]
    pub fn arrives(mut self) -> Self {
        self.spec.arrives = true;
        self
    }

    /// The piece is a button: it answers hover, press and keyboard focus. The handler is any that
    /// [`El::on_press`](rune::El::on_press) takes.
    #[must_use]
    pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.press = Some(handler.into_tx_handler());
        self
    }

    /// The piece turns with the page: over a bright one it is light glass and over a dark one dark
    /// glass, whichever of its own glass and `other` that is. The change glides, ink and all, and
    /// what stands on the piece can be read at every moment of it.
    ///
    /// Apple's bars and small buttons do this. Menus and sidebars do not, because the change over
    /// so much of the window would distract
    /// (<https://developer.apple.com/videos/play/wwdc2025/219/>). Where the app knows the colour of
    /// the page, [`Glass::suited`] is there from the first frame and costs nothing.
    ///
    /// How bright the page is comes back from the graphics card a frame or two late. So the piece
    /// first stands there in its own glass, and after a change of the window a few more frames are
    /// drawn. One that was hidden waits those frames before it comes back, and is in the right glass
    /// when it can be seen. At rest none are drawn. It turns at most twice in a second, and near the
    /// middle it stays as it is. Without a graphics card it keeps its own glass.
    #[must_use]
    pub fn adapts(mut self, other: Glass) -> Self {
        self.spec.other = Some(other);
        self
    }

    /// Greys out what stands on it and stops it from answering. The glass stays.
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.spec.disabled = disabled;
        self
    }

    /// Name for screen readers. Needed where the content is an icon.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.root = self.root.label(label);
        self
    }

    /// An element on the glass, with its own handlers if it has any. Several stand side by side,
    /// centred. Colour it with [`ink`](Self::ink).
    #[must_use]
    pub fn child(mut self, child: El) -> Self {
        self.content.push(child);
        self
    }

    /// Text or an icon on the glass, in its ink.
    #[must_use]
    pub fn inked(self, child: El) -> Self {
        let ink = self.ink();
        self.child(child.live_text_color(&ink))
    }

    /// One line of text in the ink of the glass.
    #[must_use]
    pub fn text(self, text: &str, style: TextStyle) -> Self {
        self.inked(rune::text(text.to_owned()).font(style))
    }

    /// The colour for what stands on this piece. It follows changes of the glass.
    pub fn ink(&self) -> Live<Color> {
        let group = &*self.group;
        group.stage.reserve(group.id, &self.key, &self.spec).1.ink
    }

    pub(crate) fn glass(&self) -> Glass {
        self.spec.glass
    }

    pub(crate) fn stage(&self) -> &Stage {
        &self.group.stage
    }

    pub(crate) fn group(&self) -> u32 {
        self.group.id
    }

    /// Room beside a small piece, `wide` and `high` points more than the piece in all, where a
    /// press is one on the piece. It has to lie under the piece and has no place in the layout.
    pub(crate) fn beside(&self, [wide, high]: [f32; 2]) -> El {
        let group = &*self.group;
        let id = group.stage.reserve(group.id, &self.key, &self.spec).0;
        let room =
            rune::el()
                .role("none")
                .a11y_hidden()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
        let Some(press) = self.press.clone().filter(|_| self.spec.shown) else {
            return room;
        };
        let room = room.on_press(press).disabled(self.spec.disabled);
        feels(room, &group.stage, (group.id, id), [wide * 0.5, high * 0.5])
    }

    /// The element. Lay it out like any other. Handlers for hover, press and pointer movement are
    /// taken.
    ///
    /// It is a surface: a press on it goes to what stands on it, or to an element of the group
    /// around it that answers, and never to what lies behind. Only the wheel and a finger that
    /// scrolls reach that. Rune knows no round corners, so what is cut off there counts as well. One
    /// that is only an ornament lets everything through with [`inert`](rune::El::inert) on what this
    /// returns. A piece that is not [`shown`](Self::shown) does so by itself.
    #[must_use = "an element is there only where the view lays it out"]
    pub fn el(self) -> El {
        let (id, lives) = {
            let group = &*self.group;
            group.stage.piece(group.id, &self.key, self.spec.clone())
        };
        let env = self.group.stage.env();
        let (stage, group) = (self.group.stage.clone(), self.group.id);
        let extra = self.group.seen.len() >= stage.glassy();
        self.group.seen.push(id);
        let present = self.spec.shown;
        let content = rune::row()
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .children(self.content);
        let content = if self.spec.travel == Travel::Opens {
            // It stands still, and is seen and pressed only where there is glass already.
            rune::el()
                .w_full()
                .h_full()
                .clip_corners(self.spec.radii)
                .pixel_snap(false)
                .live_w_frac(&lives.wide)
                .live_h_frac(&lives.high)
                .live_offset(&lives.window)
                .live_opacity(&lives.opacity)
                .child(content.pixel_snap(false).live_offset(&lives.inside))
        } else {
            content
                // Rune would put it on whole pixels, and it would hop on glass that glides.
                .pixel_snap(false)
                .live_scale(&lives.stir)
                .live_offset(&lives.offset)
                .live_opacity(&lives.opacity)
        };
        let solid = flat(&self.spec.glass);
        let mut root = self
            .root
            .key(&*self.key)
            .effect_data([f32::from_bits(group), f32::from_bits(id), 0.0, 0.0])
            .child(content);
        if extra && present {
            root = root.fill(solid);
        }
        if present {
            let border = self.spec.glass.ink_at(0.0);
            root = root
                .effect_fallback(solid)
                .effect_fallback_border(1.0, border);
        } else {
            root = root.inert().a11y_hidden();
        }
        let Some(press) = self.press else {
            // It may have been a button a moment ago, and held. Nothing would tell the end of that.
            stage.press(group, id, false);
            stage.hover(group, id, false);
            // Compose does the same, "Blocking touch propagation behind the surface" (`Surface.kt`),
            // and a screen reader hears of it as little.
            root.handlers.on_hover = Some(surface());
            return root.wheel_passes_below();
        };
        let inverse = opposite(env.ring);
        let root = root
            .child(second_stroke(self.spec.radii, inverse))
            .on_press(press)
            .role("button")
            .focusable(true)
            .press_on_return()
            .disabled(self.spec.disabled)
            .focus_ring(RING, RING, env.ring);
        feels(root, &stage, (group, id), [0.0; 2])
    }
}

thread_local! {
    static SURFACE: PressFn = Rc::new(|_, tx| tx.live_only());
}

/// The handler that makes a target of a piece and does nothing. For Rune a press belongs to what
/// listens for the pointer coming over it.
fn surface() -> PressFn {
    SURFACE.with(PressFn::clone)
}

/// Takes the surface from the pieces of an element that answers itself, such as a row that is swept
/// or a bar that is dragged: a press on them is one on that, and does not get past it either.
fn leave_to_parent(el: &mut El, answers: bool) {
    if el.handlers.on_hover.as_ref().is_some_and(is_surface) {
        if answers {
            el.handlers.on_hover = None;
        }
        return;
    }
    let answers = answers || el.handlers.has_primary();
    for child in &mut el.children {
        leave_to_parent(child, answers);
    }
}

fn is_surface(hover: &PressFn) -> bool {
    SURFACE.with(|surface| Rc::ptr_eq(hover, surface))
}

/// Has the element tell a piece of a group what the pointer does. The corner of the piece lies
/// `inside` of that of the element by so many points.
fn feels(el: El, stage: &Stage, (group, id): (u32, u32), inside: [f32; 2]) -> El {
    let (pressing, hovering, moving) = (stage.clone(), stage.clone(), stage.clone());
    let [x, y] = inside;
    // A press that would not count if it ended here does not look like one.
    el.pressing_tracks_bounds()
        .hover_tracks_bounds()
        .on_pressing_change_any(move |down, _| pressing.press(group, id, down))
        .on_hover_change_any(move |over, _| hovering.hover(group, id, over))
        .on_pointer_move_any(move |at, tx| {
            // Only a held piece shows where the pointer is.
            if !moving.touch(group, id, [at.x - x, at.y - y]) {
                tx.live_only();
            }
        })
}

/// Black or white, whichever is farther from `ring`.
pub(crate) fn opposite(ring: Color) -> Color {
    colour::decode(colour::pole(colour::encode(ring)))
}

/// The inner stroke of the focus ring of the piece it lies in, in black or white. The glass may lie
/// on a picture, where a ring of one colour can be lost: one of two opposites always shows. Material 3
/// draws its inset ring in two strokes for the same reason, 2 points in ink and 1 beside it that
/// shows (Compose, `Ripple.kt`, `InsetFocusRingThemeConfiguration`).
fn second_stroke(radii: [f32; 4], inverse: Color) -> El {
    rune::el()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .corners(radii)
        .inert()
        .a11y_hidden()
        .focus_ring(INVERSE, RING - INVERSE, inverse)
}
