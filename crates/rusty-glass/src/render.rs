//! The GPU side: blurring what is behind a group, and drawing the group over it.
//!
//! # Optics
//!
//! What separates this from a tinted rectangle is the edge. The middle of the glass is flat, and
//! the picture behind it stays where it is, and sharp. Toward the rim the glass is a thick drop:
//!
//! - The bent rim is `1.45 * (8 points + 0.18 * half)` deep, where `half` is half of the shorter
//!   side: 20 points of the 32 of a bar. It is never deeper than 1.35 times the radius of the
//!   corners, or a crease would show along their diagonals.
//! - Across it the shift grows with the power 2.7, to five times the depth at the edge. That is
//!   what a slab with a round shoulder does by Snell's law: over the outer half of the rim the picture
//!   is squeezed several times and stands the other way round. It never reaches past the thickness
//!   of the piece, or the rim would show what stands beside it. Tests hold all of that, that the
//!   middle is left alone, and that in any frame in which pieces join the picture is not torn.
//! - Where one pixel covers a long stretch of the picture, it shows the mean of nine samples along
//!   it. That keeps the rim sharp without shimmer and without frost.
//! - Red bends least. The samples lie between 0.9 and 1.1 of the shift, which makes the fringe.
//!
//! The edge light follows the angle between the normal and one light above to the left, as cosine
//! squared, so it runs out along the sides and returns at the opposite corner. How strong it is
//! follows what lies just outside, so the line changes along the edge as the picture does. A thick
//! drop is a lens for light as well: the side where it enters lies in shade, and it is gathered on
//! the inside of the other. That is what still says glass over an empty page. On a page as bright
//! as the glass there is no room for light, and a thin line of shade draws the edge.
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
//! any scale because `n` follows the scale and the deepest step mixes two levels.
//!
//! Solid glass, and glass with the outline of increased contrast, lets a twentieth of that through
//! or nothing. There the way up is left out, which is where most of the work is, and the deepest
//! step down is the frost as it is.

use std::io::Write as _;

use rune::compose::DeviceKey;
use rune::render::{EffectPhase, EffectSite};
use rune::wgpu;

use crate::ahead;
use crate::motion::interpolate;

/// Most pieces in one group. The uniform block has room for as many.
pub const MAX_PIECES: usize = 16;
/// Points around the pieces that shadows need.
pub(crate) const BLEED: f32 = 28.0;

const LEVELS: usize = 6;
/// Width of the blur after this many steps down and back, in pixels: the standard deviation of a
/// Gaussian with the same second moment, measured by blurring a point.
const WIDTHS: [f32; LEVELS] = [1.7, 3.8, 7.7, 15.5, 31.1, 62.2];
const HALF_FLOAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The largest alignment wgpu asks of a dynamic uniform offset.
const ALIGN: u64 = 256;
const STEP_FLOATS: usize = 8;
const HEAD_FLOATS: usize = 32;
const SHAPE_FLOATS: usize = 28;
const GROUP_BYTES: u64 = ((HEAD_FLOATS + SHAPE_FLOATS * MAX_PIECES) * 4) as u64;
/// Room for one group: its steps, then its shapes.
const STRIDE: u64 = ALIGN * (2 * LEVELS as u64) + GROUP_BYTES.next_multiple_of(ALIGN);
/// Frames for which textures may be larger than needed. A menu that opens again soon finds them.
const ROOMY_FRAMES: u32 = 240;
/// Regions start and end on this many pixels, so that the coarse texels of the blur stay where
/// they are while a group moves and the frost does not crawl.
const GRID: f32 = 64.0;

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

impl Style {
    /// Whether next to nothing of what is behind it is to be seen, and that is not bent.
    fn is_flat(&self) -> bool {
        self.lens <= 0.0
    }
}

/// Blur for a piece of this height, both in points.
pub(crate) fn frost(height: f32) -> f32 {
    interpolate(height, &[(32.0, 4.0), (136.0, 10.0)])
}

/// A group ready to draw. `slot` is its place in the frame's instances.
#[derive(Clone, Debug)]
pub(crate) struct Draw {
    pub slot: u32,
    pub shapes: Vec<Shape>,
    pub style: Style,
}

struct Pipelines {
    format: wgpu::TextureFormat,
    glass: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    glass_layout: wgpu::BindGroupLayout,
    step_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// The driver took a shader for wrong. Nothing here may be used then.
    refused: bool,
}

