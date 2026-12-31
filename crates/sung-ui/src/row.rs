//! Rows of a list.

use rune::{Anim, Color, El, TextStyle, col, el, icon, row, text};
use sung_assets::{CHECK, CHEVRON_DOWN, Glyph};
use sung_theme::{Theme, metrics, motion, shape, space, state, type_scale};

use crate::focus::ring;
use crate::weight::weighed;
use crate::words::line;

/// Text in a column of a dense row, taking a share of the room.
#[derive(Clone, Debug)]
pub struct Line {
    /// What it says.
    pub words: String,
    /// How much of the room it takes against its neighbours.
    pub share: f32,
    /// What a screen reader says in place of the words, where they need the name of their column.
    pub spoken: Option<String>,
}

/// A name over a column.
#[derive(Clone, Debug)]
pub struct Head {
    /// The name.
    pub words: String,
    /// How much of the room it takes against its neighbours.
    pub share: f32,
    /// Whether the list is sorted by it, and then whether it runs from the end.
    pub sorted: Option<bool>,
}

/// A row (T `ListTokens`), 64 high with two lines or 56 with columns.
///
/// The hover layer is inset 8 from the pane and has 12 corners, Material's shape for a hovered
/// item, and the content stands 16 inside that, which puts it on the page's own margin.
#[expect(
    missing_debug_implementations,
    reason = "holds elements, which have none"
)]
pub struct Row<'a> {
    t: &'a Theme,
    key: String,
    title: String,
    detail: Option<String>,
    columns: Vec<Line>,
    /// How much of the room the title takes against the columns.
    share: f32,
    leading: Option<El>,
    trailing: Vec<El>,
    /// How far the target of a button at the end goes beyond the margin.
    beyond: f32,
    height: f32,
    inset: f32,
    strong: bool,
    ground: Ground,
    dim: bool,
    /// A word about it, of which the first letter is seen.
    mark: Option<&'static str>,
    chosen: bool,
    /// The font of its title, where that is not the usual one.
    family: Option<String>,
    aside: Option<Aside>,
}

/// A row that can be pushed sideways, and what that uncovers.
#[derive(Clone, Copy, Debug)]
pub struct Aside {
    /// How far to the right it is pushed.
    pub by: f32,
    /// How it gets there.
    pub motion: Anim,
    /// The side it was pushed to, right if true, until it lies in its place again.
    pub right: Option<bool>,
    /// What letting go here would do.
    pub glyph: &'static Glyph,
    /// Whether it is far enough for that.
    pub enough: bool,
}

/// What a row stands on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    /// The list.
    Bare,
    /// A fill of its own.
    Selected,
    /// The hover shade, which stays while the menu of the row is open.
    Asking,
    /// A fill and a line in the accent, while something is held over the row that it would take.
    Taking,
    /// A fill and a shadow, over the list.
    Lifted,
}

