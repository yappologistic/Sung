//! The GPU side: blurring what is behind a group, and drawing the group over it.
//!
//! # Optics
//!
//! What separates this from a tinted rectangle is the edge. The middle of the glass is flat, and the
//! picture behind it stays where it is. Toward the rim the glass is a thick drop, whose measures are
//! those of Apple's own glass (<https://developer.apple.com/videos/play/wwdc2025/219/>, from 15:16 on):
//!
//! - The bent rim of a bar is a quarter of its height deep. A panel four times as high has a rim 1.7
//!   times that. It is never deeper than 1.35 times the radius of the corners, or a crease would show
//!   along their diagonals.
//! - Across it the shift grows as the slope of a quarter of a circle does, to 2.4 times the depth at
//!   the edge. So the outermost part stands the other way round. A test holds the curve against six
//!   points of Apple's film, and others that the middle is left alone and that in any frame in which
//!   pieces join the picture is not torn.
//! - The picture is as soft in the rim as in the middle. A sharp rim around a soft middle was a comb
//!   of streaks that ended in a seam.
//! - Where one pixel covers a long stretch of the picture, it shows the mean of nine samples along
//!   it.
//! - Red bends least, on clear glass only and faintly. Apple's regular glass has no fringe, so there
//!   the nine samples weigh the same in every colour.
//! - The sharp share under a symbol is read from the window itself, in all its pixels. The rim, and
//!   glass that carries words, read the first step of the blur, which has half of them: small text
//!   behind small text is easier to tell apart when it is softer.
//! - The edge of a small piece takes its picture from up to 24 points outside of the piece. That is
//!   less than the window is copied around its group, but near the edge of the window, or of what cuts
//!   the group off, there is no more of it. There the lens sees the copy in a mirror.
//!
//! The edge light comes from above and a little from the left. The top is the brightest, the bottom has
//! four fifths of that, and little is left at the sides. How strong it is follows what lies just
//! outside, so the line changes along the edge as the picture does. Where there is no light, at the
//! sides, a dark line not a point wide lies just outside of the edge: Apple added a "darkened edge" in
//! 2026 (<https://developer.apple.com/videos/play/wwdc2026/102/>, 22:40). A thick drop is a lens for
//! light as well: the side where it enters lies in shade, and it is gathered on the inside of the
//! other. That is what still says glass over an empty page. All of this light goes through the glass
//! and takes some of its colour along. On a page about as bright as itself it would only blur the edge,
//! so dark glass has none there, nor the dark line.
//!
//! The shadow is that of a group and not of a pixel: faint over a plain page, and nearly four times as
//! deep over words, where glass needs more to stand off. Apple's glass does this too
//! (<https://developer.apple.com/videos/play/wwdc2025/219/>, 11:32). One small pass more finds out
//! how much detail there is: two reads for every pixel around the pieces, or for four of them on a
//! dense screen. Fewer places, spread at random, made the shadow flicker under a text that scrolls.
//! The vertex shader takes the mean of that, so it is the same for all pieces. What it reads has at
//! most [`TEXELS`] texels on a side, because it runs four times for each piece.
//!
//! # Frosted
//!
//! Below the strength the material was designed at it goes over into frosted glass: a dual filter
//! blur (M. Bjørge, *Bandwidth-Efficient Rendering*, SIGGRAPH 2015) of 4 points at 32 points of
//! height to 10 points from 136, so larger pieces read as thicker. Its rim is wide and bends
//! little: the shift grows by 0.7 of a pixel per pixel, so nothing is seen twice, and the rim is
//! three quarters frost, because a stretched picture would be a comb of streaks.
//!
//! # Colour
//!
//! Light is blurred and bent as light: a window that blends in sRGB hands its picture over in
//! encoded values, and the first step of the blur decodes them. The tone is mixed in encoded
//! values, for the reason in the module `colour`.
//!
//! # Passes
//!
//! For each group: `n` steps down and `n - 1` up in half floats, over the group's own region of
//! the window, then one instanced draw into the window. The blur keeps its width in points at
//! any scale because `n` follows the scale and the deepest step mixes two levels. Of the steps up a
//! wide blur leaves out the last one or two, which cost the most, and where no pixel would show the
//! blurred picture all are left out.
//!
//! Nearly all of the cost is in the largest textures: the first step down, and the last one up where
//! the blur is narrow enough to go back to half of the pixels. So what counts
//! is the size of the region, not `n`. A pass clears and stores its whole target, also what lies
//! outside its scissor. On a card that draws in tiles the clear is free and the store goes to
//! memory, tile by tile
//! (<https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/picking-the-most-efficient-load-store-operations>).
//! So a group gets textures of about its own size, not those of the largest group.
//!
//! Smaller formats were weighed. Eight bits a channel round once more in every step, and the
//! material strengthens colour up to 2.8 times after that: flat pages would show bands. Packed
//! floats without alpha cannot tell where nothing lies behind the glass.

