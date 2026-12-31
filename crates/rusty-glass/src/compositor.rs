//! The connection to Rune's frame.

use std::fmt;

use rune::compose::{CacheTrim, Compositor, CpuEffectSite, CpuFrame, EffectSlot, Frame};
use rune::render::{EffectPhase, EffectSite};
use rune::wgpu;

use crate::cpu;
use crate::group::{GROUP, PIECE};
use crate::piece::Area;
use crate::render::{self, Draw, Painter};
use crate::stage::{Laid, Stage, Surface};

/// Draws the glass of a window. Give it to `App::compositor`.
///
/// ```no_run
/// # use rune::{App, AppSpec, Cx, El, el};
/// # use rusty_glass::{GlassCompositor, Stage};
/// # #[derive(Default)]
/// # struct State { glass: Stage }
/// # fn view(_: &State, _: &mut Cx<State>) -> El { el() }
/// App::new(AppSpec::new("Player", (800.0, 600.0), State::default, view))
///     .compositor(GlassCompositor::new(|state: &State| &state.glass))
///     .run();
/// ```
pub struct GlassCompositor<S> {
    stage: fn(&S) -> &Stage,
    pass: GlassPass,
}

impl<S> fmt::Debug for GlassCompositor<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlassCompositor")
            .field("pass", &self.pass)
            .finish_non_exhaustive()
    }
}

impl<S> GlassCompositor<S> {
    /// `stage` finds the window's stage in its state.
    pub fn new(stage: fn(&S) -> &Stage) -> Self {
        Self {
            stage,
            pass: GlassPass::default(),
        }
    }
}

impl<S: 'static> Compositor<S> for GlassCompositor<S> {
    fn render(&mut self, frame: &mut Frame<'_, S>) {
        let clear = frame.rt.clear_color();
        let (device, queue) = (frame.device, frame.queue);
        frame.prepare_ui();
        let stage = (self.stage)(&frame.rt.state).clone();
        self.pass.begin(&stage, frame);
        let pass = &mut self.pass;
        frame
            .ui
            .draw_with_backdrop(frame.encoder, frame.target, clear, &mut |phase, site| {
                pass.hook(device, queue, phase, site);
            });
    }

    fn supports_cpu(&self) -> bool {
        true
    }

    fn render_cpu(&mut self, frame: &mut CpuFrame<'_, S>) {
        let stage = (self.stage)(&frame.rt.state).clone();
        self.pass.begin_cpu(&stage, frame);
        // Every slot that is not glass stays empty here, so glass alone decides.
        if self.pass.same_as_painted() {
            frame.effects_unchanged();
        }
        let pass = &self.pass;
        // If something else in the frame needs the card, Rune keeps that answer and waits for it.
        let painted = frame.draw_ui_with(&mut |site| {
            pass.hook_cpu(site);
        });
        self.pass.painted = painted.is_ok();
    }

    fn animating(&self) -> bool {
        self.pass.animating()
    }

    fn release_gpu(&mut self) {
        self.pass.release_gpu();
    }

    fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        self.pass.trim_caches(trim)
    }
}

/// The glass of a window for an app that has a compositor of its own.
///
/// In its `render`, after `Frame::prepare_ui`, call [`begin`](Self::begin) once, and
/// [`hook`](Self::hook) in the hook of `Renderer::draw_with_backdrop`. Its `animating`,
/// `release_gpu` and `trim_caches` pass on to the methods here.
///
/// So that the window can open before there is a device, it says yes in `supports_cpu` and calls
/// [`begin_cpu`](Self::begin_cpu) and [`hook_cpu`](Self::hook_cpu) in `render_cpu`.
///
/// ```no_run
/// use rune::compose::{CacheTrim, Compositor, Frame};
/// use rusty_glass::{GlassPass, Stage};
///
/// struct App { glass: Stage }
///
/// #[derive(Default)]
/// struct Mine { glass: GlassPass }
///
/// impl Compositor<App> for Mine {
///     fn render(&mut self, frame: &mut Frame<'_, App>) {
///         let clear = frame.rt.clear_color();
///         let (device, queue) = (frame.device, frame.queue);
///         frame.prepare_ui();
///         let stage = frame.rt.state.glass.clone();
///         self.glass.begin(&stage, frame);
///         let glass = &mut self.glass;
///         frame.ui.draw_with_backdrop(frame.encoder, frame.target, clear, &mut |phase, site| {
///             if !glass.hook(device, queue, phase, site) {
///                 // A slot of the app's own.
///             }
///         });
///     }
///
///     fn animating(&self) -> bool {
///         self.glass.animating()
///     }
///
///     fn release_gpu(&mut self) {
///         self.glass.release_gpu();
///     }
///
///     fn trim_caches(&mut self, trim: CacheTrim) -> bool {
///         self.glass.trim_caches(trim)
///     }
/// }
/// ```
#[derive(Default)]
pub struct GlassPass {
    painter: Painter,
    draws: Vec<Draw>,
    /// Whether the stage still moved in the last frame. A copy, because a stage may not go to
    /// another thread, and a second window over the same state asks that of its compositor. Only a
    /// frame sets anything off, so the copy is never behind.
    moving: bool,
    /// Whether the last frame was painted here without a card, and whether this one is the same.
    painted: bool,
    same: bool,
}