impl<'a> Row<'a> {
    /// A row with a title.
    pub fn new(t: &'a Theme, key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            t,
            key: key.into(),
            title: title.into(),
            detail: None,
            columns: Vec::new(),
            share: 1.0,
            leading: None,
            trailing: Vec::new(),
            beyond: space::M,
            height: metrics::ROW,
            inset: space::L,
            strong: false,
            ground: Ground::Bare,
            dim: false,
            mark: None,
            chosen: false,
            family: None,
            aside: None,
        }
    }

    /// Puts a second line under the title.
    #[must_use]
    pub fn detail(mut self, words: impl Into<String>) -> Self {
        let words = words.into();
        self.detail = (!words.is_empty()).then_some(words);
        self
    }

    /// Sets the title and what goes with it side by side, in a row 56 high. `share` is the title's.
    #[must_use]
    pub fn columns(mut self, share: f32, columns: Vec<Line>) -> Self {
        self.share = share;
        self.columns = columns;
        self.height = metrics::ROW_DENSE;
        self
    }

    /// Makes the row 56 high.
    #[must_use]
    pub fn dense(mut self) -> Self {
        self.height = metrics::ROW_DENSE;
        self
    }

    /// Makes the row this high, whatever is in it. Call it last.
    #[must_use]
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// Puts a cover or a number before the title.
    #[must_use]
    pub fn leading(mut self, element: El) -> Self {
        self.leading = Some(element);
        self
    }

    /// Adds something at the end.
    #[must_use]
    pub fn trailing(mut self, element: El) -> Self {
        self.trailing.push(element);
        self
    }

    /// Words at the very end. They stand on the margin, where a button's target goes beyond it.
    #[must_use]
    pub fn ending(mut self, words: El) -> Self {
        self.trailing.push(words);
        self.beyond = 0.0;
        self
    }

    /// The pane's margin: 16 where the window is compact, else 24.
    #[must_use]
    pub fn margin(mut self, margin: f32) -> Self {
        self.inset = margin - space::S;
        self
    }

    /// Sets the title in bold: the song that is playing.
    #[must_use]
    pub fn strong(mut self, strong: bool) -> Self {
        self.strong = strong;
        self
    }

    /// Fills the row: the playlist whose page is open beside it.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        if selected {
            self.ground = Ground::Selected;
        }
        self
    }

    /// Marks the row as the one that takes what is held over it. The line tells it from a row that
    /// is filled because its page is open.
    #[must_use]
    pub fn taking(mut self, taking: bool) -> Self {
        if taking {
            self.ground = Ground::Taking;
        }
        self
    }

    /// Fills the row and puts a check over what leads it: one of several that are chosen
    /// (T `ListTokens`, `ItemSelectedContainerColor`: the secondary container).
    #[must_use]
    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self.selected(chosen)
    }

    /// Lets the row be pushed sideways off what is behind it (S `SwipeToDismissBox.kt`). To be
    /// said from the first time it is built on, whether it is pushed or not.
    #[must_use]
    pub fn aside(mut self, aside: Aside) -> Self {
        self.aside = Some(aside);
        self
    }

    /// Keeps the shade of the pointer while the menu of the row is open, because the pointer is on
    /// the menu then, and nothing else says which row it is for (M `/components/menus/guidelines`:
    /// what opened a menu looks pressed as long as it is open).
    #[must_use]
    pub fn asking(mut self, asking: bool) -> Self {
        if asking && self.ground == Ground::Bare {
            self.ground = Ground::Asking;
        }
        self
    }

    /// Lifts it off the list, held by the pointer (T `ListTokens`, `ItemDraggedContainerElevation`
    /// and `ItemDraggedContainerExpressiveShape`): it covers what it passes over.
    #[must_use]
    pub fn lifted(mut self, lifted: bool) -> Self {
        if lifted {
            self.ground = Ground::Lifted;
        }
        self
    }

    /// Quietens it, as something that cannot be used or is over: the title no louder than the
    /// second line, the cover faded. Both lines stay readable, because one of them may say why.
    #[must_use]
    pub fn dim(mut self, dim: bool) -> Self {
        self.dim = dim;
        self
    }

    /// Puts the first letter of a word beside the title. A screen reader says the word.
    #[must_use]
    pub fn mark(mut self, word: Option<&'static str>) -> Self {
        self.mark = word;
        self
    }

    /// Its title is set in this font, for a list of fonts.
    #[must_use]
    pub fn set_in(mut self, family: impl Into<String>) -> Self {
        self.family = Some(family.into());
        self
    }

    /// The element. Chain `on_press` and `on_secondary_press` to it.
    pub fn build(self) -> El {
        let t = self.t;
        let quiet = t.on_surface_variant;
        let loud = if self.dim { quiet } else { t.on_surface };
        let title = |style: TextStyle| {
            let name = line(&self.title, style, loud);
            let name = match &self.family {
                Some(family) => name.span_family(0..self.title.len(), &**family),
                None => name,
            };
            if let Some(word) = self.mark {
                // A long name loses its end, never the letter.
                row()
                    .min_w(0.0)
                    .gap(space::S)
                    .center_y()
                    .child(name.shrink().min_w(0.0))
                    .child(letter(t, word))
            } else {
                name
            }
        };
        let leading = self.leading.map(|leading| {
            let leading = leading.children(self.chosen.then(|| check(t)));
            if self.dim {
                leading.opacity(state::DISABLED)
            } else {
                leading
            }
        });
        let style = if self.strong {
            type_scale::BODY_LARGE_STRONG
        } else {
            type_scale::BODY_LARGE
        };
        let body = if self.columns.is_empty() {
            col().grow(1.0).min_w(0.0).child(title(style)).children(
                self.detail
                    .as_ref()
                    .map(|words| line(words, type_scale::BODY_MEDIUM, quiet)),
            )
        } else {
            let mut cells = row().grow(1.0).min_w(0.0).gap(space::L).center_y();
            cells = cells.child(el().grow(self.share).min_w(0.0).child(title(style)));
            for cell in &self.columns {
                let words = line(&cell.words, type_scale::BODY_MEDIUM, quiet);
                cells = cells.child(el().grow(cell.share).min_w(0.0).child(words));
            }
            cells
        };
        let mut spoken = self.title.clone();
        if let Some(word) = self.mark {
            spoken.push_str(", ");
            spoken.push_str(word);
        }
        for part in self
            .detail
            .iter()
            .chain(
                self.columns
                    .iter()
                    .map(|cell| cell.spoken.as_ref().unwrap_or(&cell.words)),
            )
            .filter(|part| !part.is_empty())
        {
            spoken.push_str(", ");
            spoken.push_str(part);
        }
        let lifted = self.ground == Ground::Lifted;
        // A line and not a fill, because what stands in the row brings its own ink.
        let (edge, ink) = match self.ground {
            Ground::Taking => (metrics::RING_OUTER, t.primary),
            Ground::Selected if t.high_contrast => (metrics::RING_OUTER, t.on_surface),
            _ => (0.0, t.on_surface),
        };
        let (rest, layer) = match self.ground {
            Ground::Bare => (Color::TRANSPARENT, state::hover(t.on_surface)),
            Ground::Asking => {
                let shade = state::hover(t.on_surface);
                (shade, shade)
            }
            Ground::Selected | Ground::Taking => {
                let fill = if t.high_contrast {
                    t.surface
                } else {
                    t.secondary_container
                };
                (fill, state::hovered(fill, t.on_surface))
            }
            Ground::Lifted => (t.surface_container_highest, t.surface_container_highest),
        };
        let face = row()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .pl(self.inset)
            // A trailing button's target reaches past its glyph, so its glyph lines up with the
            // margin only if the target goes 12 beyond it.
            .pr(if self.trailing.is_empty() { self.inset } else { self.inset - self.beyond })
            .gap(space::M)
            .center_y()
            .radius(if lifted { shape::LARGE } else { shape::MEDIUM })
            .shadow(4.0, 12.0, Color::BLACK.alpha(if lifted { 0.24 } else { 0.0 }))
            .motion(motion::FAST_EFFECTS)
            .fill(rest)
            .border(edge, ink)
            .group_fill(layer)
            .group_press()
            .press_fill(state::press(t.on_surface))
            .children(leading)
            .child(body)
            .children(self.trailing);
        let row = row()
            .key(self.key)
            .w_full()
            .h(self.height)
            .px(space::S)
            .role("listitem")
            .label(spoken)
            .focusable(true)
            .hover_group()
            .press_group()
            .children(self.aside.map(|aside| under(t, aside)))
            .child(ring(t, slide(t, face, self.aside)));
        let row = if self.chosen {
            row.a11y_selected(true)
        } else {
            row
        };
        if self.strong {
            row.current(rune::Current::True)
        } else {
            row
        }
    }
}