use std::io::Write as _;
use std::sync::{MutexGuard, PoisonError};

use rune::compose::DeviceKey;
use rune::render::{EffectPhase, EffectSite};
use rune::wgpu;

use crate::adapt::{Ask, Meter};
use crate::ahead;
use crate::motion::interpolate;

/// Most pieces in one group. The uniform block has room for as many.
pub const MAX_PIECES: usize = 16;
/// Points around the pieces that shadows need, and as far as the lens looks out of them.
pub(crate) const BLEED: f32 = 28.0;

const LEVELS: usize = 6;
/// Width of the blur after this many steps down and back, in pixels: the standard deviation of a
/// Gaussian with the same second moment, measured by blurring a point.
const WIDTHS: [f32; LEVELS] = [1.7, 3.8, 7.7, 15.5, 31.1, 62.2];
/// The steps up end at the level that is this many above the deepest, or at the first one. The texels
/// there are a quarter of the blur's width at most, and pictures made of them are at most one level
/// away from those of all steps. With 3 it is two.
const FINE: usize = 4;
const HALF_FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// How much detail there is, and for how much of the texel that holds.
const DETAIL: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// Pairs of places along the side of a cell, and points between the two of a pair: about a stem of a
/// letter and the gap beside it.
pub(crate) const PAIRS: u32 = 8;
pub(crate) const APART: f32 = 2.0;
/// Most texels of that along a side. In a larger group each stands for several cells of pairs.
const TEXELS: u32 = 32;
/// The largest alignment wgpu asks of a dynamic uniform offset.
const ALIGN: u64 = 256;
const ALIGN_BYTES: usize = 256;
/// Eight floats.
const STEP_BYTES: u64 = 32;
const HEAD_FLOATS: usize = 36;
const SHAPE_FLOATS: usize = 32;
const GROUP_BYTES: u64 = ((HEAD_FLOATS + SHAPE_FLOATS * MAX_PIECES) * 4) as u64;
/// Where the steps of a group begin, after its shapes.
const STEPS: u64 = GROUP_BYTES.next_multiple_of(ALIGN);
/// Room for one group: its shapes, then its steps down and up.
const STRIDE: u64 = STEPS + ALIGN * (2 * LEVELS as u64 - 1);
/// Frames for which textures are kept that no group uses, or only a much smaller one. A menu that
/// opens again soon finds them.
const IDLE_FRAMES: u32 = 240;
/// Most sets of textures at a time.
const SETS: usize = 4;
/// Sides of a texture are a multiple of this, so that a group that grows a little fits.
const ROOM: u32 = 32;
/// Formats that are drawn to at a time: the window's, and that of the layers a group may lie in.
const FORMATS: usize = 3;

/// One piece, in device pixels of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shape {
    pub rect: [f32; 4],
    pub radii: [f32; 4],
    pub tone: [f32; 4],
    pub ink: [f32; 4],
    pub fx: [f32; 4],
    pub touch: [f32; 4],
    pub more: [f32; 4],
    pub page: [f32; 4],
}

/// How a whole group is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Style {
    pub lens: f32,
    /// 0 for frosted glass, 1 for liquid glass as it was designed, 2 at full strength.
    pub liquid: f32,
    pub rim: f32,
    pub shadow: f32,
    /// Points.
    pub border: f32,
    /// Standard deviation of the blur in points. Liquid glass takes the light for its rim from it.
    pub frost: f32,
    /// The same for the light around the glass, which does not depend on its strength.
    pub around: f32,
}

/// Blur for a piece of this height, both in points.
pub(crate) fn frost(height: f32) -> f32 {
    interpolate(height, &[(32.0, 4.0), (136.0, 10.0)])
}

/// A group ready to draw. `slot` is its place in the frame's instances.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draw {
    pub slot: u32,
    pub shapes: Vec<Shape>,
    pub style: Style,
    /// Pieces that turn with the page, and want to know how bright it is behind them.
    pub asks: Vec<Ask>,
}

/// Everything that does not depend on the size of anything. Only the last step draws into a target of
/// the window, so only its pipeline is made for a format.
struct Pipelines {
    glass: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    glass_module: wgpu::ShaderModule,
    down: wgpu::RenderPipeline,
    detail: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    glass_layout: wgpu::BindGroupLayout,
    detail_layout: wgpu::BindGroupLayout,
    step_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The driver took a shader for wrong. Nothing here may be used then.
    refused: bool,
}

/// The shader of the blur.
const BLUR: &str = include_str!("blur.wgsl");

/// The shader of the glass, with what Rune gives a shader to stay inside a clip.
fn glass_source() -> String {
    [rune::render::CLIP_WGSL, include_str!("glass.wgsl")].concat()
}