/// Makes the pipelines once, for the format windows have, so that the driver has them when the first
/// frame asks for them. That is all: a pipeline of the driver's own memory costs a fraction of a
/// millisecond, and handing these over would need the window's device before there is a window.
pub(crate) fn warm(device: &wgpu::Device) {
    drop(Pipelines::new(device, wgpu::TextureFormat::Bgra8Unorm));
}

/// The shader of the blur.
const BLUR: &str = include_str!("blur.wgsl");

/// The shader of the glass, with what Rune gives a shader to stay inside a clip.
fn glass_source() -> String {
    [rune::render::CLIP_WGSL, include_str!("glass.wgsl")].concat()
}

/// Every stage of the pipelines: the text it is in, and its name there.
#[cfg(test)]
pub(crate) fn stages() -> [(String, &'static str); 5] {
    let (glass, blur) = (glass_source(), BLUR.to_owned());
    [
        (glass.clone(), "vs"),
        (glass, "fs"),
        (blur.clone(), "vs"),
        (blur.clone(), "down"),
        (blur, "up"),
    ]
}

struct Textures {
    size: [u32; 2],
    down: Vec<wgpu::TextureView>,
    /// Empty as long as all glass is solid.
    up: Vec<wgpu::TextureView>,
}

/// GPU resources, made on first use and kept while the device lives. What they hold is bounded:
/// two chains of textures no larger than half the window, rounded up to the grid, and
/// uniforms of [`STRIDE`] bytes for each group of the fullest frame, up to a power of two. Textures are shared by all
/// groups: each group is blurred and drawn before the next one is blurred.
#[derive(Default)]
pub(crate) struct Painter {
    device: Option<DeviceKey>,
    /// Largest region of this frame, and frames since the textures were last needed whole.
    asked: [u32; 2],
    roomy: u32,
    pipelines: Option<Pipelines>,
    /// Whether [`Self::refused`] said that they were refused.
    known: bool,
    textures: Option<Textures>,
    uniforms: Option<(wgpu::Buffer, usize)>,
    bound: Option<(u32, wgpu::BindGroup, u32)>,
    /// Steps of the blur in this frame.
    steps: usize,
}

/// Blur of a given width: steps down, and the share of the deepest against the one before.
fn plan(width: f32) -> (usize, f32) {
    let mut before = 0.0;
    for (index, &reached) in WIDTHS.iter().enumerate() {
        if width <= reached {
            // Variances add, so the mix is in squares.
            let share = (width * width - before * before) / (reached * reached - before * before);
            return (index + 1, share.clamp(0.0, 1.0));
        }
        before = reached;
    }
    (LEVELS, 1.0)
}

/// Pixels of a source that may be read: corner, size.
type Area = [f32; 4];

impl Painter {
    /// Call first in a frame. What was made on another device is dropped.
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

    /// Call at the start of a frame, after [`Self::meet`], with the number of groups in it.
    pub(crate) fn begin(&mut self, device: &wgpu::Device, groups: usize) {
        self.bound = None;
        self.steps = 0;
        self.shrink();
        if groups > 0
            && self
                .uniforms
                .as_ref()
                .is_none_or(|(_, room)| *room < groups)
        {
            let room = groups.next_power_of_two();
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass uniforms"),
                size: STRIDE * room as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.uniforms = Some((buffer, room));
        }
    }

    /// Lets textures go that are more than twice what the last frames asked for.
    fn shrink(&mut self) {
        let asked = std::mem::take(&mut self.asked);
        let Some(textures) = &self.textures else {
            return;
        };
        let area = |[w, h]: [u32; 2]| u64::from(w) * u64::from(h);
        if area(asked) * 2 >= area(textures.size) {
            self.roomy = 0;
            return;
        }
        self.roomy += 1;
        if self.roomy > ROOMY_FRAMES {
            self.roomy = 0;
            self.textures = None;
        }
    }

    pub(crate) fn texture_bytes(&self) -> u64 {
        self.textures.as_ref().map_or(0, |textures| {
            let [w, h] = textures.size.map(u64::from);
            let chains = if textures.up.is_empty() { 1 } else { 2 };
            // Eight bytes a texel, and each chain a third larger than its first level.
            w * h * 8 * chains * 4 / 3
        })
    }

    pub(crate) fn steps(&self) -> usize {
        self.steps
    }

    pub(crate) fn release(&mut self) {
        *self = Self::default();
    }

    /// Drops what the next frame can make again quickly. Returns whether there was any.
    pub(crate) fn trim(&mut self) -> bool {
        self.bound = None;
        self.textures.take().is_some()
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
                self.blur(device, queue, encoder, site, (index, draw));
            }
            EffectPhase::Draw(pass) => {
                if let (Some(pipelines), Some((slot, group, offset))) =
                    (&self.pipelines, &self.bound)
                    && *slot == site.index
                {
                    pass.set_pipeline(&pipelines.glass);
                    pass.set_bind_group(0, group, &[*offset]);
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
    ) {
        let Some(backdrop) = site.backdrop else {
            return;
        };
        let Some((region, valid)) = region(site, &draw.shapes) else {
            return;
        };
        if self
            .pipelines
            .as_ref()
            .is_none_or(|p| p.format != site.format)
        {
            self.pipelines = Some(Pipelines::new(device, site.format));
        }
        if self.pipelines.as_ref().is_some_and(|made| made.refused) {
            return;
        }
        let flat = draw.style.is_flat();
        let size = [pixels(region[2]) / 2, pixels(region[3]) / 2];
        self.asked = [self.asked[0].max(size[0]), self.asked[1].max(size[1])];
        if self
            .textures
            .as_ref()
            .is_none_or(|t| t.size[0] < size[0] || t.size[1] < size[1] || !flat && t.up.is_empty())
        {
            let had = self.textures.as_ref().map_or([0, 0], |t| t.size);
            let up = !flat || self.textures.as_ref().is_some_and(|t| !t.up.is_empty());
            let size = [size[0].max(had[0]), size[1].max(had[1])];
            self.textures = Some(Textures::new(device, size, up));
        }
        let (Some(pipelines), Some(textures), Some((uniforms, _))) =
            (&self.pipelines, &self.textures, &self.uniforms)
        else {
            return;
        };
        let start = STRIDE * index as u64;
        let (levels, share) = plan(draw.style.frost * site.scale);
        let (far, _) = plan(draw.style.around * site.scale);
        let mut steps = Steps {
            device,
            encoder,
            pipelines,
            uniforms,
            data: Vec::with_capacity(2 * LEVELS),
            start,
            encoded: site.srgb_blend,
        };
        let part = |level: usize| {
            let shrink = float(1_u32 << (level + 1));
            [0.0, 0.0, region[2] / shrink, region[3] / shrink]
        };
        let mut source = (
            backdrop,
            valid,
            [region[0] - site.origin[0], region[1] - site.origin[1]],
        );
        for (level, target) in textures.down.iter().take(levels.max(far)).enumerate() {
            steps.run(&pipelines.down, source, None, (target, part(level)), 1.0);
            source = (target, part(level), [0.0, 0.0]);
            steps.encoded = false;
        }
        let (Some(ambient), Some(deepest)) =
            (textures.down.get(far - 1), textures.down.get(levels - 1))
        else {
            return;
        };
        source = (deepest, part(levels - 1), [0.0, 0.0]);
        let mut mix = share;
        let up = if flat { 0 } else { levels - 1 };
        for level in (0..up).rev() {
            let (Some(target), Some(base)) = (textures.up.get(level), textures.down.get(level))
            else {
                return;
            };
            steps.run(
                &pipelines.up,
                source,
                Some(base),
                (target, part(level)),
                mix,
            );
            source = (target, part(level), [0.0, 0.0]);
            mix = 1.0;
        }
        let frost = source.0;
        let data = steps.data;
        self.steps += data.len();
        for (step, values) in data.iter().enumerate() {
            queue.write_buffer(uniforms, start + ALIGN * step as u64, &bytes(values));
        }
        let at = start + ALIGN * (2 * LEVELS as u64);
        let share = |level: usize| 1.0 / float(1_u32 << level);
        let shares = (share(far), share(levels - up));
        queue.write_buffer(uniforms, at, &bytes(&pack(site, draw, region, shares)));
        let Some(sharp) = textures.down.first() else {
            return;
        };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass"),
            layout: &pipelines.glass_layout,
            entries: &[
                uniform(uniforms, GROUP_BYTES),
                view(1, sharp),
                view(2, frost),
                view(3, ambient),
                sampler(4, &pipelines.sampler),
            ],
        });
        self.bound = Some((site.index, group, u32::try_from(at).unwrap_or(0)));
    }
}

