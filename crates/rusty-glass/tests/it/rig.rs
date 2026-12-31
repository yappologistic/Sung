//! A window without a window: a small application of glass, driven by pointer and keys, and read
//! back as pixels.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use rune::compose::{CacheTrim, Compositor, Frame};
use rune::render::{EffectPhase, Gpu};
use rune::tooling::{HeadlessStepper, HeadlessStepperConfig};
use rune::{App, AppSpec, Color, Cx, El, TextEdit, wgpu};
use rusty_glass::{Env, Glass, GlassPass, Stage};

/// Numbers that look random and are the same in every run.
pub(crate) struct Dice(u32);

impl Dice {
    pub(crate) fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) | 1)
    }

    /// 0 to 1.
    pub(crate) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f32::from(u16::try_from(self.0 >> 16).unwrap()) / 65535.0
    }

    pub(crate) fn colour(&mut self) -> Color {
        let [r, g, b] = [self.next(), self.next(), self.next()].map(linear);
        Color { r, g, b, a: 1.0 }
    }
}

fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// A grey by its sRGB value from 0 to 1.
pub(crate) fn grey(encoded: f32) -> Color {
    let v = linear(encoded);
    Color {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

fn luminance(c: Color) -> f32 {
    c.r * 0.2126 + c.g * 0.7152 + c.b * 0.0722
}

/// Contrast as WCAG 2.2 defines it.
pub(crate) fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The window's state. The view is a function, so that every test can bring its own.
pub(crate) struct State {
    pub(crate) glass: Stage,
    pub(crate) view: fn(&State) -> El,
    pub(crate) out: bool,
    pub(crate) page: usize,
    pub(crate) round: usize,
    pub(crate) quiet: Glass,
    pub(crate) env: Option<Env>,
    /// What was typed.
    pub(crate) words: TextEdit,
    /// Names of what was pressed.
    pub(crate) log: Vec<String>,
    pub(crate) views: Cell<usize>,
}

impl State {
    pub(crate) fn piece_ink() -> Color {
        grey(0.09)
    }
}

impl Default for State {
    fn default() -> Self {
        Self {
            glass: Stage::new(),
            view: |_| rune::el(),
            out: false,
            page: 0,
            round: 0,
            quiet: Glass::regular(grey(0.97), State::piece_ink()),
            env: None,
            words: TextEdit::default(),
            log: Vec::new(),
            views: Cell::new(0),
        }
    }
}

pub(crate) fn view(state: &State, cx: &mut Cx<State>) -> El {
    state.views.set(state.views.get() + 1);
    let env = state
        .env
        .unwrap_or_else(|| Env::of(cx, Color::srgb(0x00ff_0000)));
    state.glass.set_env(env);
    (state.view)(state)
}

/// Passes everything on to the glass, and can be reached from a test.
#[derive(Default)]
struct Shared {
    pass: Rc<RefCell<GlassPass>>,
    /// How often the window was copied so far, so that glass could show it.
    copies: Rc<Cell<usize>>,
}

impl Compositor<State> for Shared {
    fn render(&mut self, frame: &mut Frame<'_, State>) {
        let clear = frame.rt.clear_color();
        let (device, queue) = (frame.device, frame.queue);
        frame.prepare_ui();
        let stage = frame.rt.state.glass.clone();
        let mut pass = self.pass.borrow_mut();
        pass.begin(&stage, frame);
        frame
            .ui
            .draw_with_backdrop(frame.encoder, frame.target, clear, &mut |phase, site| {
                let copied = matches!(phase, EffectPhase::Backdrop(_));
                self.copies.set(self.copies.get() + usize::from(copied));
                pass.hook(device, queue, phase, site);
            });
    }

    fn animating(&self) -> bool {
        self.pass.borrow().animating()
    }

    fn release_gpu(&mut self) {
        self.pass.borrow_mut().release_gpu();
    }

    fn trim_caches(&mut self, trim: CacheTrim) -> bool {
        self.pass.borrow_mut().trim_caches(trim)
    }
}

pub(crate) struct Rig {
    pub(crate) stepper: HeadlessStepper<State>,
    pub(crate) pass: Rc<RefCell<GlassPass>>,
    pub(crate) copies: Rc<Cell<usize>>,
    pub(crate) scale: f32,
}

thread_local! {
    /// The device of all windows of one test, and the glass of those that were closed. To make a
    /// device and build its pipelines costs more than most of what is drawn. A pass that waits here
    /// was told to drop all but its pipelines, so nothing of a window goes on into the next one.
    static DEVICE: OnceCell<Option<Arc<Gpu>>> = const { OnceCell::new() };
    static CLOSED: RefCell<Vec<GlassPass>> = const { RefCell::new(Vec::new()) };
}

/// `None` where there is no GPU.
pub(crate) fn device() -> Option<Arc<Gpu>> {
    DEVICE.with(|device| {
        device
            .get_or_init(|| Gpu::test_headless().map(Arc::new))
            .clone()
    })
}

/// Waits for the card, as a window does. A driver without a card is a part of this program, and must not
/// be drawing any more when the test ends.
fn finish() {
    // Where the device is gone, the next frame says so.
    let _ = device().map(|gpu| gpu.device.poll(wgpu::PollType::wait_indefinitely()));
}

impl Rig {
    /// `None` where there is no GPU.
    pub(crate) fn new(
        size: (f32, f32),
        scale: f32,
        setup: impl FnOnce(&mut State),
    ) -> Option<Self> {
        let gpu = device()?;
        let kept = CLOSED.with(|closed| closed.borrow_mut().pop());
        let shared = Shared {
            pass: Rc::new(RefCell::new(kept.unwrap_or_default())),
            ..Shared::default()
        };
        let (pass, copies) = (Rc::clone(&shared.pass), Rc::clone(&shared.copies));
        let spec = AppSpec {
            ..AppSpec::new("rig", size, State::default, view)
        };
        let config = HeadlessStepperConfig::default()
            .scale(scale)
            .dark(false)
            .gpu_timestamps(false);
        let app = App::new(spec).compositor(shared);
        let mut stepper = app.headless_stepper_with_gpu(gpu, config).unwrap();
        stepper.update(|state, _| setup(state));
        let mut rig = Self {
            stepper,
            pass,
            copies,
            scale,
        };
        rig.frames(3);
        Some(rig)
    }

    pub(crate) fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.stepper.step_frame().unwrap();
            finish();
        }
    }

    pub(crate) fn moving(&self) -> bool {
        self.pass.borrow().animating()
    }

    /// Steps until nothing moves. Returns after how many frames.
    pub(crate) fn settle(&mut self) -> usize {
        for count in 0..400 {
            self.frames(1);
            if !self.moving() {
                return count;
            }
        }
        panic!("it never comes to rest");
    }

    /// Goes to where everything rests without a picture of the way, for a test of what stands
    /// there. That the way itself ends there is what `settle` and the histories hold.
    pub(crate) fn arrive(&mut self) {
        // The first runs the view and lays out, the second shows it, and more come only where the
        // glass waits for an answer from the card.
        self.frames(1);
        self.stepper.state().glass.settle();
        self.settle();
    }

    pub(crate) fn place(&self, key: &str) -> (f32, f32) {
        self.stepper.runtime().find(key).unwrap()
    }

    pub(crate) fn press(&mut self, key: &str) {
        let (x, y) = self.place(key);
        let runtime = self.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
    }

    pub(crate) fn release(&mut self, key: &str) {
        let (x, y) = self.place(key);
        self.stepper.runtime_mut().pointer_up(x, y);
    }

    pub(crate) fn click(&mut self, key: &str) {
        self.press(key);
        self.frames(1);
        self.release(key);
    }

    /// Lets the device drop what finished frames held. A window does so whenever it presents, and
    /// the headless runner only when it is read: without this even an empty window grows.
    pub(crate) fn collect(&mut self) {
        self.stepper.read_rgba_buffer().unwrap();
    }

    pub(crate) fn picture(&mut self) -> Picture {
        let frame = self.stepper.read_rgba_buffer().unwrap();
        let (width, height) = (frame.width as usize, frame.height as usize);
        Picture::new(width, height, frame.bytes, self.scale)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let mut pass = self.pass.take();
        pass.trim_caches(CacheTrim::Rest { all: true });
        CLOSED.with(|closed| closed.borrow_mut().push(pass));
    }
}