/// Every stage of the pipelines: the text it is in, and its name there.
#[cfg(test)]
pub(crate) fn stages() -> Vec<(String, &'static str)> {
    let of = |text: String, names: &[&'static str]| -> Vec<_> {
        names.iter().map(|name| (text.clone(), *name)).collect()
    };
    let glass = of(glass_source(), &["vs", "fs", "everywhere", "detail"]);
    [glass, of(BLUR.to_owned(), &["vs", "down", "up"])].concat()
}

/// What [`warm`] made, and the device it is for. It waits here for the first window, which takes it.
#[expect(
    clippy::disallowed_types,
    reason = "taken once by a window, and held only to move what lies in it"
)]
static READY: std::sync::Mutex<Option<(u64, Pipelines)>> = std::sync::Mutex::new(None);

/// Makes the pipelines before there is a window, for the format windows have. The last one costs
/// nearly all of the first frame, on some drivers even when they built the same one before.
pub(crate) fn warm(device: &wgpu::Device) {
    let mut pipelines = Pipelines::new(device);
    pipelines.need(device, wgpu::TextureFormat::Bgra8Unorm);
    *ready() = Some((device.key().as_u64(), pipelines));
}

/// Drops what no window took. It keeps its device alive.
#[cfg(test)]
pub(crate) fn cool() {
    ready().take();
}

fn ready() -> MutexGuard<'static, Option<(u64, Pipelines)>> {
    // It is only ever taken out or put in whole.
    READY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One of the textures of a set: a chain and a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Down(usize),
    Up(usize),
}

/// What a step reads, besides the uniforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reads {
    source: Level,
    base: Level,
}

/// Two chains of textures, and the bind groups made for them.
struct Textures {
    size: [u32; 2],
    down: Vec<wgpu::TextureView>,
    /// Made when a step first ends in one: the first is three eighths of all, and a wide blur has no
    /// use for it.
    up: Vec<Option<wgpu::TextureView>>,
    /// How much detail the window has.
    detail: wgpu::TextureView,
    /// One for each way they have been read. There are 14.
    groups: Vec<(Reads, wgpu::BindGroup)>,
    /// Frames since a group used them. 0 in the frame that does.
    idle: u32,
    /// How often they were used for a group that is much smaller.
    loose: u32,
}

/// GPU resources, made on first use and kept while the device lives. What they hold is bounded:
/// at most [`SETS`] sets of textures, each no larger than half the window, rounded up, and uniforms
/// of [`STRIDE`] bytes for each group of the fullest of the last frames, up to a power of two.
/// Groups of about the same size share their textures: each group is blurred and drawn before the
/// next one is blurred.
#[derive(Default)]
pub(crate) struct Painter {
    device: Option<DeviceKey>,
    pipelines: Option<Pipelines>,
    textures: Vec<Textures>,
    uniforms: Option<Uniforms>,
    /// Frames for which there was room for twice the groups or more.
    spare: u32,
    /// For glass that turns light and dark.
    pub meter: Meter,
    bound: Option<Bound>,
    /// Whether [`Self::refused`] said that the pipelines were refused.
    known: bool,
    /// Kept for its memory: the uniforms of one group.
    block: Vec<u8>,
}

/// The uniforms of all groups, each at its own place in one buffer.
struct Uniforms {
    buffer: wgpu::Buffer,
    /// What lies there now, for each group there is room for. Glass that stands still over a page
    /// that moves has nothing new to say.
    held: Vec<Vec<u8>>,
}

impl Uniforms {
    fn new(device: &wgpu::Device, room: usize) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass uniforms"),
            size: STRIDE * room as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            held: vec![Vec::new(); room],
        }
    }

    /// Sends the `block` of a group if it is not there already. Returns whether it was sent, and
    /// leaves some memory for the next one in `block`.
    fn put(&mut self, queue: &wgpu::Queue, index: usize, block: &mut Vec<u8>) -> bool {
        let Some(held) = self.held.get_mut(index).filter(|held| *held != block) else {
            return false;
        };
        queue.write_buffer(&self.buffer, STRIDE * index as u64, block);
        std::mem::swap(held, block);
        true
    }
}

/// What the second half of painting a slot takes from the first.
struct Bound {
    slot: u32,
    group: wgpu::BindGroup,
    offset: u32,
}

/// How a blur of a given width is made.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    /// Steps down.
    down: usize,
    /// The level at which the steps up end.
    end: usize,
    /// The share of the deepest step against the one before.
    share: f32,
}

fn plan(width: f32) -> Plan {
    let found = WIDTHS.iter().position(|reached| width <= *reached);
    let down = found.map_or(LEVELS, |index| index + 1);
    let end = down.saturating_sub(FINE);
    // Variances add, so the mix is in squares.
    let after = |steps: usize| steps.checked_sub(1).and_then(|index| WIDTHS.get(index));
    let [before, reached] = [down - 1, down].map(|steps| after(steps).map_or(0.0, |w| w * w));
    let share = (width * width - before) / (reached - before);
    Plan {
        down,
        end,
        share: share.clamp(0.0, 1.0),
    }
}

