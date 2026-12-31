//! Glass for a window that has no graphics card yet.
//!
//! Rune can open a window before it has a device, and paints the first frames itself. With glass
//! that it could not paint it would wait: for the driver, the device and every pipeline, which with
//! a cold driver cache takes seconds. So glass is painted here as well, as it looks over a page
//! that has little to bend: everything but the lens and the blur, over the picture as it lies
//! there. A test holds that over a plain page nobody can tell this picture from the one the card
//! draws a moment later.
//!
//! The formulas are those of `glass.wgsl`, where they are explained. Everything is in encoded
//! values, which is what such a window is made of.

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;

use rune::compose::{CpuBackdrop, CpuEffectSite};

use crate::colour::{self, Encoded};
use crate::render::{APART, BLEED, Draw, MAX_PIECES, PAIRS, Shape, Style, every, float, pixels};
use crate::shape::{self, Body, Field};

const WEIGHTS: Encoded = [0.2126, 0.7152, 0.0722];
/// Toward the light, above and to the left.
const LIGHT: [f32; 2] = [-0.2, -0.979_8];

fn grey(e: Encoded) -> f32 {
    e.iter().zip(WEIGHTS).map(|(v, w)| v * w).sum()
}

fn smoothstep(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Side of the squares in which a group is painted. Which pieces can matter is found once for all
/// pixels of one: a distance changes by no more than the way between two points.
const TILE: u32 = 8;
/// From the centre of its first pixel to its middle, on both axes.
const TILE_HALF: f32 = 3.5;
/// From its middle to the centre of the pixel in a corner, rounded up.
const TILE_RADIUS: f32 = 4.95;
/// Points by which a piece may be farther away than the nearest one and still have a say in the
/// shadow, `NEAR` in the shader.
const NEAR: f32 = 10.0;
/// The same for how softly pieces go over into each other, `BESIDE` in the shader.
const BESIDE: f32 = 24.0;
/// Points over which the light under a press fades.
const GLOW_RADIUS: f32 = 40.0;
/// Rows of tiles that are painted before they are laid over the page. It bounds the memory for them.
const ROWS: u32 = 32;
/// Most threads that paint a group. Rune paints the page on as many.
const THREADS: u32 = 12;
/// Pixels that take several times as long as a thread needs to start.
const WORTH_A_THREAD: u32 = 8192;
/// The longest way that a shadow falls down, in points.
const DROP: f32 = 8.0;

/// What counts as plain and as full of words, and what that means for the shadow: the constants of
/// these names in the shader.
const PLAIN: f32 = 0.01;
const BUSY: f32 = 0.09;
const CALM: f32 = 0.45;
const CALM_FROST: f32 = 0.9;
const DEEP: f32 = 1.7;

/// Paints the group at `site`.
pub(crate) fn paint(site: &mut CpuEffectSite<'_>, draw: &Draw) {
    let [left, top, width, height] = site.scissor;
    let wide = width as usize;
    let Some(backdrop) = site.backdrop.filter(|_| wide > 0) else {
        return;
    };
    let shapes = draw.shapes.iter().take(MAX_PIECES).enumerate();
    let looks: Vec<Look<'_>> = shapes
        .map(|shape| Look::new(shape, draw.style, site.scale))
        .collect();
    let reach = looks.iter().fold(0.0_f32, |most, l| most.max(l.body.reach));
    let run = looks.iter().fold(0.0_f32, |most, l| most.max(l.run()));
    let depth = {
        let calm = lerp(CALM_FROST, CALM, draw.style.liquid.min(1.0));
        lerp(calm, DEEP, busy(&looks, backdrop, site.origin, site.scale))
    };
    let decoded = colour::decoded();
    for from in (top..top + height).step_by((TILE * ROWS) as usize) {
        let group = Group {
            looks: &looks,
            reach,
            ramp: ramp(run),
            depth,
            decoded: &decoded,
            backdrop,
            site,
        };
        for (top, colours) in group.rows(from) {
            for (y, line) in (top..).zip(colours.chunks_exact(wide)) {
                for (x, colour) in (left..).zip(line) {
                    // Where there is no alpha there is no colour either.
                    let [.., alpha] = *colour;
                    if alpha > 0.0 {
                        site.target.blend_over_rgba(x, y, *colour);
                    }
                }
            }
        }
    }
}

/// How many threads can run at a time. The system is asked once, because that takes a while.
fn processors() -> u32 {
    static FOUND: OnceLock<u32> = OnceLock::new();
    let count = |found: NonZeroUsize| u32::try_from(found.get()).unwrap_or(THREADS);
    let most = || thread::available_parallelism().map_or(1, count);
    *FOUND.get_or_init(|| most().min(THREADS))
}

/// Whether the group lies over words and other fine detail, `busy` in the shader. What it reads from a
/// texture is found here when it is first asked for.
fn busy(looks: &[Look<'_>], page: CpuBackdrop<'_>, origin: [f32; 2], scale: f32) -> f32 {
    let detail = Detail::new(page, scale);
    let [left, top, width, height] = page.rect().map(float);
    let bleed = BLEED * scale;
    let cells = |centre: f32, reach: f32, start: f32, length: f32| {
        let from = ((centre - reach).max(start) / detail.cell).floor();
        let to = ((centre + reach).min(start + length) / detail.cell).ceil();
        pixels(from.max(0.0))..pixels(to.max(0.0))
    };
    let mut known = HashMap::new();
    let mut sum = [0.0; 2];
    for look in looks.iter().filter(|look| look.presence > 0.0) {
        let Body { centre, half, .. } = look.body;
        // The backdrop begins where the target does.
        let ([x, y], [half_w, half_h]) = (centre, half);
        let (x, y) = (x - origin[0], y - origin[1]);
        let near = |cell: u32, centre: f32, half: f32| {
            let away = ((float(cell) + 0.5) * detail.cell - centre).abs();
            1.0 - smoothstep(half, half + bleed, away)
        };
        for row in cells(y, half_h + bleed, top, height) {
            let weight = look.presence * near(row, y, half_h);
            for column in cells(x, half_w + bleed, left, width) {
                let weight = weight * near(column, x, half_w);
                if weight <= 0.0 {
                    continue;
                }
                let place = [column, row];
                let found: [f32; 2] = *known.entry(place).or_insert_with(|| detail.at(place));
                sum[0] += weight * found[0];
                sum[1] += weight * found[1];
            }
        }
    }
    let [sum, all] = sum;
    smoothstep(PLAIN, BUSY, sum / f32::max(all, 1e-3))
}

/// How much detail the page has, `detail` in the shader, in cells of 8 by 8 pairs of places.
struct Detail<'a> {
    page: CpuBackdrop<'a>,
    /// Pixels across a cell.
    cell: f32,
    /// Pixels from one place to the next: one, or two and then a place is the mean of four pixels.
    every: u32,
    /// Pixels down and across from one place of a pair to the other.
    apart: u32,
}

impl<'a> Detail<'a> {
    fn new(page: CpuBackdrop<'a>, scale: f32) -> Self {
        let every = every(scale);
        Self {
            page,
            cell: every * float(PAIRS),
            every: pixels(every),
            apart: pixels((APART * scale).round()),
        }
    }

    /// The mean difference of a pair, times the share of the pairs that lie on the page, and that share.
    fn at(&self, [column, row]: [u32; 2]) -> [f32; 2] {
        let [left, top, width, height] = self.page.rect();
        let (right, bottom) = (left + width, top + height);
        let side = PAIRS * self.every;
        let (mut sum, mut count) = (0.0, 0);
        for y in (row * side..(row + 1) * side).step_by(self.every as usize) {
            for x in (column * side..(column + 1) * side).step_by(self.every as usize) {
                if x < left || y < top || x >= right || y >= bottom {
                    continue;
                }
                sum += (self.level(x, y) - self.level(x + self.apart, y + self.apart)).abs();
                count += 1;
            }
        }
        [sum, float(count)].map(|v| v / float(PAIRS * PAIRS))
    }

    /// Encoded brightness of a place.
    fn level(&self, x: u32, y: u32) -> f32 {
        let [left, top, width, height] = self.page.rect();
        let (right, bottom) = (left + width, top + height);
        let mut sum = 0.0;
        for down in 0..self.every {
            for across in 0..self.every {
                let (x, y) = ((x + across).min(right - 1), (y + down).min(bottom - 1));
                let [blue, green, red, _] = self.page.get_bgra(x, y).unwrap_or_default();
                sum += grey([red, green, blue].map(f32::from));
            }
        }
        sum / (255.0 * float(self.every * self.every))
    }
}

/// A group and what lies behind it.
struct Group<'a> {
    looks: &'a [Look<'a>],
    /// The longest reach of a piece.
    reach: f32,
    /// Half of the widest ramp over which a piece goes over into the next.
    ramp: f32,
    /// How deep its shadow is.
    depth: f32,
    /// Every value of eight bits as light.
    decoded: &'a [f32; 256],
    backdrop: CpuBackdrop<'a>,
    site: &'a CpuEffectSite<'a>,
}