/// The part of the window a group reads, on the grid, and the part of the backdrop that is
/// fresh, in the backdrop's own pixels.
fn region(site: &EffectSite<'_>, shapes: &[Shape]) -> Option<(Area, Area)> {
    let bleed = BLEED * site.scale;
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    for shape in shapes {
        let [x, y, w, h] = shape.rect;
        lo = [lo[0].min(x - w - bleed), lo[1].min(y - h - bleed)];
        hi = [hi[0].max(x + w + bleed), hi[1].max(y + h + bleed)];
    }
    // The copy covers the slot's clipped rectangle with its bleed, and nothing past the target.
    let [x, y, w, h] = site.scissor.map(float);
    let valid = [x, y, w, h];
    lo = [lo[0].max(x + site.origin[0]), lo[1].max(y + site.origin[1])];
    hi = [
        hi[0].min(x + site.origin[0] + w),
        hi[1].min(y + site.origin[1] + h),
    ];
    if hi[0] <= lo[0] || hi[1] <= lo[1] {
        return None;
    }
    let lo = lo.map(|v| (v / GRID).floor() * GRID);
    let hi = hi.map(|v| (v / GRID).ceil() * GRID);
    Some(([lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]], valid))
}

/// The uniforms of a group. `ambient` and `frost` are the sizes of those textures as a share of the
/// region.
fn pack(
    site: &EffectSite<'_>,
    draw: &Draw,
    region: Area,
    (ambient, frost): (f32, f32),
) -> Vec<f32> {
    let style = draw.style;
    let count = draw.shapes.len().min(MAX_PIECES);
    let mut out = Vec::with_capacity(HEAD_FLOATS + SHAPE_FLOATS * MAX_PIECES);
    out.extend(site.origin);
    out.extend(site.size.map(float));
    out.extend(region);
    out.extend([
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
    ]);
    out.extend(site.fade_stops);
    out.extend(site.instance.clip);
    out.extend(site.instance.fade.map(f32::from_bits));
    out.extend([frost, 0.0, 0.0, 0.0]);
    for shape in draw.shapes.iter().take(MAX_PIECES) {
        for part in [
            shape.rect,
            shape.radii,
            shape.tone,
            shape.ink,
            shape.fx,
            shape.touch,
            shape.more,
        ] {
            out.extend(part);
        }
    }
    out.resize(HEAD_FLOATS + SHAPE_FLOATS * MAX_PIECES, 0.0);
    out
}