/// Pixels of a source that may be read: corner, size.
type Area = [f32; 4];

impl Painter {
    /// Call first in a frame: lets go of what another device made.
    pub(crate) fn meet(&mut self, key: DeviceKey) {
        if self.device != Some(key) {
            self.release();
            self.device = Some(key);
        }
    }

    /// Whether the driver of this card draws no glass, for the one who asks at the start of a frame.
    pub(crate) fn refused(&mut self) -> bool {
        self.known = self.pipelines.as_ref().is_some_and(|made| made.refused);
        self.known
    }

    /// Whether another frame has to follow, because the card refused the glass in this one and nobody
    /// was told.
    pub(crate) fn waits(&self) -> bool {
        !self.known && self.pipelines.as_ref().is_some_and(|made| made.refused)
    }

    /// Call at the start of a frame with the number of groups in it.
    pub(crate) fn begin(&mut self, device: &wgpu::Device, groups: usize) {
        self.bound = None;
        age(&mut self.textures);
        let has = self.uniforms.as_ref().map_or(0, |all| all.held.len());
        let room = if groups == 0 {
            0
        } else {
            groups.next_power_of_two()
        };
        self.spare = if room < has { self.spare + 1 } else { 0 };
        if room > has || self.spare > IDLE_FRAMES {
            self.spare = 0;
            self.uniforms = None;
            // They hold the old buffer.
            for textures in &mut self.textures {
                textures.groups.clear();
            }
        }
        if room > 0 && self.uniforms.is_none() {
            self.uniforms = Some(Uniforms::new(device, room));
        }
    }

    pub(crate) fn texture_bytes(&self) -> u64 {
        self.textures.iter().map(Textures::bytes).sum()
    }

    pub(crate) fn release(&mut self) {
        *self = Self::default();
    }

    /// Drops what the next frame can make again quickly: all of it, or only what the last frame did
    /// not use. A window at rest has no next frame in which it would go by itself. Returns whether
    /// there was any.
    pub(crate) fn trim(&mut self, all: bool) -> bool {
        self.bound = None;
        if all {
            self.meter.reset();
        }
        let before = self.textures.len();
        self.textures.retain(|textures| !all && textures.idle == 0);
        let dropped = self.textures.len() < before;
        if self.textures.is_empty() {
            self.uniforms = None;
        }
        dropped
    }