impl Group<'_> {
    /// Centre of a pixel in the window.
    fn place(&self, x: u32, y: u32) -> [f32; 2] {
        let [left, top] = self.site.origin;
        [centre(x) + left, centre(y) + top]
    }

    /// Paints [`ROWS`] rows of tiles, and says with each where it begins. They know nothing of each
    /// other, so any thread that is free takes the next. On a busy computer one that comes too late
    /// finds nothing left to do.
    fn rows(&self, top: u32) -> Vec<(u32, Vec<[f32; 4]>)> {
        let [_, first, width, height] = self.site.scissor;
        let lines = (first + height - top).min(TILE * ROWS);
        let next = AtomicU32::new(0);
        let paint = || {
            let mut done = Vec::new();
            loop {
                let row = next.fetch_add(1, Ordering::Relaxed) * TILE;
                if row >= lines {
                    return done;
                }
                let size = width * TILE.min(lines - row);
                let mut colours = vec![[0.0; 4]; size as usize];
                self.band(top + row, &mut colours);
                done.push((top + row, colours));
            }
        };
        let threads = (width * lines / WORTH_A_THREAD).clamp(1, processors());
        thread::scope(|scope| {
            // Where the system has no thread left there is one fewer.
            let start = |_| thread::Builder::new().spawn_scoped(scope, paint).ok();
            let others: Vec<_> = (1..threads).filter_map(start).collect();
            let mut done = paint();
            for other in others {
                done.extend(other.join().unwrap_or_default());
            }
            done
        })
    }

    /// The premultiplied colours of the glass in the lines from `top` on, which are a row of tiles.
    fn band(&self, top: u32, colours: &mut [[f32; 4]]) {
        let [left, first, width, height] = self.site.scissor;
        let (right, bottom) = (left + width, first + height);
        let mut bodies = [Body::default(); MAX_PIECES];
        // The last colour of each line goes on into the next tile.
        let mut lines: [Line; TILE as usize] = Default::default();
        for from in (left..right).step_by(TILE as usize) {
            let corner = self.place(from, top);
            let Some(tile) = Tile::new(corner, self) else {
                continue;
            };
            let clipped = !clear_of_clip(self.site, corner);
            let pixels = from..right.min(from + TILE);
            let rows = colours.chunks_exact_mut(width as usize);
            for ((y, colours), line) in (top..bottom).zip(rows).zip(&mut lines) {
                let ends = [self.place(from, y), self.place(pixels.end - 1, y)];
                let mut row = tile.row(ends, &mut bodies);
                let colours = colours.iter_mut().skip((from - left) as usize);
                for (x, colour) in pixels.clone().zip(colours) {
                    if let Some(found) = self.pixel([x, y], &mut row, line, clipped) {
                        *colour = found;
                    }
                }
            }
        }
    }

    /// `None` where there is nothing to be seen.
    fn pixel(
        &self,
        [x, y]: [u32; 2],
        row: &mut Row<'_, '_>,
        line: &mut Line,
        clipped: bool,
    ) -> Option<[f32; 4]> {
        let p = self.place(x, y);
        let (field, seen) = row.field(p)?;
        if field.distance > BLEED * self.site.scale {
            return None;
        }
        let clip = if clipped {
            self.site.clip_alpha(p)
        } else {
            1.0
        };
        let under = self.backdrop.get_bgra(x, y)?;
        // Glass shows what is behind it, and where nothing is it is not to be seen.
        let [.., there] = under;
        if there == 0 {
            return None;
        }
        line.page.see(under, self.decoded);
        let pale;
        let mut paint = match seen {
            Seen::One(look) => {
                pale = look.pale;
                line.pixel(field, look, row.tile.glow(p))
            }
            // Between two pieces no pixel is like the next.
            Seen::Several(shape) => {
                let look = Look::new((0, &shape), row.tile.style, row.tile.k);
                pale = look.pale;
                line.page
                    .under(field, &look, &look.edge(field), row.tile.glow(p))
            }
        };
        let cover = (0.5 - field.distance).clamp(0.0, 1.0);
        if cover < 1.0 {
            paint = paint.map(|v| v * cover);
            let [soft, edge] = row.shade(p, field);
            let edge = edge * (1.0 - 0.8 * drowned(line.page.bright, pale));
            paint[3] += (1.0 - paint[3]) * (soft + edge) * line.page.thin;
        }
        let there = clip * line.page.there;
        if there < 1.0 {
            paint = paint.map(|v| v * there);
        }
        Some(paint)
    }
}