/// Whole pixels in a length that is not negative.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a length in a window: positive, and far below the limit"
)]
fn pixels(length: f32) -> u32 {
    length as u32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "pixels of a window, exact up to 16 million"
)]
fn float(pixels: u32) -> f32 {
    pixels as f32
}

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Records the blur, one render pass per step.
struct Steps<'a> {
    device: &'a wgpu::Device,
    encoder: &'a mut wgpu::CommandEncoder,
    pipelines: &'a Pipelines,
    uniforms: &'a wgpu::Buffer,
    data: Vec<[f32; STEP_FLOATS]>,
    start: u64,
    /// Whether the source of the next step holds encoded values, as the picture of a window that
    /// blends in sRGB does. Light is blurred, not its encoding, so the first step decodes them.
    encoded: bool,
}

impl Steps<'_> {
    fn run(
        &mut self,
        pipeline: &wgpu::RenderPipeline,
        (source, area, offset): (&wgpu::TextureView, Area, [f32; 2]),
        base: Option<&wgpu::TextureView>,
        (target, part): (&wgpu::TextureView, Area),
        share: f32,
    ) {
        let [x, y, w, h] = area;
        let at = self.start + ALIGN * self.data.len() as u64;
        self.data.push([
            offset[0],
            offset[1],
            share,
            if self.encoded { 1.0 } else { 0.0 },
            x + 0.5,
            y + 0.5,
            x + w - 0.5,
            y + h - 0.5,
        ]);
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass blur"),
            layout: &self.pipelines.step_layout,
            entries: &[
                uniform(self.uniforms, (STEP_FLOATS * 4) as u64),
                view(1, source),
                view(2, base.unwrap_or(source)),
                sampler(3, &self.pipelines.sampler),
            ],
        });
        let mut pass = self.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass blur"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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
        pass.set_scissor_rect(0, 0, pixels(part[2]).max(1), pixels(part[3]).max(1));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[u32::try_from(at).unwrap_or(0)]);
        pass.draw(0..3, 0..1);
    }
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

