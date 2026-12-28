//! The elements an app writes.

use std::fmt;
use std::rc::Rc;

use rune::{Color, El, IntoPressHandler, Live, TextStyle, Tx, TxHandler};

use crate::colour;
use crate::material::Glass;
use crate::piece::{Spec, Travel};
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

/// A group under construction. See [`Stage::group`].
///
/// Pieces are written back to front. A piece that comes out from behind another lies behind it
/// wherever it is written. At most [`MAX_PIECES`](crate::MAX_PIECES) are glass. Any further ones are opaque.
#[derive(Debug)]
pub struct Group {
    stage: Stage,
    id: u32,
    alive: Rc<()>,
    seen: Vec<u32>,
}

impl Group {
    pub(crate) fn new(stage: Stage, id: u32, alive: Rc<()>) -> Self {
        Self {
            stage,
            id,
            alive,
            seen: Vec::new(),
        }
    }

    /// Starts a piece of `glass`. `key` tells the pieces of the group apart, and is the key of
    /// the element too.
    pub fn piece(&mut self, key: &str, glass: Glass) -> Piece<'_> {
        Piece {
            spec: Spec {
                radii: [0.0; 4],
                glass,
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

    /// The colour for what stands on the piece `key`, at every moment, also while its glass
    /// changes colour. Give it to `live_text_color`. `None` before the piece was written.
    pub fn ink(&self, key: &str) -> Option<Live<Color>> {
        self.stage.lives(self.id, key).map(|lives| lives.ink)
    }

    /// Lets a drag that starts on one piece move over to the others. The piece under the pointer
    /// is pressed, and `choose` gets its key when the pointer is let go.
    pub fn sweep<S: 'static>(
        &self,
        container: El,
        choose: impl Fn(&mut S, &str, &mut Tx) + 'static,
    ) -> El {
        let (stage, group) = (self.stage.clone(), self.id);
        container.on_drag(move |state: &mut S, drag, tx| {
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
    /// everything the window painted before.
    ///
    /// Do not fade the container or a parent of it: Rune paints a faded element on a surface of
    /// its own, and the glass would have nothing behind it. Hide the pieces instead. Rune fades
    /// whatever comes and goes and says nothing else, and with a container that does not fade each
    /// child does it by itself, so all of it is there at once and gone at once. A `transition` set
    /// on what this returns has a say in the going only.
    pub fn el(self, mut container: El) -> El {
        self.stage.commit(self.id, &self.seen);
        let alive = self.alive;
        let surface = rune::effect(GROUP)
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .inert()
            .a11y_hidden()
            .effect_data([f32::from_bits(self.id), 0.0, 0.0, 0.0])
            .effect_bleed(BLEED)
            .effect_backdrop(true)
            .effect_backdrop_bounded(true)
            .on_layout_any(move |_, tx| {
                // The handler exists to hold this: the stage forgets the group when the element
                // and with it the handler is dropped.
                let _: &Rc<()> = &alive;
                tx.live_only();
            });
        container.children.insert(0, surface);
        container.mount_whole().transition(rune::Transition::none())
    }
}

/// A piece of glass under construction. See [`Group::piece`].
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
        self.root = self.root.size(width, height);
        self
    }

    /// Corner radius in points. A radius that changes with the state moves there on a spring.
    #[must_use]
    pub fn radius(mut self, radius: f32) -> Self {
        self.root = self.root.radius(radius);
        self.spec.radii = [radius; 4];
        self
    }

    /// Four corner radii: top left, top right, bottom right, bottom left.
    #[must_use]
    pub fn corners(mut self, radii: [f32; 4]) -> Self {
        self.root = self.root.corners(radii);
        self.spec.radii = radii;
        self
    }

    /// Ends as half circles.
    #[must_use]
    pub fn pill(self) -> Self {
        self.radius(4096.0)
    }

    /// Whether the piece is there. When it changes the piece comes or goes on its own. Keep
    /// writing a piece that is away, or it cannot leave.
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
    #[must_use]
    pub fn behind(mut self, parent: &str) -> Self {
        self.spec.behind = Some(parent.into());
        self
    }

    /// The piece travels as a circle and spreads to its full length at the end.
    #[must_use]
    pub fn unrolls(mut self) -> Self {
        self.spec.travel = Travel::Unrolls;
        self
    }

    /// The piece opens like a menu, with [`behind`](Self::behind): a drop that leaves the parent, a
    /// button, hangs on it by a neck, lets go and spreads to its size, all in a sixth of a second.
    /// Closing, it goes back into it. It stands where the layout puts it, usually beside the
    /// button, and what is written on it appears once the glass is a third of the way. It answers from the first moment, as far as the glass has come.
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
    /// opposite order.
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
    /// [`El::on_press`] takes.
    #[must_use]
    pub fn on_press<M>(mut self, handler: impl IntoPressHandler<M>) -> Self {
        self.press = Some(handler.into_tx_handler());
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

    /// The element. Lay it out like any other. Handlers for hover, press and pointer movement are
    /// taken.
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
            return root;
        };
        let (pressing, hovering, moving) = (stage.clone(), stage.clone(), stage);
        let inverse = colour::decode(colour::pole(colour::encode(env.ring)));
        root.child(second_stroke(&self.key, self.spec.radii, inverse))
            .on_press(press)
            .role("button")
            .focusable(true)
            .press_on_return()
            .disabled(self.spec.disabled)
            .focus_ring(RING, RING, env.ring)
            .on_pressing_change_any(move |down, _| pressing.press(group, id, down))
            .on_hover_change_any(move |over, _| hovering.hover(group, id, over))
            .on_pointer_move_any(move |at, tx| {
                // Only a held piece shows where the pointer is.
                if !moving.touch(group, id, [at.x, at.y]) {
                    tx.live_only();
                }
            })
    }
}

/// The inner stroke of the focus ring of the piece `key`, in black or white. The glass may lie on a
/// picture, where a ring of one colour can be lost: one of two opposites always shows. Material 3
/// draws its inset ring in two strokes for the same reason, 2 points in ink and 1 beside it that
/// shows (Compose, `Ripple.kt`, `InsetFocusRingThemeConfiguration`).
fn second_stroke(key: &str, radii: [f32; 4], inverse: Color) -> El {
    rune::el()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .corners(radii)
        .inert()
        .a11y_hidden()
        .focus_ring_for(key, INVERSE, RING - INVERSE, inverse)
}