/// Whether nothing is cut off from the tile whose first pixel has its centre at `from`.
fn clear_of_clip(site: &CpuEffectSite<'_>, [x, y]: [f32; 2]) -> bool {
    let [left, top, right, bottom] = site.instance.clip;
    let far = 2.0 * TILE_HALF + 0.5;
    site.instance.fade == [0; 4]
        && x - left >= 0.5
        && y - top >= 0.5
        && right - x >= far
        && bottom - y >= far
}

/// Whose material shows in a pixel.
enum Seen<'a> {
    One(&'a Look<'a>),
    /// A mixture, where one piece goes over into another.
    Several(Shape),
}

/// One line of pixels in a tile.
struct Row<'t, 'a> {
    tile: &'t Tile<'a>,
    /// The outline, where it is the same all along: beside or in a straight side of one piece.
    level: Option<(Field, &'a Look<'a>)>,
    /// The shadow where that is the same too.
    even: Option<[f32; 2]>,
    /// Room for those that can join.
    bodies: &'t mut [Body; MAX_PIECES],
}

impl<'a> Row<'_, 'a> {
    /// The outline at `p`, and what the glass is there.
    fn field(&mut self, p: [f32; 2]) -> Option<(Field, Seen<'a>)> {
        if let Some((field, look)) = self.level {
            return Some((field, Seen::One(look)));
        }
        if let Some(look) = self.tile.near.only() {
            return Some((look.body.field(p), Seen::One(look)));
        }
        let (first, seen, joins) = self.nearest(p)?;
        if joins == 0 {
            return Some((first, seen));
        }
        Some((shape::lit(p, self.bodies.get(..joins)?, self.tile.k)?, seen))
    }

    /// The outline of the nearest piece alone, what shows there, and how many of `bodies` can join.
    /// What is farther than the nearest by the longest reach neither joins it nor comes below it
    /// with another. 0 where that leaves none to join.
    fn nearest(&mut self, p: [f32; 2]) -> Option<(Field, Seen<'a>, usize)> {
        let mut away = [0.0; MAX_PIECES];
        let mut found: Option<(Field, &'a Look<'a>)> = None;
        let mut second = f32::MAX;
        for (away, look) in away.iter_mut().zip(self.tile.near.iter()) {
            let field = look.body.field(p);
            *away = field.distance;
            let least = found.map_or(f32::MAX, |(first, _)| first.distance);
            if field.distance < least {
                second = least;
                found = Some((field, look));
            } else {
                second = second.min(field.distance);
            }
        }
        let (first, look) = found?;
        let reach = self.tile.reach;
        let mut count = 0;
        if reach >= 0.5 && second - first.distance < reach {
            for (piece, away) in self.tile.near.iter().zip(away) {
                if away < first.distance + reach
                    && let Some(slot) = self.bodies.get_mut(count)
                {
                    *slot = piece.body;
                    count += 1;
                }
            }
        }
        let lead = [first.distance, second];
        let seen = match self.tile.shown(look, lead, &away) {
            Some(look) => Seen::One(look),
            None => Seen::Several(self.tile.mixed(p)?),
        };
        Some((first, seen, count))
    }

    fn shade(&self, p: [f32; 2], field: Field) -> [f32; 2] {
        self.even.unwrap_or_else(|| self.tile.shade(p, field))
    }
}