    /// Draws the group at `site`. `index` is its place among the groups of this frame.
    pub(crate) fn paint(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        phase: EffectPhase<'_, '_>,
        site: &EffectSite<'_>,
        (index, draw): (usize, &Draw),
    ) {
        match phase {
            EffectPhase::Backdrop(encoder) => {
                self.bound = self.blur(device, queue, encoder, site, (index, draw));
            }
            EffectPhase::Draw(pass) => {
                if let (Some(pipelines), Some(bound)) = (&self.pipelines, &self.bound)
                    && bound.slot == site.index
                    && let Some(pipeline) = pipelines.glass(site.format)
                {
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &bound.group, &[bound.offset]);
                    let count = draw.shapes.len().min(MAX_PIECES);
                    pass.draw(0..4, 0..u32::try_from(count).unwrap_or(0));
                }
            }
        }
    }

    fn blur(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        site: &EffectSite<'_>,
        (index, draw): (usize, &Draw),
    ) -> Option<Bound> {
        let backdrop = site.backdrop?;
        let far = plan(draw.style.around * site.scale).down;
        // Where no frost is seen one step will do.
        let seen = if shows_frost(draw) {
            draw.style.frost
        } else {
            0.0
        };
        let Plan { down, end, share } = plan(seen * site.scale);
        let deepest = down.max(far);
        let (region, copied) = region(site, draw, float(1_u32 << deepest))?;
        let pipelines = self.pipelines.get_or_insert_with(|| Pipelines::of(device));
        pipelines.need(device, site.format);
        if pipelines.refused {
            return None;
        }
        let half = |length: u32| (length / 2).next_multiple_of(ROOM);
        let size = [region[2], region[3]].map(|v| half(pixels(v)));
        let [_, _, w, h] = site.scissor;
        let most = [w, h].map(|v| half(v.saturating_add(2 << deepest)));
        let textures = fitting(&mut self.textures, device, size, most)?;
        let all = self.uniforms.as_mut()?;
        let uniforms = &all.buffer;
        let start = STRIDE * index as u64;
        self.block.clear();
        // The sizes of the textures that are shown, as shares of the region.
        let shares = [far, end + 1].map(|steps| 1.0 / float(1_u32 << steps));
        // Without a shadow there is nothing to measure for.
        let shadow = draw.style.shadow > 0.0;
        let places = shadow.then(|| Places::of(site.scale, region));
        pack(
            &mut self.block,
            site,
            draw,
            (region, copied),
            (shares, places.as_ref()),
        );
        if let Some(places) = &places {
            let group = pipelines.looks(device, uniforms, backdrop);
            let start = u32::try_from(start).ok()?;
            let target = (&textures.detail, places.texels);
            cover(encoder, &pipelines.detail, (&group, start), target);
        }

        let mut steps = Steps {
            encoder,
            block: &mut self.block,
            start,
            encoded: site.srgb_blend,
        };
        let part = |level: usize| {
            let shrink = float(1_u32 << (level + 1));
            [0.0, 0.0, region[2] / shrink, region[3] / shrink]
        };
        // The window's picture is another one every time the window is resized, so what reads it is
        // not kept.
        let first = pipelines.reads(device, uniforms, [backdrop, backdrop]);
        let offset = [region[0], region[1]];
        let target = textures.down.first()?;
        steps.run(
            &pipelines.down,
            &first,
            (copied, offset),
            (target, part(0)),
            1.0,
        );
        steps.encoded = false;
        for level in 1..deepest {
            let source = Level::Down(level - 1);
            let reads = Reads {
                source,
                base: source,
            };
            let group = textures.group(device, pipelines, uniforms, reads)?;
            let from = (part(level - 1), [0.0; 2]);
            let target = (textures.down.get(level)?, part(level));
            steps.run(&pipelines.down, &group, from, target, 1.0);
        }
        let mut frost = Level::Down(down - 1);
        for level in (end..down - 1).rev() {
            let base = Level::Down(level);
            let reads = Reads {
                source: frost,
                base,
            };
            let group = textures.group(device, pipelines, uniforms, reads)?;
            let from = (part(level + 1), [0.0; 2]);
            let target = (textures.target(device, level)?, part(level));
            // Only the deepest step up mixes two levels.
            let share = if level + 2 == down { share } else { 1.0 };
            steps.run(&pipelines.up, &group, from, target, share);
            frost = Level::Up(level);
        }
        let texel = float(1_u32 << far);
        let place = |ask: &Ask| {
            let [x, y, w, h] = ask.rect;
            let [x, y] = [x - region[0], y - region[1]];
            Ask {
                rect: [x, y, w, h].map(|v| v / texel),
                ..*ask
            }
        };
        self.meter.copy(
            device,
            encoder,
            textures.down.get(far - 1)?.texture(),
            [region[2], region[3]].map(|side| pixels(side / texel)),
            draw.asks.iter().map(place).collect(),
        );
        let ambient = Level::Down(far - 1);
        let views = [
            textures.down.first()?,
            textures.view(frost)?,
            textures.view(ambient)?,
            backdrop,
            &textures.detail,
        ];
        let bound = Bound {
            slot: site.index,
            group: pipelines.shows(device, uniforms, views),
            offset: u32::try_from(start).ok()?,
        };
        all.put(queue, index, &mut self.block);
        Some(bound)
    }
}

/// Whether the blurred picture can be seen in any pixel of the group. It lies under the tone and
/// lights the rim. The glass of someone who asked for more contrast has neither.
fn shows_frost(draw: &Draw) -> bool {
    let solid = |shape: &Shape| shape.tone[3] >= 1.0 && shape.fx[1] >= 1.0;
    draw.style.rim > 0.0 || draw.style.lens > 0.0 || !draw.shapes.iter().all(solid)
}

/// Starts a frame: lets go of what no group used for long.
fn age(sets: &mut Vec<Textures>) {
    sets.retain_mut(|set| {
        set.idle += 1;
        set.idle <= IDLE_FRAMES
    });
}

/// Textures of at least `size`. Where those of the last frame got too small, new ones have room to
/// grow toward `most`, which is all the group may ever cover: a menu that opens would need larger
/// ones every few frames.
///
/// Textures of more than twice the area are taken as well, or a menu that closes would need new ones
/// too, but not for long: a small group beside a large one gets its own.
fn fitting<'a>(
    sets: &'a mut Vec<Textures>,
    device: &wgpu::Device,
    size: [u32; 2],
    most: [u32; 2],
) -> Option<&'a mut Textures> {
    let area = |[w, h]: [u32; 2]| u64::from(w) * u64::from(h);
    let full = sets.len() >= SETS;
    let best = sets
        .iter_mut()
        .enumerate()
        .filter(|(_, set)| set.size[0] >= size[0] && set.size[1] >= size[1])
        .min_by_key(|(_, set)| area(set.size));
    let found = if let Some((index, set)) = best {
        if area(set.size) > 2 * area(size) {
            set.loose += 1;
        }
        if set.loose <= IDLE_FRAMES || full {
            index
        } else {
            set.loose = 0;
            if set.idle > 0 {
                // Unless another group of this frame still wants them, they go with it.
                set.idle = IDLE_FRAMES;
            }
            sets.push(Textures::new(device, size));
            sets.len() - 1
        }
    } else {
        // What the last frame did not need is of a size that has passed. While a window is resized
        // the sets of every size on the way must not add up.
        sets.retain(|set| set.idle <= 1);
        let mut size = size;
        if sets.iter().any(|set| set.idle == 1) {
            let [w, h] = size;
            size = [w.max(most[0].min(w + w / 2)), h.max(most[1].min(h + h / 2))]
                .map(|side| side.next_multiple_of(ROOM));
        }
        if sets.len() >= SETS {
            // One that is large enough for whatever the oldest one was for takes its place.
            let (index, old) = sets.iter().enumerate().max_by_key(|(_, set)| set.idle)?;
            size = [old.size[0].max(size[0]), old.size[1].max(size[1])];
            sets.remove(index);
        }
        sets.push(Textures::new(device, size));
        sets.len() - 1
    };
    let set = sets.get_mut(found)?;
    set.idle = 0;
    Some(set)
}