/// Whether two pixels are at most `most` levels apart in every channel.
pub(crate) fn near(a: [u8; 3], b: [u8; 3], most: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= most)
}

/// Pixels, addressed in points.
#[derive(Clone, PartialEq)]
pub(crate) struct Picture {
    pub(crate) width: usize,
    pub(crate) height: usize,
    bytes: Vec<u8>,
    pub(crate) scale: f32,
}

impl Picture {
    pub(crate) fn new(width: usize, height: usize, bytes: Vec<u8>, scale: f32) -> Self {
        Self {
            width,
            height,
            bytes,
            scale,
        }
    }

    pub(crate) fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let at = (y * self.width + x) * 4;
        [self.bytes[at], self.bytes[at + 1], self.bytes[at + 2]]
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "points inside a small picture"
    )]
    pub(crate) fn at(&self, x: f32, y: f32) -> [u8; 3] {
        self.pixel((x * self.scale) as usize, (y * self.scale) as usize)
    }

    pub(crate) fn colour(&self, x: f32, y: f32) -> Color {
        let linear = self.at(x, y).map(|v| linear(f32::from(v) / 255.0));
        Color {
            r: linear[0],
            g: linear[1],
            b: linear[2],
            a: 1.0,
        }
    }

    /// Mean of the three channels, 0 to 255.
    pub(crate) fn level(&self, x: f32, y: f32) -> f32 {
        self.at(x, y).map(f32::from).iter().sum::<f32>() / 3.0
    }

    /// Centre in points of all pixels that `wanted` picks, and how many there are.
    #[expect(clippy::cast_precision_loss, reason = "a few thousand pixels")]
    pub(crate) fn centre(&self, wanted: impl Fn([u8; 3]) -> bool) -> ([f32; 2], usize) {
        let (mut sum, mut count) = ([0.0_f64; 2], 0_usize);
        for y in 0..self.height {
            for x in 0..self.width {
                if wanted(self.pixel(x, y)) {
                    sum[0] += x as f64 + 0.5;
                    sum[1] += y as f64 + 0.5;
                    count += 1;
                }
            }
        }
        #[expect(clippy::cast_possible_truncation, reason = "a mean of small numbers")]
        let mean = sum.map(|v| (v / count.max(1) as f64) as f32 / self.scale);
        (mean, count)
    }
}