/// What the pixels of one tile have to look at.
struct Tile<'a> {
    /// Those that can be nearest or join, back to front.
    near: Few<'a>,
    /// Those that have a say in the shadow. None where the tile is all glass.
    cast: Few<'a>,
    /// All pieces of the group.
    looks: &'a [Look<'a>],
    /// Whether one of them is lit by a press.
    lit: bool,
    /// The longest reach in the group.
    reach: f32,
    /// How deep its shadow is.
    depth: f32,
    /// The widest ramp over which a piece goes over into the next, half of it.
    ramp: f32,
    k: f32,
    style: Style,
}

/// Some pieces of a group, without memory of their own.
struct Few<'a> {
    /// The first `count` are of use.
    pieces: [&'a Look<'a>; MAX_PIECES],
    count: usize,
}

impl<'a> Few<'a> {
    fn of(pieces: impl Iterator<Item = &'a Look<'a>>, any: &'a Look<'a>) -> Self {
        let mut few = Self {
            pieces: [any; MAX_PIECES],
            count: 0,
        };
        for (slot, piece) in few.pieces.iter_mut().zip(pieces) {
            *slot = piece;
            few.count += 1;
        }
        few
    }

    /// The one that is there, if there is one alone.
    fn only(&self) -> Option<&'a Look<'a>> {
        let [first, ..] = self.pieces;
        (self.count == 1).then_some(first)
    }

    fn iter(&self) -> impl Iterator<Item = &'a Look<'a>> {
        self.pieces.get(..self.count).unwrap_or(&[]).iter().copied()
    }
}

impl<'a> Tile<'a> {
    /// `from` is the centre of the first pixel. `None` where nothing is painted.
    fn new(from: [f32; 2], group: &Group<'a>) -> Option<Self> {
        let (looks, reach, ramp, k) = (group.looks, group.reach, group.ramp, group.site.scale);
        let middle = from.map(|v| v + TILE_HALF);
        let mut away = [f32::MAX; MAX_PIECES];
        let mut least = f32::MAX;
        for (away, look) in away.iter_mut().zip(looks) {
            *away = look.body.field(middle).distance;
            least = least.min(*away);
        }
        // All that the joins of a group can add to its outline.
        let joins = if looks.len() > 1 { 1.2 * reach } else { 0.0 };
        if least - TILE_RADIUS - joins > BLEED * k {
            return None;
        }
        let any = looks.first()?;
        // Of the pieces, those that some pixel has within `more` of its nearest one, or of which it
        // shows something `over` the others.
        let within = |more: f32, over: f32| {
            let far = (least + 2.0 * TILE_RADIUS + more).max(TILE_RADIUS + over);
            let near = looks.iter().zip(away).filter(|(_, away)| *away <= far);
            Few::of(near.map(|(look, _)| look), any)
        };
        let whole = least + TILE_RADIUS < -0.5;
        Some(Self {
            near: within(reach + ramp, ramp),
            cast: within(
                if whole {
                    f32::MIN
                } else {
                    (2.0 * DROP).max(NEAR) * k
                },
                f32::MIN,
            ),
            looks,
            lit: looks.iter().any(|look| look.light() > 0.0),
            reach,
            depth: group.depth,
            ramp,
            k,
            style: any.style,
        })
    }

    /// The one piece whose material shows where the pieces of `near` are this far `away`. `None`
    /// where it goes over into another one. `lead` is the nearest, and `one` and `two` say how far
    /// it and the next are.
    ///
    /// Pieces are painted back to front, as [`mixed`](Self::mixed) does. Here every ramp is taken
    /// for the widest one, so that most pixels have no need of it.
    fn shown(
        &self,
        lead: &'a Look<'a>,
        [one, two]: [f32; 2],
        away: &[f32; MAX_PIECES],
    ) -> Option<&'a Look<'a>> {
        let mut shown = Some(lead);
        for (look, away) in self.near.iter().zip(away) {
            let other = if look.index == lead.index { two } else { one };
            if away - other.max(0.0) <= -self.ramp {
                shown = Some(look);
            } else if ahead(*away, other, self.ramp) < self.ramp {
                shown = None;
            }
        }
        shown
    }

    /// `matter` in the shader.
    fn mixed(&self, p: [f32; 2]) -> Option<Shape> {
        let k = self.k;
        let mut away = [f32::MAX; MAX_PIECES];
        let (mut one, mut two, mut lead) = (f32::MAX, f32::MAX, 0);
        for (away, look) in away.iter_mut().zip(self.looks) {
            *away = look.body.field(p).distance;
            if *away < one {
                (two, one, lead) = (one, *away, look.index);
            } else {
                two = two.min(*away);
            }
        }
        let longest = |beside: f32, but: Option<usize>| {
            let looks = self.looks.iter().zip(away);
            let looks = looks.filter(|(look, _)| Some(look.index) != but);
            looks.fold(0.0_f32, |most, (look, away)| {
                let near = 1.0 - smoothstep(0.0, BESIDE * k, away - beside.max(0.0));
                most.max(look.run() * near)
            })
        };
        let (by_lead, by_rest) = (longest(two, Some(lead)), longest(one, None));
        let mut looks = self.looks.iter().zip(away);
        let (lowest, _) = looks.next()?;
        let mut mixed = lowest.matter();
        // `mixed` has the lowest already, which lies under all others whatever its own share is.
        for (look, away) in looks {
            let (other, beside) = if look.index == lead {
                (two, by_lead)
            } else {
                (one, by_rest)
            };
            let ramp = ramp(look.run().max(beside));
            let share = 1.0 - smoothstep(-ramp, ramp, ahead(away, other, ramp));
            if share > 0.0 {
                mixed = blend(&mixed, &look.matter(), share);
            }
        }
        Some(mixed)
    }