/// The part of the window a group reads, and the part of it that was copied into the backdrop. That
/// is as large as the window and has every pixel where the window has it, also in a layer, which
/// begins at `site.origin`.
///
/// It starts and ends on a multiple of `grid`, the size of the coarsest texels of the blur, so that
/// they stay where they are while a group moves and the frost does not crawl.
fn region(site: &EffectSite<'_>, draw: &Draw, grid: f32) -> Option<(Area, Area)> {
    let bleed = BLEED * site.scale;
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    for shape in &draw.shapes {
        let [x, y, w, h] = shape.rect;
        lo = [lo[0].min(x - w - bleed), lo[1].min(y - h - bleed)];
        hi = [hi[0].max(x + w + bleed), hi[1].max(y + h + bleed)];
    }
    // The copy covers the slot's clipped rectangle with its bleed, and nothing past the target.
    let [x, y, w, h] = site.scissor.map(float);
    let [x, y] = [x + site.origin[0], y + site.origin[1]];
    let copied = [x, y, w, h];
    lo = [lo[0].max(x), lo[1].max(y)];
    hi = [hi[0].min(x + w), hi[1].min(y + h)];
    if hi[0] <= lo[0] || hi[1] <= lo[1] {
        return None;
    }
    // Beyond the copy its last row and column go on. The first texel there shows them alone, so one
    // is taken along.
    let lo = lo.map(|v| ((v - 2.0) / grid).floor() * grid);
    let hi = hi.map(|v| ((v + 2.0) / grid).ceil() * grid);
    Some(([lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]], copied))
}

/// Pixels from one place where detail is looked for to the next. Where a point has more than one pixel
/// the mean of four stands for them, which is one read for the card.
pub(crate) fn every(scale: f32) -> f32 {
    if scale < 1.6 { 1.0 } else { 2.0 }
}

/// Where a group looks at the page for detail.
struct Places {
    /// Pixels from one place to the next.
    every: f32,
    /// Pixels from one end of a pair to the other, down and across.
    apart: f32,
    /// Cells along the side of a texel.
    cells: f32,
    /// Texels in use.
    texels: [u32; 2],
}

impl Places {
    fn of(scale: f32, [_, _, width, height]: Area) -> Self {
        let every = every(scale);
        let in_sides = |length: f32| [width, height].map(|v| (v / length).ceil().max(1.0));
        let cell = float(PAIRS) * every;
        let [wide, high] = in_sides(cell * float(TEXELS));
        let cells = wide.max(high);
        Self {
            every,
            apart: (APART * scale).round(),
            cells,
            texels: in_sides(cell * cells).map(|side| pixels(side).min(TEXELS)),
        }
    }
}

/// Writes the uniforms of a group, up to where its steps begin.
fn pack(
    out: &mut Vec<u8>,
    site: &EffectSite<'_>,
    draw: &Draw,
    (region, copied): (Area, Area),
    ([ambient, frost], places): ([f32; 2], Option<&Places>),
) {
    let style = draw.style;
    let count = draw.shapes.len().min(MAX_PIECES);
    write(out, &site.origin);
    write(out, &site.size.map(float));
    write(out, &region);
    let numbers = [
        site.scale,
        u16::try_from(count).map_or(0.0, f32::from),
        if site.srgb_blend { 1.0 } else { 0.0 },
        style.lens,
        style.rim,
        style.shadow,
        style.border * site.scale,
        BLEED * site.scale,
        ambient,
        style.liquid,
    ];
    write(out, &numbers);
    write(out, &site.fade_stops);
    write(out, &site.instance.clip);
    write(out, &site.instance.fade.map(f32::from_bits));
    let [x, y, w, h] = copied;
    write(out, &[x, y, x + w, y + h]);
    let places = places.map_or([0.0; 3], |p| [p.every, p.apart, p.cells]);
    write(out, &[frost]);
    write(out, &places);
    for shape in draw.shapes.iter().take(MAX_PIECES) {
        for part in [
            shape.rect,
            shape.radii,
            shape.tone,
            shape.ink,
            shape.fx,
            shape.touch,
            shape.more,
            shape.page,
        ] {
            write(out, &part);
        }
    }
    out.resize(usize::try_from(STEPS).unwrap_or(0), 0);
}