impl fmt::Debug for GlassPass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GlassPass")
            .field("groups", &self.draws.len())
            .finish_non_exhaustive()
    }
}

impl GlassPass {
    /// Reads where the glass was laid out, and moves it on.
    pub fn begin<S: 'static>(&mut self, stage: &Stage, frame: &mut Frame<'_, S>) {
        self.painter.meet(frame.device_key());
        // Without glass the pieces are plain surfaces, and those the view has to write.
        if stage.make_plain(self.painter.refused()) {
            frame.rt.invalidate();
        }
        self.painted = false;
        let (written, asks) = stage.asks();
        let found = self.painter.meter.begin(frame.device, written, asks);
        stage.found(&found);
        self.place(stage, frame.effect_slots(), frame.dt);
        self.painter.begin(frame.device, self.draws.len());
    }

    /// The same for a frame that is painted without a graphics card.
    pub fn begin_cpu<S: 'static>(&mut self, stage: &Stage, frame: &CpuFrame<'_, S>) {
        self.place(stage, frame.effect_slots(), frame.dt);
    }

    fn place<'a>(&mut self, stage: &Stage, slots: impl Iterator<Item = EffectSlot<'a>>, dt: f64) {
        let mut surfaces = Vec::new();
        let mut laid = Vec::new();
        let mut scale = 1.0;
        for slot in slots {
            let [group, piece, ..] = slot.data.map(f32::to_bits);
            match slot.mark {
                GROUP => {
                    scale = slot.scale;
                    // Its container begins as far inside of it as it reaches out.
                    let [_, wide, high, _] = slot.data;
                    surfaces.push(Surface {
                        slot: slot.index,
                        group,
                        corner: [
                            slot.rect[0] / slot.scale + wide,
                            slot.rect[1] / slot.scale + high,
                        ],
                    });
                }
                PIECE => laid.push(Laid {
                    group,
                    piece,
                    area: area(&slot),
                    radii: slot.instance.radii.map(|radius| radius / slot.scale),
                }),
                _ => {}
            }
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "seconds between two frames"
        )]
        let dt = dt as f32;
        let draws = stage.frame(&surfaces, &laid, scale, dt);
        self.same = self.draws == draws;
        self.draws = draws;
        self.moving = stage.moving();
    }

    /// Paints the slot if it is glass, and returns whether it was.
    pub fn hook(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        phase: EffectPhase<'_, '_>,
        site: &EffectSite<'_>,
    ) -> bool {
        let found = self
            .draws
            .iter()
            .enumerate()
            .find(|(_, d)| d.slot == site.index && site.mark == GROUP);
        if let Some(draw) = found {
            self.painter.paint(device, queue, phase, site, draw);
        }
        site.mark == GROUP || site.mark == PIECE
    }

    /// Whether the glass of this frame is what the last one painted without a card. Then only what
    /// lies behind it can have changed, and Rune paints again no more than that.
    fn same_as_painted(&self) -> bool {
        self.painted && self.same
    }

    /// Paints the slot without a graphics card if it is glass, and returns whether it was.
    pub fn hook_cpu(&self, site: &mut CpuEffectSite<'_>) -> bool {
        if site.mark == GROUP
            && let Some(draw) = self.draws.iter().find(|d| d.slot == site.index)
        {
            cpu::paint(site, draw);
        }
        site.mark == GROUP || site.mark == PIECE
    }

    /// Whether something still moves and the window has to go on drawing.
    pub fn animating(&self) -> bool {
        self.moving || self.painter.meter.waits() || self.painter.waits()
    }

    /// Bytes of GPU textures held now. Pipelines and uniforms come on top, a few kilobytes that do
    /// not grow with the window.
    pub fn texture_bytes(&self) -> u64 {
        self.painter.texture_bytes()
    }

    /// Drops everything made on the device.
    pub fn release_gpu(&mut self) {
        self.painter.release();
    }

    /// Drops the textures when the window is hidden or memory is short, and at any other time those
    /// that the last frame did not use. The next frame makes them again. Returns whether there were
    /// any.
    pub fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        let all = matches!(
            trim,
            CacheTrim::Rest { all: true } | CacheTrim::MemoryWarning { .. }
        );
        self.painter.trim(all)
    }
}