/// The face of a row, moved. It takes its ground along, or the words of what is under it would
/// show between its own.
fn slide(t: &Theme, face: El, aside: Option<Aside>) -> El {
    let Some(aside) = aside else {
        return face;
    };
    let face = face
        .offset(aside.by, 0.0)
        .offset_motion(aside.motion)
        .pixel_snap_offset(false);
    if aside.right.is_some() {
        let ground = t.surface_container_high;
        face.fill(ground).group_fill(ground).press_fill(ground)
    } else {
        face
    }
}

/// What a pushed row uncovers: a ground of its shape and the glyph at the side that opens.
fn under(t: &Theme, aside: Aside) -> El {
    let (fill, ink) = if aside.enough {
        (t.error_container, t.on_error_container)
    } else {
        (t.surface_container_highest, t.on_surface_variant)
    };
    let glyph = icon(aside.glyph.at(metrics::GLYPH), metrics::GLYPH).color(ink);
    let ground = row()
        .pin(Some(space::S), Some(0.0), Some(space::S), Some(0.0))
        .px(space::L)
        .center_y()
        .radius(shape::MEDIUM)
        .motion(motion::FAST_EFFECTS)
        .a11y_hidden();
    match aside.right {
        None => ground,
        Some(right) => ground
            .fill(fill)
            .children((!right).then(|| el().grow(1.0)))
            .child(glyph),
    }
}