impl Textures {
    fn new(device: &wgpu::Device, size: [u32; 2], up: bool) -> Self {
        let level = |index: usize| {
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
                format: HALF_FLOAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self {
            size,
            down: (0..LEVELS).map(level).collect(),
            up: (0..if up { LEVELS - 1 } else { 0 }).map(level).collect(),
        }
    }
}

impl Pipelines {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self::from_source(device, format, glass_source())
    }

    /// Makes them, and finds out whether the driver takes them. What it says goes to the terminal, or
    /// nobody would learn why there is no glass.
    fn from_source(device: &wgpu::Device, format: wgpu::TextureFormat, glass: String) -> Self {
        let build = || Self::built(device, format, glass);
        let (made, errors) = wgpu::health::with_error_scopes(device, build);
        let found = errors.validation.or(errors.internal).or(errors.memory);
        if let Some(why) = &found {
            let _ = writeln!(std::io::stderr(), "no glass on this graphics card: {why}");
        }
        Self {
            refused: found.is_some(),
            ..made
        }
    }

    fn built(device: &wgpu::Device, format: wgpu::TextureFormat, glass: String) -> Self {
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
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampling = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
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
            ],
        );
        let step_layout = layout(
            "glass blur",
            &[
                block((STEP_FLOATS * 4) as u64),
                texture(1),
                texture(2),
                sampling(3),
            ],
        );
        let module = |label, source: String| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let glass = module("glass", glass);
        let blur = module("glass blur", BLUR.to_owned());
        let pipeline = |module: &wgpu::ShaderModule, entry, layout, format, over: bool| {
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
                    entry_point: Some("vs"),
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
        };
        Self {
            refused: false,
            format,
            glass: pipeline(&glass, "fs", &glass_layout, format, true),
            down: pipeline(&blur, "down", &step_layout, HALF_FLOAT, false),
            up: pipeline(&blur, "up", &step_layout, HALF_FLOAT, false),
            glass_layout,
            step_layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glass"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
        }
    }
}

#[cfg(test)]
pub(crate) mod screens {
    //! The shader's own functions, run in a compute pass.

    use rune::render::Gpu;

    use super::*;
    use crate::shape::{Body, union};

    impl Painter {
        /// Has the driver be one that refuses the shader of the glass.
        pub(crate) fn refuse(&mut self, device: &wgpu::Device) {
            let format = self.pipelines.as_ref().unwrap().format;
            let broken = "this is not a shader".to_owned();
            self.pipelines = Some(Pipelines::from_source(device, format, broken));
        }
    }

    const POINTS: usize = 4096;
    const PROBE: &str = "
@group(1) @binding(0) var<storage, read_write> cells: array<vec4<f32>>;
@compute @workgroup_size(64) fn outline(@builtin(global_invocation_id) id: vec3<u32>) {
    let f = field(cells[id.x].xy);
    cells[id.x] = vec4(f.d, f.n, 0.0);
}
@compute @workgroup_size(64) fn lens(@builtin(global_invocation_id) id: vec3<u32>) {
    let c = cells[id.x];
    var m = Matter();
    m.fx.y = 1.0;
    m.half = c.y;
    m.round = c.z;
    m.swell = c.w;
    cells[id.x] = vec4(shift_at(c.x, m), shoulder(m), 0.0, 0.0);
}
// From a pixel to the one behind the glass that it shows.
fn pull(f: Field, m: Matter) -> vec2<f32> {
    return -f.n * shift_at(max(-f.d, 0.0), m);
}
@compute @workgroup_size(64) fn landing(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = cells[id.x].xy;
    let f = field(p);
    cells[id.x] = vec4(p + pull(f, matter(p)) * cells[id.x].z, f.d, 0.0);
}
";

