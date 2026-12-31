//! The shader's own functions, run in a compute pass.

use rune::render::Gpu;

use super::*;
use crate::shape::{Body, union};

const POINTS: usize = 4096;
const PROBE: &str = "
@group(1) @binding(0) var<storage, read_write> cells: array<vec4<f32>>;
@compute @workgroup_size(64) fn outline(@builtin(global_invocation_id) id: vec3<u32>) {
    let f = field(cells[id.x].xy);
    cells[id.x] = vec4(f.d, f.n, 0.0);
}
@compute @workgroup_size(64) fn mixture(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = cells[id.x].xy;
    let f = field(p);
    cells[id.x] = vec4(matter(p).tone.r, toward_light(f.n), f.d, 0.0);
}
@compute @workgroup_size(64) fn mirror(@builtin(global_invocation_id) id: vec3<u32>) {
    cells[id.x] = vec4(mirrored(cells[id.x].xy), 0.0, 0.0);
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
@compute @workgroup_size(64) fn landing(@builtin(global_invocation_id) id: vec3<u32>) {
    let p = cells[id.x].xy;
    let f = field(p);
    cells[id.x] = vec4(p + pull(f, matter(p)) * cells[id.x].z, f.d, 0.0);
}
";

fn bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

impl Painter {
    /// From now on every pixel of glass is as red as it takes reads of a texture to paint it, in steps
    /// of 255, and nothing else.
    pub(crate) fn count_reads(&mut self, device: &wgpu::Device) {
        const COUNT: &str = "
var<private> reads: f32 = 0.0;
fn counted() -> f32 {
    reads += 1.0;
    return 1.0;
}
@fragment fn fs(in: Vertex) -> @location(0) vec4<f32> {
    let made = painted(in);
    return vec4(reads / 255.0, 0.0, made.a, 1.0);
}
";
        let glass = include_str!("../glass.wgsl")
            .replace("textureSampleLevel(", "counted() * textureSampleLevel(")
            .replace(
                "@fragment fn fs(in: Vertex) -> @location(0)",
                "fn painted(in: Vertex) ->",
            );
        let source = [rune::render::CLIP_WGSL, COUNT, &glass].concat();
        self.pipelines = Some(Pipelines::from_source(device, source));
    }

    /// Has the driver be one that refuses the shader of the glass.
    pub(crate) fn refuse(&mut self, device: &wgpu::Device) {
        let broken = "this is not a shader".to_owned();
        self.pipelines = Some(Pipelines::from_source(device, broken));
    }
}

/// One of the entry points above, ready to run many times.
pub(crate) struct Kernel<'a> {
    gpu: &'a Gpu,
    layouts: [wgpu::BindGroupLayout; 2],
    pipeline: wgpu::ComputePipeline,
}

pub(crate) fn kernel<'a>(gpu: &'a Gpu, entry: &str) -> Kernel<'a> {
    rune::gpu::register_wgsl_compiler();
    let device = &gpu.device;
    let source = [
        rune::render::CLIP_WGSL,
        include_str!("../glass.wgsl"),
        PROBE,
    ]
    .concat();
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
        // How far the colour runs is of the size of the reach.
        out[29] = body.reach;
    }
    out
}

#[test]
fn the_first_window_takes_what_was_made_before_it() {
    let [Some(gpu), Some(other)] = [Gpu::test_headless(), Gpu::test_headless()] else {
        return;
    };
    let window = wgpu::TextureFormat::Bgra8Unorm;
    warm(&gpu.device);
    assert!(Pipelines::of(&gpu.device).glass(window).is_some());
    assert!(ready().is_none(), "it is kept alive for nobody");
    // On another device it is of no use, and must not wait for one that never comes.
    warm(&gpu.device);
    assert!(Pipelines::of(&other.device).glass(window).is_none());
    assert!(ready().is_none());
    warm(&gpu.device);
    cool();
    assert!(ready().is_none());
}