    /// Light under a press. It goes on into the pieces beside it, as far as it reaches.
    fn glow(&self, p: [f32; 2]) -> f32 {
        if !self.lit {
            return 0.0;
        }
        self.looks.iter().fold(0.0, |most, look| {
            let [x, y, ..] = look.shape.touch;
            let from = [p[0] - x, p[1] - y].map(|v| v / (GLOW_RADIUS * self.k));
            most.max(look.light() * fall(from[0] * from[0] + from[1] * from[1]))
        })
    }

    /// The line of pixels from `first` to `last`.
    fn row<'t>(
        &'t self,
        [first, last]: [[f32; 2]; 2],
        bodies: &'t mut [Body; MAX_PIECES],
    ) -> Row<'t, 'a> {
        let level = self.near.only().and_then(|look| {
            let field = look.body.field(first);
            (field == look.body.field(last)).then_some((field, look))
        });
        let even = level.and_then(|(field, _)| {
            self.cast.only()?;
            let shade = self.shade(first, field);
            (shade.map(f32::to_bits) == self.shade(last, field).map(f32::to_bits)).then_some(shade)
        });
        Row {
            tile: self,
            level,
            even,
            bodies,
        }
    }

    /// How much light the shadow takes at `p` from a white page, and how much the dark edge.
    fn shade(&self, p: [f32; 2], field: Field) -> [f32; 2] {
        let k = self.k;
        let mut away = [0.0; MAX_PIECES];
        let mut least = f32::MAX;
        for (away, look) in away.iter_mut().zip(self.cast.iter()) {
            *away = look.body.field(p).distance;
            least = least.min(*away);
        }
        // How strong it is, and how high the piece lies that casts it: of the pieces that are about
        // as near.
        let (mut cast, mut high) = (0.0_f32, 0.0_f32);
        for (away, look) in away.into_iter().zip(self.cast.iter()) {
            let near = (1.0 - (away - least) / (NEAR * k)).clamp(0.0, 1.0);
            cast = cast.max(near * look.presence);
            high = high.max(near * look.high);
        }
        let down = lerp(5.0, DROP, high) * k;
        let below = self
            .cast
            .iter()
            .map(|look| look.body.field([p[0], p[1] - down]).distance)
            .fold(f32::MAX, f32::min);
        let bleed = BLEED * k;
        let shade = lerp(0.10, 0.16, high) / (1.0 + (below / (lerp(4.6, 7.0, high) * k)).exp())
            + 0.05 * fall(field.distance.max(0.0) / (1.3 * k));
        let shade = shade * self.depth;
        let [across, _] = field.normal;
        let far = field.distance.max(0.0) / (0.6 * k);
        let edge = 0.26 * self.style.liquid.min(1.0) * across * across * fall(far * far);
        let fades = 1.0 - smoothstep(bleed * 0.6, bleed, field.distance);
        [shade, edge].map(|v| v * cast * self.style.shadow * fades)
    }
}

/// Half of the way over which a piece whose colour runs this far goes over into the next.
fn ramp(run: f32) -> f32 {
    run.max(0.75) * 0.5
}

/// How much farther a piece is than the outline of its rival, if that is outside.
fn ahead(away: f32, other: f32, ramp: f32) -> f32 {
    away - f32::midpoint(other, other.hypot(ramp))
}

fn blend(a: &Shape, b: &Shape, share: f32) -> Shape {
    let of = |part: fn(&Shape) -> [f32; 4]| {
        let (mut mixed, b) = (part(a), part(b));
        for (a, b) in mixed.iter_mut().zip(b) {
            *a = lerp(*a, b, share);
        }
        mixed
    };
    Shape {
        rect: of(|s| s.rect),
        radii: of(|s| s.radii),
        tone: of(|s| s.tone),
        ink: of(|s| s.ink),
        fx: of(|s| s.fx),
        touch: of(|s| s.touch),
        more: of(|s| s.more),
        page: of(|s| s.page),
    }
}

/// `exp(-x)`, and nothing where it is too little to be seen.
fn fall(x: f32) -> f32 {
    if x < 9.0 { (-x).exp() } else { 0.0 }
}

/// A pixel of the picture under the glass.
#[derive(Default)]
struct Page {
    bytes: [u8; 4],
    colour: Encoded,
    /// Luminance.
    bright: f32,
    /// How much more shadow it takes to see one here than on white.
    thin: f32,
    /// How much of anything is there.
    there: f32,
}