    /// One of the entry points above, ready to run many times.
    pub(crate) struct Kernel<'a> {
        gpu: &'a Gpu,
        layouts: [wgpu::BindGroupLayout; 2],
        pipeline: wgpu::ComputePipeline,
    }

    pub(crate) fn kernel<'a>(gpu: &'a Gpu, entry: &str) -> Kernel<'a> {
        rune::gpu::register_wgsl_compiler();
        let device = &gpu.device;
        let source = [rune::render::CLIP_WGSL, include_str!("glass.wgsl"), PROBE].concat();
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = |ty| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            })
        };
        let layouts = [
            layout(wgpu::BufferBindingType::Uniform),
            layout(wgpu::BufferBindingType::Storage { read_only: false }),
        ];
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layouts[0]), Some(&layouts[1])],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: None,
            layout: Some(&layout),
            module: &module,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        Kernel {
            gpu,
            layouts,
            pipeline,
        }
    }

    /// Runs the kernel over the cells.
    fn compute(kernel: &Kernel<'_>, uniforms: &[f32], cells: &[[f32; 4]]) -> Vec<[f32; 4]> {
        let (device, queue) = (&kernel.gpu.device, &kernel.gpu.queue);
        let size = cells.len() as u64 * 16;
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let block = buffer(GROUP_BYTES, wgpu::BufferUsages::UNIFORM);
        let work = buffer(
            size,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let back = buffer(size, wgpu::BufferUsages::MAP_READ);
        queue.write_buffer(&block, 0, &bytes(uniforms));
        queue.write_buffer(&work, 0, &bytes(cells.as_flattened()));
        let group = |index: usize, buffer: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &kernel.layouts[index],
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            })
        };
        let (first, second) = (group(0, &block), group(1, &work));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&kernel.pipeline);
            pass.set_bind_group(0, &first, &[]);
            pass.set_bind_group(1, &second, &[]);
            pass.dispatch_workgroups(u32::try_from(cells.len().div_ceil(64)).unwrap(), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&work, 0, &back, 0, size);
        queue.submit([encoder.finish()]);
        back.slice(..)
            .map_async(wgpu::MapMode::Read, Result::unwrap);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let view = back.slice(..).get_mapped_range().unwrap();
        view.as_chunks::<4>()
            .0
            .iter()
            .map(|v| f32::from_le_bytes(*v))
            .collect::<Vec<_>>()
            .as_chunks::<4>()
            .0
            .to_vec()
    }

    fn uniforms(scale: f32, liquid: f32, bodies: &[Body]) -> Vec<f32> {
        let mut out = vec![0.0; HEAD_FLOATS + SHAPE_FLOATS * MAX_PIECES];
        out[8] = scale;
        out[9] = f32::from(u8::try_from(bodies.len()).unwrap());
        out[17] = liquid;
        let (slots, _) = out[HEAD_FLOATS..].as_chunks_mut::<SHAPE_FLOATS>();
        for (body, out) in bodies.iter().zip(slots) {
            out[..2].copy_from_slice(&body.centre);
            out[2..4].copy_from_slice(&body.half);
            out[4..8].copy_from_slice(&body.radii);
            out[16] = body.reach;
            out[17] = 1.0;
        }
        out
    }

    /// Numbers from 0 to 1 that look random and are the same in every run.
    fn numbers() -> impl FnMut() -> f32 {
        let mut state = 0x2545_F491_u32;
        move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            f32::from(u16::try_from(state >> 16).unwrap()) / 65535.0
        }
    }

    #[test]
    fn the_shader_draws_the_outline_that_shape_describes() {
        let Some(gpu) = Gpu::test_headless() else {
            return;
        };
        let outline = kernel(&gpu, "outline");
        let mut next = numbers();
        for count in [1, 2, 3, 5, MAX_PIECES] {
            let bodies: Vec<Body> = (0..count)
                .map(|_| Body {
                    centre: [next() * 500.0, next() * 300.0],
                    half: [20.0 + next() * 80.0, 20.0 + next() * 40.0],
                    radii: [(); 4].map(|()| next() * 50.0),
                    reach: next() * 90.0,
                })
                .collect();
            let points: Vec<[f32; 4]> = (0..POINTS)
                .map(|_| [next() * 600.0 - 50.0, next() * 400.0 - 50.0, 0.0, 0.0])
                .collect();
            let drawn = compute(&outline, &uniforms(2.0, 0.0, &bodies), &points);
            for (p, f) in points.iter().zip(&drawn) {
                let expected = union([p[0], p[1]], &bodies).unwrap().distance;
                assert!(
                    (f[0] - expected).abs() < 0.02,
                    "{count} pieces at {p:?}: {} drawn, {expected} described",
                    f[0]
                );
            }
        }
    }

    /// The most that a step over the glass goes backwards in the picture behind it, as a share of
    /// the step, and where: 0 when no point is seen twice. Steps lead right, down and along the
    /// diagonal.
    pub(crate) fn worst_fold(
        landing: &Kernel<'_>,
        scale: f32,
        liquid: f32,
        bodies: &[Body],
    ) -> (f32, [f32; 2]) {
        const STEP: f32 = 0.75;
        let edge = |axis: usize, side: f32| {
            bodies
                .iter()
                .map(|b| side * b.centre[axis] + b.half[axis])
                .fold(f32::MIN, f32::max)
        };
        let count = |axis| {
            let length = edge(axis, 1.0) + edge(axis, -1.0);
            (0..u16::MAX)
                .take_while(|&i| f32::from(i) * STEP < length)
                .count()
        };
        let (wide, tall) = (count(0), count(1));
        let points: Vec<[f32; 4]> = (0..wide * tall)
            .map(|i| {
                let at = |steps: usize| f32::from(u16::try_from(steps).unwrap()) * STEP;
                // The farthest of the five taps, which spread the colours.
                [
                    at(i % wide) - edge(0, -1.0),
                    at(i / wide) - edge(1, -1.0),
                    1.07,
                    0.0,
                ]
            })
            .collect();
        let found = compute(landing, &uniforms(scale, liquid, bodies), &points);
        let mut worst = (0.0_f32, [0.0; 2]);
        for (i, (p, from)) in points.iter().zip(&found).enumerate() {
            for (x, y) in [(1, 0), (0, 1), (1, 1)] {
                if i % wide + x >= wide || i / wide + y >= tall {
                    continue;
                }
                let (q, to) = (points[i + y * wide + x], found[i + y * wide + x]);
                if from[2] > 0.0 || to[2] > 0.0 {
                    continue;
                }
                let step = [q[0] - p[0], q[1] - p[1]];
                let along = (to[0] - from[0]) * step[0] + (to[1] - from[1]) * step[1];
                let share = along / (step[0] * step[0] + step[1] * step[1]);
                if -share > worst.0 {
                    worst = (-share, [p[0], p[1]]);
                }
            }
        }
        worst
    }

    fn body(x: f32, half: [f32; 2], radius: f32, reach: f32) -> Body {
        Body {
            centre: [x, 0.0],
            half,
            radii: [radius; 4],
            reach,
        }
    }

    /// The largest distance in the picture between what two points of the glass show that are
    /// `step` pixels apart, right or down, and where.
    pub(crate) fn worst_stretch(
        landing: &Kernel<'_>,
        (scale, liquid): (f32, f32),
        bodies: &[Body],
        step: f32,
        around: [f32; 4],
    ) -> (f32, [f32; 2]) {
        const SIDE: u16 = 160;
        let points: Vec<[f32; 4]> = (0..SIDE)
            .flat_map(|y| (0..SIDE).map(move |x| [f32::from(x), f32::from(y)]))
            .flat_map(|[x, y]| {
                let at = [
                    around[0] + around[2] * x / f32::from(SIDE),
                    around[1] + around[3] * y / f32::from(SIDE),
                ];
                [[0.0, 0.0], [step, 0.0], [0.0, step]]
                    .map(|by| [at[0] + by[0], at[1] + by[1], 1.0, 0.0])
            })
            .collect();
        let found = compute(landing, &uniforms(scale, liquid, bodies), &points);
        let mut worst = (0.0_f32, [0.0; 2]);
        for (points, found) in points.chunks(3).zip(found.chunks(3)) {
            let (Some(from), Some(p)) = (found.first(), points.first()) else {
                continue;
            };
            for to in found.iter().skip(1) {
                let apart = (to[0] - from[0]).hypot(to[1] - from[1]);
                if from[2] <= 0.0 && to[2] <= 0.0 && apart > worst.0 {
                    worst = (apart, [p[0], p[1]]);
                }
            }
        }
        worst
    }

    #[test]
    fn frosted_glass_shows_no_point_of_the_picture_twice() {
        let Some(gpu) = Gpu::test_headless() else {
            return;
        };
        let landing = kernel(&gpu, "landing");
        for (half, radius) in [
            ([32.0, 48.0], 32.0),
            ([64.0, 48.0], 28.0),
            ([64.0, 48.0], 48.0),
            // Pressed, with tight corners.
            ([71.0, 53.0], 20.0),
            ([200.0, 32.0], 32.0),
            ([24.0, 24.0], 24.0),
            ([20.0, 20.0], 20.0),
            ([98.0, 138.0], 24.0),
        ] {
            for scale in [1.0, 1.6, 2.0] {
                let half = half.map(|v: f32| v * scale);
                let (fold, at) = worst_fold(
                    &landing,
                    scale,
                    0.0,
                    &[body(0.0, half, radius * scale, 0.0)],
                );
                assert!(fold <= 0.0, "{half:?} folds by {fold} at {at:?}");
            }
        }
    }

    /// Pieces of any size, how round they are, and how hard they are pressed: how far a point
    /// inside takes the picture from, and how deep the rim is.
    fn lenses(gpu: &Gpu, scale: f32, liquid: f32) -> Vec<([f32; 4], [f32; 2])> {
        let mut next = numbers();
        let cells: Vec<[f32; 4]> = (0..POINTS)
            .map(|_| {
                let half = (4.0 + next() * 156.0) * scale;
                [next() * half, half, half * (0.1 + 0.9 * next()), next()]
            })
            .collect();
        let found = compute(&kernel(gpu, "lens"), &uniforms(scale, liquid, &[]), &cells);
        let found = found.iter().map(|&[far, depth, ..]| [far, depth]);
        cells.into_iter().zip(found).collect()
    }

    #[test]
    fn the_lens_leaves_the_middle_flat() {
        let Some(gpu) = Gpu::test_headless() else {
            return;
        };
        for (scale, liquid) in [(1.0, 0.0), (1.6, 0.5), (1.0, 1.0), (2.0, 1.0), (1.6, 2.0)] {
            for ([inside, half, ..], [far, depth]) in lenses(&gpu, scale, liquid) {
                assert!(depth <= 0.85 * half + 1e-3, "{depth} in {half}");
                assert!(inside < depth || far <= 0.0, "{far} at {inside} of {depth}");
            }
        }
    }

    #[test]
    fn frosted_glass_pulls_and_liquid_glass_turns_the_picture_round() {
        let Some(gpu) = Gpu::test_headless() else {
            return;
        };
        for scale in [1.0, 1.6] {
            for ([inside, ..], [far, depth]) in lenses(&gpu, scale, 0.0) {
                assert!(
                    inside + far <= depth.max(inside) + 1e-2,
                    "past the shoulder"
                );
                assert!(
                    inside > 0.1 * depth || far > 0.4 * depth,
                    "{far} of {depth}"
                );
            }
            for ([inside, half, _, press], [far, depth]) in lenses(&gpu, scale, 1.0) {
                // At the edge the picture comes from beyond the shoulder, the other way round, and
                // never from beyond the piece.
                if inside < 0.1 * depth {
                    assert!(far > 1.5 * depth, "{far} of {depth}");
                }
                let thick = 2.0 * half;
                assert!(inside + far <= thick, "{far} at {inside} of {thick}");
                assert!(
                    !(0.3 * depth..depth).contains(&inside) || far + inside < 3.1 * depth,
                    "{far} at {inside} of {depth}"
                );
                // A bar is bent over more than a quarter of its height.
                let bar = (half - 32.0 * scale).abs() < 4.0 * scale;
                assert!(
                    !bar || press > 1.0 || depth > 9.0 * scale,
                    "{depth} of {half}"
                );
            }
        }
    }

    #[test]
    fn a_press_makes_the_drop_thicker() {
        let Some(gpu) = Gpu::test_headless() else {
            return;
        };
        let lens = kernel(&gpu, "lens");
        let cells: Vec<[f32; 4]> = [0.0, 0.5, 1.0]
            .map(|press| [2.0, 48.0, 32.0, press])
            .to_vec();
        let found = compute(&lens, &uniforms(1.0, 1.0, &[]), &cells);
        let [rest, half, full] = [0, 1, 2].map(|i: usize| found[i][0]);
        assert!(
            half > 1.05 * rest && full > 1.05 * half,
            "{rest} {half} {full}"
        );
    }

    /// Glass 40 thick: its edge shows what lies 31 further in.
    #[test]
    fn the_edge_shows_what_lies_far_inside() {
        let Some(gpu) = Gpu::test_headless() else {
            return;
        };
        let cells = [[0.0, 20.0, 20.0, 0.0]];
        let found = compute(&kernel(&gpu, "lens"), &uniforms(1.0, 1.0, &[]), &cells);
        let far = found[0][0];
        assert!((far - 31.0).abs() < 4.0, "{far}");
    }
}