/// The letter beside a title.
fn letter(t: &Theme, word: &str) -> El {
    let first = word.chars().take(1).flat_map(char::to_uppercase);
    el().size(space::L, space::L)
        .shrink_by(0.0)
        .center()
        .radius(shape::EXTRA_SMALL)
        .fill(t.surface_container_highest)
        .child(
            text(first.collect::<String>())
                .font(weighed(type_scale::LABEL_MEDIUM_STRONG))
                .color(t.on_surface_variant),
        )
        .a11y_hidden()
}

/// A check in the middle of what leads a row, in the two opposites, so that it shows on any cover.
fn check(t: &Theme) -> El {
    let glyph = icon(CHECK.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL);
    let mark = el()
        .size(space::XL, space::XL)
        .center()
        .radius(shape::full(space::XL))
        .fill(t.on_surface)
        .child(glyph.color(t.surface));
    row()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .a11y_hidden()
        .child(mark)
}

impl Row<'_> {
    /// The names above the columns of dense rows, in the same places, the title being the first.
    /// `wire` attaches a press to a name: a pointer's short way to what a menu offers, so the
    /// keyboard and a screen reader pass it by. `edge` is what stands after a column, 16 wide.
    pub fn head_with(
        t: &Theme,
        margin: f32,
        lead: f32,
        heads: &[Head],
        tail: f32,
        wire: impl Fn(usize, El) -> El,
        edge: impl Fn(usize) -> Option<El>,
    ) -> El {
        let name = |at: usize, head: &Head| {
            let ink = if head.sorted.is_some() {
                t.on_surface
            } else {
                t.on_surface_variant
            };
            let words = line(&*head.words, type_scale::LABEL_MEDIUM, ink)
                .min_w(0.0)
                .group_color(t.on_surface);
            let mark = head.sorted.map(|down| {
                icon(CHEVRON_DOWN.at(metrics::GLYPH_SMALL), metrics::GLYPH_SMALL)
                    .color(ink)
                    .rotate(if down { 0.0 } else { std::f32::consts::PI })
            });
            let cell = row()
                .hover_group()
                .h_full()
                .max_w_full()
                .gap(space::XS)
                .center_y()
                .child(words)
                .children(mark);
            let cell = wire(at, cell).focusable(false);
            el().grow(head.share)
                .min_w(0.0)
                .h_full()
                .a11y_hidden()
                .child(cell)
        };
        let mut cells = row().grow(1.0).min_w(0.0).h_full();
        for (at, head) in heads.iter().enumerate() {
            cells = cells.child(name(at, head));
            if at + 1 < heads.len() {
                cells = cells.child(edge(at).unwrap_or_else(|| el().w(space::L)));
            }
        }
        row()
            .w_full()
            .h(metrics::ROW_HEAD)
            .pl(margin)
            .pr(margin - space::M)
            .gap(space::M)
            .center_y()
            .child(el().w(lead))
            .child(cells)
            .child(el().w(tail))
    }
}