/// Solid glass with neither rim nor lens is all that nothing can be seen through.
#[test]
fn the_blur_is_made_wherever_a_pixel_shows_it() {
    let solid = Shape {
        tone: [0.0, 0.0, 0.0, 1.0],
        fx: [0.0, 1.0, 0.0, 0.0],
        ..Shape::default()
    };
    let plain = Style {
        lens: 0.0,
        liquid: 0.0,
        rim: 0.0,
        shadow: 1.0,
        border: 1.0,
        frost: 8.0,
        around: 8.0,
    };
    let shows = |shape: Shape, style: Style| {
        shows_frost(&Draw {
            slot: 0,
            shapes: vec![solid, shape],
            style,
            asks: Vec::new(),
        })
    };
    assert!(!shows(solid, plain));
    let mut thin = solid;
    thin.tone[3] = 0.95;
    let mut coming = solid;
    coming.fx[1] = 0.5;
    assert!(shows(thin, plain) && shows(coming, plain));
    assert!(shows(solid, Style { lens: 0.1, ..plain }));
    assert!(shows(solid, Style { rim: 0.1, ..plain }));
}

#[test]
fn groups_get_textures_of_about_their_own_size() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let area = |[w, h]: [u32; 2]| w * h;
    // A wide group, a tall one, two small ones, and more shapes than there are sets.
    let all = [
        [224, 64],
        [64, 160],
        [64, 64],
        [32, 64],
        [480, 32],
        [32, 480],
    ];
    for count in 1..=all.len() {
        let mut sets = Vec::new();
        let mut found = Vec::new();
        for _ in 0..3 * IDLE_FRAMES {
            age(&mut sets);
            found.clear();
            for &size in &all[..count] {
                let set = fitting(&mut sets, &gpu.device, size, size).unwrap();
                assert!(set.size[0] >= size[0] && set.size[1] >= size[1]);
                found.push((size, set.size));
                assert!(sets.len() <= SETS);
            }
        }
        for &(size, given) in &found {
            let own = area(given) <= 2 * area(size);
            assert!(count > SETS || own, "{given:?} for {size:?}");
        }
    }
}

/// One frame for each size, as while a window is resized.
#[test]
fn textures_of_passed_sizes_do_not_add_up() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let mut sets = Vec::new();
    for step in 1..60 {
        age(&mut sets);
        let size = [step * ROOM; 2];
        fitting(&mut sets, &gpu.device, size, [4096; 2]).unwrap();
        assert!(sets.len() <= 2, "{} sets at {size:?}", sets.len());
    }
}

#[test]
fn room_for_many_groups_goes_when_they_do() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let renderer = rune::render::Renderer::new(&gpu.device, wgpu::TextureFormat::Bgra8Unorm);
    let key = renderer.device_key();
    let mut painter = Painter::default();
    let room = |painter: &Painter| painter.uniforms.as_ref().map_or(0, |all| all.held.len());
    for (groups, wanted) in [(9, 16), (3, 4), (0, 0), (1, 1)] {
        for _ in 0..=IDLE_FRAMES {
            painter.meet(key);
            painter.begin(&gpu.device, groups);
            assert!(room(&painter) >= groups);
        }
        assert_eq!(room(&painter), wanted);
    }
}

#[test]
fn what_the_card_has_is_not_sent_again() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let mut all = Uniforms::new(&gpu.device, 2);
    let mut put = |index: usize, value: f32| {
        let mut block = bytes(&[value; 4]);
        all.put(&gpu.queue, index, &mut block)
    };
    assert!(put(0, 1.0) && put(1, 1.0));
    assert!(!put(0, 1.0) && !put(1, 1.0));
    // One group that moves says nothing about the other.
    assert!(put(0, 2.0) && !put(1, 1.0) && !put(0, 2.0));
    assert!(
        put(0, 1.0),
        "it is what it was once, and not what lies there"
    );
    assert!(!put(2, 1.0), "there is no room for it");
}