/// Whole pixels in a length that is not negative.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a length in a window: positive, and far below the limit"
)]
pub(crate) fn pixels(length: f32) -> u32 {
    length as u32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "pixels of a window, exact up to 16 million"
)]
pub(crate) fn float(pixels: u32) -> f32 {
    pixels as f32
}

fn write(out: &mut Vec<u8>, values: &[f32]) {
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
}

/// Records the blur, one render pass per step.
struct Steps<'a> {
    encoder: &'a mut wgpu::CommandEncoder,
    /// The uniforms of the group, which each step adds its own to.
    block: &'a mut Vec<u8>,
    /// Where they will lie in the buffer.
    start: u64,
    /// Whether the source of the next step holds encoded values, as the picture of a window that
    /// blends in sRGB does. Light is blurred, not its encoding, so the first step decodes them.
    encoded: bool,
}

impl Steps<'_> {
    fn run(
        &mut self,
        pipeline: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
        (area, offset): (Area, [f32; 2]),
        (target, part): (&wgpu::TextureView, Area),
        share: f32,
    ) {
        let [x, y, w, h] = area;
        let at = self.start + self.block.len() as u64;
        write(
            self.block,
            &[
                offset[0],
                offset[1],
                share,
                if self.encoded { 1.0 } else { 0.0 },
                x + 0.5,
                y + 0.5,
                x + w - 0.5,
                y + h - 0.5,
            ],
        );
        self.block
            .resize(self.block.len().next_multiple_of(ALIGN_BYTES), 0);
        let size = [part[2], part[3]].map(|side| pixels(side).max(1));
        let group = (group, u32::try_from(at).unwrap_or(0));
        cover(self.encoder, pipeline, group, (target, size));
    }
}

/// A pass that draws `size` pixels of a texture, from its corner on, and leaves nothing beside them.
fn cover(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    (group, offset): (&wgpu::BindGroup, u32),
    (view, size): (&wgpu::TextureView, [u32; 2]),
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("glass blur"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_scissor_rect(0, 0, size[0], size[1]);
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[offset]);
    pass.draw(0..3, 0..1);
}

fn uniform(buffer: &wgpu::Buffer, size: u64) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer,
            offset: 0,
            size: wgpu::BufferSize::new(size),
        }),
    }
}

fn view(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn sampler(binding: u32, sampler: &wgpu::Sampler) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Sampler(sampler),
    }
}