impl Page {
    /// Neighbours are often of one colour. `decoded` is every value of eight bits as light.
    fn see(&mut self, bytes: [u8; 4], decoded: &[f32; 256]) {
        if self.bytes == bytes {
            return;
        }
        let [b, g, r, there] = bytes;
        let whole = f32::from(there);
        self.bytes = bytes;
        self.there = whole / 255.0;
        self.colour = [r, g, b].map(|v| f32::from(v) / whole);
        self.bright = if there == u8::MAX {
            grey([r, g, b].map(|v| decoded.get(usize::from(v)).copied().unwrap_or(0.0)))
        } else {
            colour::luminance(self.colour)
        };
        self.thin = lerp(1.7, 1.0, self.bright.sqrt());
    }

    /// The premultiplied colour of the glass over it, at a place that the glass covers all of.
    fn under(&self, field: Field, look: &Look<'_>, edge: &Edge, glow: f32) -> [f32; 4] {
        if field.distance >= 0.5 {
            return [0.0; 4];
        }
        let [r, g, b] = look.over(self, edge, glow);
        [r, g, b, 1.0].map(|v| v * look.strength)
    }
}

/// What the last pixel of a line was. Along a straight edge the next one has the same place in the
/// glass, and over an even page the same colour.
#[derive(Default)]
struct Line {
    page: Page,
    place: Option<([u32; 3], usize)>,
    edge: Edge,
    under: [u8; 4],
    colour: Encoded,
}

impl Line {
    /// The premultiplied colour of the glass at a place that it covers all of.
    fn pixel(&mut self, field: Field, look: &Look<'_>, glow: f32) -> [f32; 4] {
        if glow > 0.0 {
            return self.page.under(field, look, &look.edge(field), glow);
        }
        if field.distance >= 0.5 {
            return [0.0; 4];
        }
        let [right, down] = field.normal.map(f32::to_bits);
        let place = Some(([field.distance.to_bits(), right, down], look.index));
        if self.place != place || self.under != self.page.bytes {
            if self.place != place {
                self.place = place;
                self.edge = look.edge(field);
            }
            self.under = self.page.bytes;
            self.colour = look.over(&self.page, &self.edge, 0.0);
        }
        let [r, g, b] = self.colour;
        [r, g, b, 1.0].map(|v| v * look.strength)
    }
}

/// One piece, with all that is the same for each of its pixels.
struct Look<'a> {
    index: usize,
    shape: &'a Shape,
    style: Style,
    k: f32,
    body: Body,
    /// From 0 to 1, and past it.
    liquid: f32,
    beyond: f32,
    presence: f32,
    /// Alpha of the glass while it comes.
    strength: f32,
    /// Half of the shorter side.
    half: f32,
    /// Depth of the rim.
    depth: f32,
    round: f32,
    /// Luminance of the tone, about.
    pale: f32,
    /// How high it lies.
    high: f32,
}

/// What the place of a pixel in the glass does to it, whatever is behind.
#[derive(Clone, Copy, Default)]
struct Edge {
    /// How open the material is at the shoulder.
    brim: f32,
    /// Light along the edge.
    line: f32,
    /// Shade on the shoulder, and on the side where light enters.
    shoulder: f32,
    entry: f32,
    /// Light that is gathered where it leaves.
    gather: f32,
    /// The thin line on a bright page.
    fine: f32,
    facing: f32,
    border: f32,
}