#[test]
fn a_window_and_its_layers_keep_their_pipelines() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let window = wgpu::TextureFormat::Bgra8Unorm;
    let mut pipelines = Pipelines::new(&gpu.device);
    pipelines.need(&gpu.device, window);
    pipelines.need(&gpu.device, HALF_FLOAT);
    let formats = |pipelines: &Pipelines| -> Vec<_> {
        pipelines.glass.iter().map(|(format, _)| *format).collect()
    };
    for format in [window, HALF_FLOAT, window] {
        pipelines.need(&gpu.device, format);
        assert_eq!(formats(&pipelines), [window, HALF_FLOAT]);
    }
    for format in [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Bgra8UnormSrgb,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    ] {
        pipelines.need(&gpu.device, format);
        assert!(pipelines.glass(format).is_some() && pipelines.glass.len() <= FORMATS);
    }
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
    // The last are a crowd, in which more pairs fill one point than the shader keeps in mind.
    for (count, wide) in [1, 2, 3, 5, MAX_PIECES]
        .map(|count| (count, 500.0))
        .into_iter()
        .chain([(MAX_PIECES, 160.0)])
    {
        let bodies: Vec<Body> = (0..count)
            .map(|_| Body {
                centre: [next() * wide, next() * 0.6 * wide],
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

/// Points down the line at `x`, a tenth of a pixel apart, with what the mixture is there: tone,
/// how far it faces the light, distance. The last body has a tone of 1 and the others of 0.
fn down(gpu: &Gpu, bodies: &[Body], x: f32, from: f32, to: f32) -> Vec<[f32; 4]> {
    let mut uniforms = uniforms(1.0, 1.0, bodies);
    uniforms[HEAD_FLOATS + SHAPE_FLOATS * (bodies.len() - 1) + 8] = 1.0;
    let points: Vec<[f32; 4]> = (0..u16::MAX)
        .map(|i| from + f32::from(i) * 0.1)
        .take_while(|y| *y < to)
        .map(|y| [x, y, 0.0, 0.0])
        .collect();
    compute(&kernel(gpu, "mixture"), &uniforms, &points)
}

/// The most that one of its numbers changes from one point of a line to the next.
fn step(line: &[[f32; 4]], which: usize) -> f32 {
    let steps = line.array_windows::<2>();
    steps
        .map(|[a, b]| (a[which] - b[which]).abs())
        .fold(0.0, f32::max)
}

/// Three drops leave a button upward, one after the other. The last has hardly begun to come,
/// so it hides behind the button with a reach of nearly nothing, a little in or already half way out.
#[test]
fn a_drop_that_only_begins_leaves_the_soft_edge_of_the_others() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let drop = |y: f32, reach: f32| Body {
        centre: [0.0, y],
        half: [28.0; 2],
        radii: [28.0; 4],
        reach,
    };
    let button = Body {
        radii: [20.0; 4],
        ..drop(0.0, 0.0)
    };
    for (beside, begun) in [
        (0.0, -2.0),
        (6.0, -2.0),
        (12.0, -2.0),
        (0.0, -14.0),
        (6.0, -14.0),
    ] {
        let before = [drop(-58.0, 22.0), drop(-80.0, 22.0), button];
        let after = [
            drop(begun, 0.6),
            drop(-58.0, 22.0),
            drop(-80.0, 22.0),
            button,
        ];
        let [before, after] = [
            down(&gpu, &before, beside, -50.0, 0.0),
            down(&gpu, &after, beside, -50.0, 0.0),
        ]
        .map(|line| step(&line, 0));
        assert!(before < 0.05, "{before}");
        assert!(
            after < 1.2 * before,
            "{after} from {begun}, and {before} without it"
        );
    }
}

#[test]
fn light_fades_out_between_pieces_that_part() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let row = |y: f32| Body {
        centre: [0.0, y],
        half: [60.0, 28.0],
        radii: [28.0; 4],
        reach: 22.0,
    };
    for gap in [2.0, 4.0, 6.0] {
        let line = down(&gpu, &[row(0.0), row(56.0 + gap)], 0.0, 0.0, 56.0 + gap);
        let neck = line.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!(neck < 0.0, "no glass between them: {neck}");
        let jump = step(&line, 1);
        assert!(jump < 0.05, "the light changes by {jump} at once");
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

/// Where the lens looks past what was copied it sees the page the other way round, and never one
/// place of it for a whole stretch.
#[test]
fn past_its_end_the_page_is_seen_in_a_mirror() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let (lo, hi) = ([10.0, -20.0], [130.0, 60.0]);
    let mut uniforms = uniforms(1.0, 1.0, &[]);
    uniforms[28..30].copy_from_slice(&lo);
    uniforms[30..32].copy_from_slice(&hi);
    let cells: Vec<[f32; 4]> = (0..240_u8)
        .map(|i| [f32::from(i) - 50.0, 80.0 - f32::from(i) * 0.5, 0.0, 0.0])
        .collect();
    let found = compute(&kernel(&gpu, "mirror"), &uniforms, &cells);
    for (from, to) in cells.iter().zip(&found) {
        for axis in 0..2 {
            let (v, lo, hi) = (from[axis], lo[axis], hi[axis]);
            let expected = if v < lo {
                2.0 * lo - v
            } else if v > hi {
                2.0 * hi - v
            } else {
                v
            };
            assert!((to[axis] - expected).abs() < 1e-3, "{from:?} to {to:?}");
        }
    }
}

/// The rim takes the picture from across the piece and out on the other side. A group reads no
/// farther around its pieces than their bleed. The colours lie up to a fourteenth farther
/// apart, and a pixel covers a stretch of the picture.
#[test]
fn a_lens_looks_no_farther_out_than_the_bleed() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let kernel = kernel(&gpu, "lens");
    for (scale, liquid) in [(1.0, 0.5), (1.0, 1.0), (1.6, 1.5), (1.0, 2.0), (3.0, 2.0)] {
        let cells: Vec<[f32; 4]> = (4..=320_u16)
            .map(|quarters| f32::from(quarters) * 0.25 * scale)
            .map(|half| [0.0, half, half, 1.0])
            .collect();
        let found = compute(&kernel, &uniforms(scale, liquid, &[]), &cells);
        for ([_, half, ..], [far, ..]) in cells.into_iter().zip(found) {
            let out = (1.2 * far - 2.0 * half) / scale;
            assert!(out < BLEED, "{out} at {half}, {scale} and {liquid}");
        }
    }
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
            // At the edge the picture comes from beyond the shoulder, and past the middle of the
            // shoulder it is nearly at its place.
            if inside < 0.02 * depth {
                assert!(far > 1.5 * depth, "{far} of {depth}");
            }
            assert!(
                inside < 0.5 * depth || far < 0.5 * depth,
                "{far} at {inside} of {depth}"
            );
            assert!(press > 1.0 || depth <= 0.5 * half + 5.0 * scale, "{half}");
        }
    }
}