/// What [`warm`] started. Keep it until the window is closed.
#[derive(Debug)]
#[must_use = "dropped at once, it waits for the work it should have started early"]
pub struct Warming {
    /// Hangs up once the pipelines are made, or will not be.
    #[cfg(target_os = "macos")]
    made: std::sync::mpsc::Receiver<()>,
}

impl Drop for Warming {
    /// Waits until nothing is being made any more. A program that ends while its driver still
    /// builds a pipeline can crash in the driver.
    fn drop(&mut self) {
        // There what follows takes the thread that makes the device for done while that still lets
        // go of what no window took, and with it of pipelines on their way. Taking it waits for the
        // thread, and letting go of the renderer for its pipelines, which need the device.
        #[cfg(target_os = "macos")]
        if let Some((device, renderer)) = rune::render::prewarm::take() {
            drop(renderer);
            drop(device);
        }
        // It says whether everything ended in time. Nothing more can be done if not.
        let _ = rune::shutdown_gpu();
        // Nor does it wait for the pipelines of the glass there.
        #[cfg(target_os = "macos")]
        let _ = self.made.recv_timeout(std::time::Duration::from_secs(10));
        render::cool();
    }
}

/// Starts a thread that makes the graphics device and every pipeline of the glass, for the window
/// to take. Call it first in `main`: while the program reads its files the driver can already
/// work, and no frame has to wait for a pipeline.
///
/// The driver keeps what it built on disk, by the text of the shaders. A cold start is one after
/// an update of the driver or of the glass, not after every new build of the program.
#[cfg(not(target_os = "macos"))]
pub fn warm() -> Warming {
    rune::warm_gpu_with(wgpu::Features::empty(), render::warm);
    Warming {}
}

/// Starts a thread that makes the graphics device and every pipeline of the glass, for the window
/// to take. Call it first in `main`: while the program reads its files the driver can already
/// work, and no frame has to wait for a pipeline.
#[cfg(target_os = "macos")]
pub fn warm() -> Warming {
    let (making, made) = std::sync::mpsc::channel::<()>();
    // The other one does nothing here. This one is for the device the window takes.
    rune::prewarm_gpu_with(move |gpu| {
        // Without a device any more there is nothing to make them for.
        let _ = gpu.with(|device, _| render::warm(device));
        drop(making);
    });
    Warming { made }
}