impl<'a> Look<'a> {
    fn new((index, shape): (usize, &'a Shape), style: Style, k: f32) -> Self {
        let [across, down, w, h] = shape.rect;
        let [tr, tg, tb, _] = shape.tone;
        let [reach, presence, ..] = shape.fx;
        let half = w.min(h);
        Self {
            index,
            shape,
            style,
            k,
            body: Body {
                centre: [across, down],
                half: [w, h],
                radii: shape.radii,
                reach,
            },
            liquid: style.liquid.min(1.0),
            beyond: (style.liquid - 1.0).max(0.0),
            presence,
            strength: smoothstep(0.0, 0.3, presence),
            half,
            depth: shoulder(half, shape.radii, style.liquid, k),
            round: shape.radii.iter().fold(half, |least, r| least.min(*r)),
            pale: grey([tr, tg, tb]),
            high: smoothstep(40.0, 68.0, half / k),
        }
    }

    /// The material alone, with the measures that belong to it.
    fn matter(&self) -> Shape {
        Shape {
            rect: [0.0, 0.0, self.half, self.half],
            radii: [self.round; 4],
            ..*self.shape
        }
    }

    /// How far its colour runs into the next piece.
    fn run(&self) -> f32 {
        let [_, run, ..] = self.shape.page;
        run
    }

    /// How strong the light under a press is.
    fn light(&self) -> f32 {
        let [_, _, light, _] = self.shape.fx;
        light
    }

    fn edge(&self, field: Field) -> Edge {
        let (k, liquid, pale) = (self.k, self.liquid, self.pale);
        let [.., clear] = self.shape.fx;
        let [_, rim, ..] = self.shape.more;
        let inside = (-field.distance).max(0.0);
        let brim = inside / (self.depth * (1.0 - 0.3 * liquid - 0.1 * self.beyond));
        let brim = (1.0 - brim).clamp(0.0, 1.0);

        let [nx, ny] = field.normal;
        let facing = (nx * LIGHT[0] + ny * LIGHT[1]) / nx.hypot(ny).max(0.5);
        let turned = 1.0 - facing * facing;
        let least = lerp(0.3, 0.1, pale);
        let strength = if facing > 0.0 { 1.0 } else { 0.82 };
        let lobe = least + (1.0 - least) * (1.0 - turned * turned) * strength;
        let wide = lerp(4.0, lerp(1.8, 3.0, pale), liquid);
        let fall = |width: f32| fall(inside / (width * k));
        let line = fall(lerp(0.9, 1.0, liquid)) * lerp(0.66, lerp(0.5, 1.25, pale), liquid)
            + fall(wide) * lerp(0.15, 0.30, liquid);
        let gleam = self.style.rim * self.presence;
        let shoulder = (fall((self.round / k).clamp(1.3, 6.0)) - fall(1.2)) * (0.35 + 0.65 * lobe);
        let dome = (1.0 - inside / (0.5 * self.half).min(self.round.max(1.0))).clamp(0.0, 1.0);
        let lit_side = facing * dome * liquid * gleam;
        let gather = if lit_side < 0.0 {
            (-lit_side).powf(lerp(3.0, 1.5, pale)) * lerp(0.13, 0.45, pale)
        } else {
            0.0
        };
        let edge = (inside - lerp(0.4, 0.3, liquid) * k) / (lerp(0.7, 0.5, liquid) * k);
        let border = self.style.border;
        Edge {
            brim: lerp(0.34, 0.5, liquid) * brim * brim * self.style.lens * (1.0 - clear),
            line: line * lobe * gleam * rim,
            shoulder: lerp(0.03, 0.13, pale) * shoulder * gleam * (1.0 - 0.6 * liquid),
            entry: lit_side.max(0.0) * dome * lerp(0.10, 0.05, pale),
            gather,
            fine: self::fall(edge * edge) * pale * lerp(0.6, 1.0, liquid) * gleam,
            facing,
            border: if border > 0.0 {
                (border * k - inside + 0.5).clamp(0.0, 1.0)
            } else {
                0.0
            },
        }
    }

    /// Colour of the material over a page.
    fn over(&self, page: &Page, edge: &Edge, glow: f32) -> Encoded {
        let (under, bright, liquid, pale) = (page.colour, page.bright, self.liquid, self.pale);
        let [tr, tg, tb, density] = self.shape.tone;
        let [ir, ig, ib, lift] = self.shape.ink;
        let [.., clear] = self.shape.fx;
        let [side, ..] = self.shape.more;
        let [_, _, limit, chroma] = self.shape.touch;
        let drowned = drowned(bright, pale);
        let against = drowned.max((1.0 - bright) * pale);

        let level = grey(under);
        let mut e = strengthen(under, level, lerp(1.0, chroma, self.presence), liquid);
        let dim = 1.0 - 0.36 * clear * smoothstep(0.3, 1.0, level);
        let open = (1.0 - edge.brim * (1.0 - lerp(0.6, 0.92, liquid) * against)) * self.presence;
        let before = e.map(|v| v * dim);
        e = squeeze(before, side, lift * open, liquid, clear);
        e = amber(e, before, side, liquid);
        e = colour::mix(e, [tr, tg, tb], density * open);

        let caught = lerp(lerp(0.55, 0.95, liquid), 1.3, level);
        let strongest = under.iter().fold(0.0_f32, |most, v| most.max(*v));
        let some = (strongest / 0.2).min(1.0);
        let light = edge.line * caught * lerp(0.7, 1.0, some);
        let light = light * (1.0 - lerp(0.75, 0.95, liquid) * drowned);
        let most = e.iter().fold(0.0_f32, |most, v| most.max(*v)) + 0.02;
        let own = e.map(|v| lerp(1.0, (v + 0.02) / most, 0.5));
        let shade = edge.shoulder * caught + edge.entry;
        e = e.map(|v| (v - shade).max(0.0));
        e = colour::mix(e, own, edge.gather * (1.0 - 0.95 * drowned));
        let fine = edge.fine * bright;
        let mut tint = own;
        for (tint, beside) in tint.iter_mut().zip(under) {
            *tint *= lerp(1.0, beside / strongest.max(1e-3), 0.3 * some);
        }
        e = colour::mix(e, tint, (light * 1.25).clamp(0.0, 1.0) * (1.0 - fine));
        e = e.map(|v| v - 0.07 * fine * (1.25 - 0.5 * edge.facing));
        if glow > 0.0005 {
            let more = e.map(|v| (v + (1.0 - v * 0.85) * glow * (1.0 - 0.5 * clear)).min(1.0));
            let (before, after) = (colour::luminance(e), colour::luminance(more));
            let share = (limit - before) / (after - before).max(1e-5);
            e = colour::mix(e, more, share.clamp(0.0, 1.0));
        }
        e = colour::mix(e, [ir, ig, ib], edge.border);
        e.map(|v| v.clamp(0.0, 1.0))
    }
}

/// Depth of the rim.
fn shoulder(half: f32, radii: [f32; 4], liquid: f32, k: f32) -> f32 {
    let round = radii.iter().fold(half, |least, r| least.min(*r));
    let frosted = (half * 0.62).min(30.0 * k).min(round);
    let beyond = (liquid - 1.0).max(0.0);
    let drop = (half * 0.5).min(9.4 * k + 0.108 * half) * (1.0 + 0.25 * beyond);
    let drop = drop.min((1.35 * round).max(10.0 * k));
    lerp(frosted, drop, liquid.min(1.0))
        .max(5.0 * k)
        .min(0.85 * half)
}

fn strengthen(e: Encoded, grey: f32, by: f32, liquid: f32) -> Encoded {
    let from = e.map(|v| v - grey);
    let up = from.iter().fold(f32::MIN, |most, v| most.max(*v));
    let down = -from.iter().fold(f32::MAX, |least, v| least.min(*v));
    let room = (((1.0 - grey) / up.max(1e-3)).min(grey / down.max(1e-3)) - 1.0).max(0.0);
    let more = (by - 1.0).max(0.0);
    let gain = lerp(by, 1.0 + more * room / (more + room).max(1e-3), liquid);
    from.map(|v| (grey + v * gain).clamp(0.0, 1.0))
}

/// How much of its light the rim of dark glass loses to a bright page.
fn drowned(bright: f32, pale: f32) -> f32 {
    smoothstep(0.2, 0.8, bright) * (1.0 - pale)
}

/// How much green a darkened yellow gives up, `AMBER` in the shader.
const AMBER: f32 = 0.35;

fn amber(e: Encoded, before: Encoded, side: f32, liquid: f32) -> Encoded {
    let most = |e: Encoded| e.into_iter().fold(0.0, f32::max);
    let lost = (1.0 - most(e) / most(before).max(1e-3)).clamp(0.0, 1.0);
    let [r, g, b] = e;
    let yellow = (r.min(g) - b).max(0.0);
    [r, g - AMBER * yellow * lost * (1.0 - side) * liquid, b]
}

/// Share of the squeeze, `SQUEEZE` in the shader.
const SQUEEZE: f32 = 1.7;
/// What dark glass has of its own over black, `SMOKE` in the shader.
const SMOKE: f32 = 0.12;

/// `clear` glass has dimmed a white page before this, and has no grey of its own.
fn squeeze(e: Encoded, side: f32, lift: f32, liquid: f32, clear: f32) -> Encoded {
    let l = lift.min(0.99);
    let q = SQUEEZE * (1.0 - side) * liquid * l / (1.0 - l);
    let most = grey(e.map(|v| (v - side) * (v - side))).sqrt();
    let most = (most / (1.0 - 0.36 * clear)).min(1.0);
    let smoke = 4.0 * SMOKE * l * (1.0 - l) * (1.0 - side) * (1.0 - clear) * (1.0 - most);
    e.map(|v| side + (v - side) * (1.0 - l) * (1.0 + q) / (1.0 + q * most) + smoke)
}

/// Centre of a pixel.
fn centre(pixel: u32) -> f32 {
    float(pixel) + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::{Air, Env};
    use crate::material::Glass;

    /// A number that both painters use stands in both, beside what it is for.
    #[test]
    fn the_shader_has_the_same_numbers() {
        let shader = include_str!("glass.wgsl");
        let there = |name: &str| -> f32 {
            let mut found = shader.lines().filter_map(|line| {
                let line = line.strip_prefix("const ")?.strip_prefix(name)?;
                let (_, value) = line.strip_prefix(": ")?.split_once(" = ")?;
                value.trim_end_matches([';', 'u']).parse().ok()
            });
            found.next().unwrap_or_else(|| panic!("no {name}"))
        };
        macro_rules! same {
            ($($name:ident)*) => {
                [$((stringify!($name), $name)),*]
            };
        }
        let here =
            same!(NEAR BESIDE GLOW_RADIUS PLAIN BUSY CALM CALM_FROST DEEP AMBER SQUEEZE SMOKE);
        for (name, value) in here {
            assert_eq!(value.to_bits(), there(name).to_bits(), "{name}");
        }
        for (name, value) in [
            ("MAX", float(u32::try_from(MAX_PIECES).unwrap())),
            ("PAIRS", float(PAIRS)),
        ] {
            assert_eq!(value.to_bits(), there(name).to_bits(), "{name}");
        }
    }

    /// `Look::extremes` looks at black and at white. No colour between them is worse: not the
    /// strongest red, which dark glass dims less than white.
    #[test]
    fn no_colour_of_the_page_is_worse_than_black_or_white() {
        let grey = |level: f32| colour::decode([level; 3]);
        let pairs = [(0.12, 0.93), (0.95, 0.11), (0.0, 1.0), (1.0, 0.0)];
        for (tone, ink) in pairs.map(|(tone, ink)| (grey(tone), grey(ink))) {
            for glass in [Glass::regular, Glass::icon].map(|make| make(tone, ink)) {
                for strength in [0.25, 0.5, 0.75, 1.0] {
                    let env = Env {
                        strength,
                        ..Env::default()
                    };
                    let air = Air::from(&env);
                    let look = air.look(&glass);
                    let [ir, ig, ib] = look.ink;
                    let [r, g, b] = look.tone;
                    let shape = Shape {
                        rect: [0.0, 0.0, 200.0, 100.0],
                        radii: [20.0; 4],
                        tone: [r, g, b, look.density],
                        ink: [ir, ig, ib, look.lift],
                        fx: [0.0, 1.0, 0.0, look.clear],
                        touch: [0.0, 0.0, look.limit(), look.chroma],
                        more: [look.side(), 1.0, look.soft, 0.0],
                        page: [0.0; 4],
                    };
                    let shown = Look::new((0, &shape), air.style(8.0), 1.0);
                    for index in 0..9_u16.pow(3) {
                        let page = [index / 81, index / 9 % 9, index % 9];
                        let page = Page {
                            colour: page.map(|v| f32::from(v) / 8.0),
                            ..Page::default()
                        };
                        let under = shown.over(&page, &Edge::default(), 0.0);
                        let contrast = colour::contrast(under, look.ink);
                        assert!(
                            contrast >= look.worst(look.ink) - 0.02,
                            "{contrast} over {:?} at {strength}, and {} at worst",
                            page.colour,
                            look.worst(look.ink)
                        );
                    }
                }
            }
        }
    }
}