/// The bend of a bar as it was measured in Apple's film of its glass, in shares of the height of
/// the bar: how far inside, and how far away the picture comes from.
#[test]
fn a_bar_bends_the_picture_as_apples_glass_does() {
    const FILM: [[f32; 2]; 6] = [
        [0.012, 0.42],
        [0.049, 0.24],
        [0.095, 0.127],
        [0.14, 0.061],
        [0.19, 0.022],
        [0.235, 0.004],
    ];
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let lens = kernel(&gpu, "lens");
    for (height, scale) in [(40.0, 1.0), (48.0, 1.0), (48.0, 2.0), (36.0, 1.5)] {
        let (high, half) = (height * scale, height * scale * 0.5);
        let cells = FILM.map(|[inside, _]| [inside * high, half, half, 0.0]);
        let found = compute(&lens, &uniforms(scale, 1.0, &[]), &cells);
        for ([inside, expected], [far, ..]) in FILM.into_iter().zip(found) {
            let far = far / high;
            assert!(
                (far - expected).abs() < 0.05,
                "{far} at {inside} of {height}, and not {expected}"
            );
        }
    }
    // A panel four times as high has a rim 1.68 times as deep that reaches 1.52 times as far.
    let cells = [48.0, 199.0].map(|height| [0.0, height * 0.5, 24.0, 0.0]);
    let found = compute(&lens, &uniforms(1.0, 1.0, &[]), &cells);
    let [bar, panel] = [found[0], found[1]];
    let [far, depth] = [panel[0] / bar[0], panel[1] / bar[1]];
    assert!(
        (1.4..1.85).contains(&far) && (1.5..1.85).contains(&depth),
        "{far} {depth}"
    );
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
        half > 1.1 * rest && full > 1.1 * half,
        "{rest} {half} {full}"
    );
}