fn area(slot: &EffectSlot<'_>) -> Area {
    let [x, y, w, h] = slot.rect.map(|v| v / slot.scale);
    let half = [w * 0.5, h * 0.5];
    Area {
        centre: [x + half[0], y + half[1]],
        half,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use rune::render::Gpu;
    use rune::tooling::{HeadlessStepperConfig, RgbaFrame as Picture};
    use rune::{App, AppSpec, Color, Cx, El};

    use super::*;
    use crate::{Env, Glass};

    const SIZE: (f32, f32) = (480.0, 160.0);
    /// Left, top, width, height.
    const BAR: [f32; 4] = [60.0, 48.0, 360.0, 64.0];

    struct State {
        stage: Stage,
        glass: Glass,
    }

    #[derive(Default)]
    struct Counting(Rc<RefCell<GlassPass>>);

    impl Compositor<State> for Counting {
        fn render(&mut self, frame: &mut Frame<'_, State>) {
            let clear = frame.rt.clear_color();
            let (device, queue) = (frame.device, frame.queue);
            frame.prepare_ui();
            let stage = frame.rt.state.stage.clone();
            let mut pass = self.0.borrow_mut();
            pass.begin(&stage, frame);
            frame
                .ui
                .draw_with_backdrop(frame.encoder, frame.target, clear, &mut |phase, site| {
                    pass.hook(device, queue, phase, site);
                });
        }
    }

    fn view(state: &State, _: &mut Cx<State>) -> El {
        let [left, top, width, height] = BAR;
        let mut group = state.stage.group("bar");
        let bar = group.piece("bar", state.glass).size(width, height).pill();
        let bar = rune::row().child(bar.el());
        let bar = group.el(bar);
        let page = rune::el().w_full().h_full().fill(Color::WHITE);
        page.child(rune::row().absolute(left, top).child(bar))
    }

    /// Reads of a texture for a pixel of the bar: the mean of its shadow, its rim and its middle.
    fn reads(picture: &Picture, scale: f32) -> [f32; 3] {
        let [left, top, width, height] = BAR;
        let mut found = [[0.0; 2]; 3];
        for (at, pixel) in (0_u32..).zip(picture.bytes.as_chunks::<4>().0) {
            let &[red, green, ..] = pixel;
            // The page is white, and nothing that was counted has any green.
            if green > 0 {
                continue;
            }
            let [x, y] = [at % picture.width, at / picture.width]
                .map(|place| (render::float(place) + 0.5) / scale);
            let (x, y) = (x - left - width * 0.5, y - top - height * 0.5);
            let along = (x.abs() - (width - height) * 0.5).max(0.0);
            let place = match height * 0.5 - along.hypot(y) {
                inside if inside < 0.0 => 0,
                inside if inside < 14.0 => 1,
                _ => 2,
            };
            found[place][0] += f32::from(red);
            found[place][1] += 1.0;
        }
        found.map(|[sum, count]| sum / count)
    }

    /// On a real card the reads count for more than the arithmetic. This counts them, so it says the
    /// same on any computer. Nine reads of the page and nine of its frost for every pixel of the rim
    /// would look the same.
    #[test]
    fn a_pixel_reads_the_page_no_more_often_than_it_has_to() {
        const SCALE: f32 = 2.0;
        let Some(gpu) = Gpu::test_headless().map(Arc::new) else {
            return;
        };
        let pass = Rc::new(RefCell::new(GlassPass::default()));
        let state = || State {
            stage: Stage::new(),
            glass: Glass::clear(),
        };
        let app = App::new(AppSpec::new("reads", SIZE, state, view))
            .compositor(Counting(Rc::clone(&pass)));
        let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
        let mut stepper = app
            .headless_stepper_with_gpu(Arc::clone(&gpu), config)
            .unwrap();
        stepper.step_frame().unwrap();
        pass.borrow_mut().painter.count_reads(&gpu.device);
        let regular = Glass::regular(Color::WHITE, Color::BLACK);
        let icon = Glass::icon(Color::WHITE, Color::BLACK);
        for (name, glass, strength, [most_rim, most_middle]) in [
            ("solid", regular, 0.0, [4.1, 3.1]),
            ("frosted", regular, 0.25, [10.0, 4.0]),
            ("regular", regular, 0.5, [9.0, 3.1]),
            ("symbol", icon, 0.5, [11.5, 4.1]),
            ("clear", Glass::clear(), 0.5, [11.5, 3.1]),
            ("full", regular, 1.0, [11.0, 3.5]),
        ] {
            stepper.update(|state, _| {
                state.glass = glass;
                state.stage.set_env(Env {
                    strength,
                    ..Env::default()
                });
            });
            stepper.step_frame().unwrap();
            stepper.state().stage.settle();
            stepper.step_frame().unwrap();
            let found = reads(&stepper.read_rgba_buffer().unwrap(), SCALE);
            let [shadow, rim, middle] = found;
            println!("{name}: {found:.1?}");
            assert!((1.0..2.1).contains(&shadow), "{shadow} beside {name} glass");
            assert!(
                (1.0..most_rim).contains(&rim),
                "{rim} in the rim of {name} glass"
            );
            assert!(
                (1.0..most_middle).contains(&middle),
                "{middle} in {name} glass"
            );
        }
    }

    /// The driver of another card may refuse what this one takes. The window has to be whole then, and
    /// what stands on the glass has to be readable.
    #[test]
    fn a_card_that_refuses_the_glass_shows_plain_surfaces() {
        let Some(gpu) = Gpu::test_headless().map(Arc::new) else {
            return;
        };
        let pass = Rc::new(RefCell::new(GlassPass::default()));
        let state = || State {
            stage: Stage::new(),
            glass: Glass::regular(Color::BLACK, Color::WHITE),
        };
        let app = App::new(AppSpec::new("refused", SIZE, state, view))
            .compositor(Counting(Rc::clone(&pass)));
        let config = HeadlessStepperConfig::default().scale(1.0).dark(false);
        let mut stepper = app
            .headless_stepper_with_gpu(Arc::clone(&gpu), config)
            .unwrap();
        stepper.step_frame().unwrap();
        pass.borrow_mut().painter.refuse(&gpu.device);
        assert!(pass.borrow().animating(), "no frame would follow");
        for _ in 0..3 {
            stepper.step_frame().unwrap();
        }
        assert!(!pass.borrow().animating());
        let picture = stepper.read_rgba_buffer().unwrap();
        let pixels = picture.bytes.as_chunks::<4>().0;
        let at = |x: usize, y: usize| pixels[y * picture.width as usize + x];
        assert_eq!(at(10, 10), [255; 4], "the page is gone");
        assert!(at(240, 80)[0] < 60, "no surface: {:?}", at(240, 80));
    }
}