/// A texture of a chain whose first level has this `size`.
fn blank(
    device: &wgpu::Device,
    size: [u32; 2],
    index: usize,
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("glass blur"),
        size: wgpu::Extent3d {
            width: (size[0] >> index).max(1),
            height: (size[1] >> index).max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Textures {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        Self {
            size,
            down: (0..LEVELS)
                .map(|index| blank(device, size, index, HALF_FLOAT))
                .collect(),
            up: vec![None; LEVELS - 1],
            detail: blank(device, [TEXELS; 2], 0, DETAIL),
            groups: Vec::new(),
            idle: 0,
            loose: 0,
        }
    }

    /// Eight bytes a texel, in every level that was made, and four for detail.
    fn bytes(&self) -> u64 {
        let level = |index: usize| -> u64 {
            let sides = self.size.map(|v| u64::from((v >> index).max(1)));
            sides.iter().product::<u64>() * 8
        };
        let up = self
            .up
            .iter()
            .enumerate()
            .filter(|(_, made)| made.is_some());
        (0..self.down.len()).map(level).sum::<u64>()
            + u64::from(TEXELS * TEXELS) * 4
            + up.map(|(index, _)| level(index)).sum::<u64>()
    }

    /// The texture that a step up ends in.
    fn target(&mut self, device: &wgpu::Device, index: usize) -> Option<&wgpu::TextureView> {
        let size = self.size;
        let made = self.up.get_mut(index)?;
        Some(made.get_or_insert_with(|| blank(device, size, index, HALF_FLOAT)))
    }

    fn view(&self, level: Level) -> Option<&wgpu::TextureView> {
        match level {
            Level::Down(index) => self.down.get(index),
            Level::Up(index) => self.up.get(index)?.as_ref(),
        }
    }

    /// The bind group for `reads`, made when it is first asked for.
    fn group(
        &mut self,
        device: &wgpu::Device,
        pipelines: &Pipelines,
        uniforms: &wgpu::Buffer,
        reads: Reads,
    ) -> Option<wgpu::BindGroup> {
        if let Some((_, group)) = self.groups.iter().find(|(made, _)| *made == reads) {
            return Some(group.clone());
        }
        let views = [self.view(reads.source)?, self.view(reads.base)?];
        let group = pipelines.reads(device, uniforms, views);
        self.groups.push((reads, group.clone()));
        Some(group)
    }
}

impl Pipelines {
    /// Those that [`warm`] made, if they are for this device, and new ones if not. Whatever was
    /// made for a device that no window took is dropped.
    fn of(device: &wgpu::Device) -> Self {
        match ready().take() {
            Some((key, made)) if key == device.key().as_u64() => made,
            _ => Self::new(device),
        }
    }

    fn new(device: &wgpu::Device) -> Self {
        Self::from_source(device, glass_source())
    }

    fn from_source(device: &wgpu::Device, glass: String) -> Self {
        let (made, refused) = tried(device, || Self::built(device, glass));
        Self { refused, ..made }
    }

    fn built(device: &wgpu::Device, glass: String) -> Self {
        rune::gpu::register_wgsl_compiler();
        ahead::register();
        let block = |size: u64| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(size),
            },
            count: None,
        };
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampling = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let glass_layout = layout(
            "glass",
            &[
                block(GROUP_BYTES),
                texture(1),
                texture(2),
                texture(3),
                sampling(4),
                texture(5),
                texture(6),
            ],
        );
        let detail_layout = layout(
            "glass detail",
            &[block(GROUP_BYTES), sampling(4), texture(5)],
        );
        let step_layout = layout(
            "glass blur",
            &[block(STEP_BYTES), texture(1), texture(2), sampling(3)],
        );
        let module = |label, source: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let glass = module("glass", glass);
        let blur = module("glass blur", BLUR.to_owned());
        let step = |entry| {
            let layout = (&blur, &step_layout);
            pipeline(device, layout, ["vs", entry], HALF_FLOAT, false)
        };
        let stages = ["everywhere", "detail"];
        Self {
            refused: false,
            glass: Vec::new(),
            down: step("down"),
            up: step("up"),
            detail: pipeline(device, (&glass, &detail_layout), stages, DETAIL, false),
            glass_module: glass,
            glass_layout,
            detail_layout,
            step_layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glass"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
        }
    }

    /// The pipeline that draws the glass into targets of `format`.
    fn glass(&self, format: wgpu::TextureFormat) -> Option<&wgpu::RenderPipeline> {
        self.glass
            .iter()
            .find_map(|(made, pipeline)| (*made == format).then_some(pipeline))
    }

    /// Makes that pipeline if there is none. A window and the layers in it can have different
    /// formats, so those used last are kept side by side.
    fn need(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.refused || self.glass(format).is_some() {
            return;
        }
        if self.glass.len() >= FORMATS {
            self.glass.remove(0);
        }
        let layout = (&self.glass_module, &self.glass_layout);
        let make = || pipeline(device, layout, ["vs", "fs"], format, true);
        let (made, refused) = tried(device, make);
        self.refused = refused;
        self.glass.push((format, made));
    }

    /// A bind group of a step of the blur.
    fn reads(
        &self,
        device: &wgpu::Device,
        uniforms: &wgpu::Buffer,
        [source, base]: [&wgpu::TextureView; 2],
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass blur"),
            layout: &self.step_layout,
            entries: &[
                uniform(uniforms, STEP_BYTES),
                view(1, source),
                view(2, base),
                sampler(3, &self.sampler),
            ],
        })
    }

    /// The bind group of the look for detail.
    fn looks(
        &self,
        device: &wgpu::Device,
        uniforms: &wgpu::Buffer,
        page: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass detail"),
            layout: &self.detail_layout,
            entries: &[
                uniform(uniforms, GROUP_BYTES),
                sampler(4, &self.sampler),
                view(5, page),
            ],
        })
    }

    /// The bind group of the last draw. The window's picture is another one every time the window is
    /// resized, so this is not kept.
    fn shows(
        &self,
        device: &wgpu::Device,
        uniforms: &wgpu::Buffer,
        [sharp, frost, ambient, page, detail]: [&wgpu::TextureView; 5],
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass"),
            layout: &self.glass_layout,
            entries: &[
                uniform(uniforms, GROUP_BYTES),
                view(1, sharp),
                view(2, frost),
                view(3, ambient),
                sampler(4, &self.sampler),
                view(5, page),
                view(6, detail),
            ],
        })
    }
}

/// Makes something, and finds out whether the driver took it for wrong. What it says goes to the
/// terminal, or nobody would learn why there is no glass.
fn tried<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> (T, bool) {
    let (made, errors) = wgpu::health::with_error_scopes(device, make);
    let found = errors.validation.or(errors.internal).or(errors.memory);
    if let Some(why) = &found {
        let _ = writeln!(std::io::stderr(), "no glass on this graphics card: {why}");
    }
    (made, found.is_some())
}

fn pipeline(
    device: &wgpu::Device,
    (module, layout): (&wgpu::ShaderModule, &wgpu::BindGroupLayout),
    [vertex, entry]: [&str; 2],
    format: wgpu::TextureFormat,
    over: bool,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(entry),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: over.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: if over {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
pub(crate) mod screens;
