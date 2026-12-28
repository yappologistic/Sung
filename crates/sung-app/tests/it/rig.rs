//! A window without a window: the whole application, laid out and moving as it would on a
//! screen, clicked and typed at as a person would.

use rune::rune_a11y::Toggled;
use rune::{ElementInfo, Env, Key, KeyEvent, Mods, PhysicalInput, Runtime};
use sung_app::{App, Bell};
use sung_model::{Command, Question, Settings};
use sung_testkit::State;

use crate::fake::Fake;
pub(crate) use crate::scenes::CTRL;
use crate::scenes::{SCENES, Scene, Step, act, named, open};

/// The time between two frames.
pub(crate) const FRAME: f64 = 1.0 / 60.0;

/// The same with Shift.
pub(crate) const CTRL_SHIFT: Mods = Mods {
    shift: true,
    ..CTRL
};

/// What the mini player opens with, besides the M: a Mac minimises the window with Cmd alone.
pub(crate) const MINI_KEYS: Mods = if cfg!(target_os = "macos") {
    CTRL_SHIFT
} else {
    CTRL
};

/// The step of who does not look on the way.
const LONG: f64 = 1.0 / 20.0;

/// The time in which the controls on a page have come or gone.
const GLASS: f64 = 0.2;

/// Where and how a scene is shown.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Screen {
    pub(crate) size: (f32, f32),
    pub(crate) scale: f32,
    pub(crate) dark: bool,
}

impl Screen {
    pub(crate) const fn new(width: f32, height: f32) -> Self {
        Self {
            size: (width, height),
            scale: 1.0,
            dark: false,
        }
    }
}

pub(crate) const WIDE: Screen = Screen::new(1200.0, 800.0);
/// High enough that every row of Settings is in sight.
pub(crate) const TALL: Screen = Screen::new(1200.0, 8000.0);
/// The mini player's own size.
pub(crate) const MINI: (f32, f32) = (440.0, 220.0);
pub(crate) const NARROW: Screen = Screen::new(420.0, 760.0);

pub(crate) struct Rig {
    runtime: Runtime<App>,
    pub(crate) engine: Fake,
    /// Where the pointer holds what was pulled.
    held: (f32, f32),
}

impl Rig {
    /// A window with nothing done in it yet.
    pub(crate) fn new(state: State, screen: Screen) -> Self {
        Self::begin(
            &Scene {
                name: "",
                state,
                set: |_| {},
                steps: &[],
            },
            screen,
        )
    }

    /// A window in which somebody has done what a scene says, at rest.
    pub(crate) fn scene(scene: &Scene, screen: Screen) -> Self {
        let mut rig = Self::begin(scene, screen);
        for step in scene.steps {
            let seconds = act(&mut rig.runtime, *step)
                .unwrap_or_else(|problem| panic!("{}, {screen:?}: {problem}", scene.name));
            rig.rest(seconds);
        }
        rig
    }

    /// The scene with this name.
    pub(crate) fn named(name: &str, screen: Screen) -> Self {
        let scene = SCENES.iter().find(|scene| scene.name == name);
        Self::scene(scene.unwrap(), screen)
    }

    fn begin(scene: &Scene, screen: Screen) -> Self {
        let mut rig = Self::opening(scene, screen);
        rig.rest(0.5);
        rig
    }

    /// The mini player, over somebody who has done nothing else.
    pub(crate) fn mini(state: State, dark: bool) -> Self {
        let mut rig = Self::mini_opening(state, dark);
        rig.wait(0.5);
        rig
    }

    /// The same before its first frame.
    pub(crate) fn mini_opening(state: State, dark: bool) -> Self {
        Self::small(state, dark, |_| {}, MINI)
    }

    /// The mini player with these settings.
    pub(crate) fn mini_with(set: fn(&mut Settings), size: (f32, f32)) -> Self {
        let mut rig = Self::small(State::Playing, false, set, size);
        rig.wait(0.5);
        rig
    }

    fn small(state: State, dark: bool, set: fn(&mut Settings), size: (f32, f32)) -> Self {
        let (app, engine) = open(&Scene {
            name: "",
            state,
            set,
            steps: &[],
        });
        let runtime = sung_app::mini_window(app).headless_runtime(size, Env::new(dark, 1.0));
        Self {
            runtime,
            engine,
            held: (0.0, 0.0),
        }
    }

    /// A window with nothing done in it yet, at a size of the interface that was chosen.
    pub(crate) fn sized(state: State, screen: Screen, percent: u8) -> Self {
        let mut rig = Self::new(state, screen);
        rig.engine.change(|now| {
            let mut settings = (*now.settings).clone();
            settings.apply(sung_model::Setting::InterfaceSize(Some(percent)));
            now.settings = settings.into();
        });
        rig.rest(0.5);
        rig
    }

    /// A window that has yet to draw its first frame.
    pub(crate) fn opening(scene: &Scene, screen: Screen) -> Self {
        let (app, engine) = open(scene);
        Self::around(app, engine, screen)
    }

    /// The same over an engine that somebody has prepared.
    pub(crate) fn over(engine: Fake, screen: Screen) -> Self {
        let app = App::new(Box::new(engine.clone()), Bell::default());
        Self::around(app, engine, screen)
    }

    fn around(app: App, engine: Fake, screen: Screen) -> Self {
        let env = Env::new(screen.dark, screen.scale);
        let mut runtime = sung_app::window(app).headless_runtime(screen.size, env);
        // As in a real window: what nobody asked for is there at once. A test without this sees
        // movements that a person never does.
        runtime.core_mut().enable_motion_needs_cause();
        Self {
            runtime,
            engine,
            held: (0.0, 0.0),
        }
    }

    pub(crate) fn runtime(&mut self) -> &mut Runtime<App> {
        &mut self.runtime
    }

    /// Lets time pass, a frame at a time.
    pub(crate) fn wait(&mut self, seconds: f64) {
        self.pass(seconds, FRAME);
    }

    /// The same in long steps, for whoever only wants to see where things come to rest.
    pub(crate) fn rest(&mut self, seconds: f64) {
        self.pass(seconds, LONG);
    }

    fn pass(&mut self, seconds: f64, step: f64) {
        let mut left = seconds;
        while left > 0.0 {
            self.runtime.frame(step);
            left -= step;
        }
        // Nothing is drawn here, and glass moves when it is.
        if seconds >= GLASS {
            self.runtime.state.glass().settle();
            self.runtime.frame(0.0);
        }
    }

    /// Clicks the first control whose key is `name` or begins with it and a space, and draws
    /// the frame that answers.
    pub(crate) fn click(&mut self, name: &str) {
        let (x, y) = self.place(name);
        self.runtime.pointer_move(x, y);
        self.runtime.pointer_down(x, y);
        self.runtime.pointer_up(x, y);
        self.wait(FRAME);
    }

    /// A click with keys held down.
    pub(crate) fn click_with(&mut self, name: &str, mods: Mods) {
        self.runtime.physical_input(PhysicalInput::Modifiers(mods));
        self.click(name);
        let none = PhysicalInput::Modifiers(Mods::default());
        self.runtime.physical_input(none);
    }

    /// Takes hold of one thing and moves it over another, `down` that one as a share of its height.
    pub(crate) fn pull(&mut self, from: &str, to: &str, down: f32) {
        let mut on = |name: &str, down: f32| {
            let [x, y, w, h] = self.find(name).rect;
            (x + w * 0.4, y + h * down)
        };
        let (at, to) = (on(from, 0.5), on(to, down));
        self.runtime.pointer_move(at.0, at.1);
        self.runtime.pointer_down(at.0, at.1);
        self.wait(FRAME);
        for step in 1..=10_u8 {
            let part = f32::from(step) / 10.0;
            let along = |a: f32, b: f32| a + (b - a) * part;
            self.runtime
                .pointer_move(along(at.0, to.0), along(at.1, to.1));
            self.wait(FRAME);
        }
        self.held = to;
    }

    /// Lets go of what was pulled.
    pub(crate) fn drop(&mut self) {
        self.runtime.pointer_up(self.held.0, self.held.1);
        self.wait(FRAME);
    }

    /// Drags one thing onto another.
    pub(crate) fn drag(&mut self, from: &str, to: &str) {
        self.pull(from, to, 0.5);
        self.drop();
    }

    /// Turns the wheel until a control stands in the middle of what it is in.
    pub(crate) fn reach(&mut self, name: &'static str) {
        act(&mut self.runtime, Step::Reach(name)).unwrap();
        self.wait(0.6);
    }

    /// The middle of a control.
    pub(crate) fn place(&mut self, name: &str) -> (f32, f32) {
        let place = named(&self.runtime, &[name]);
        let (x, y) = place.unwrap_or_else(|| panic!("no {name} among {:?}", self.keys()));
        // A press on what is scrolled away would land on something else, as a person's would.
        let seen = |[left, top, wide, high]: [f32; 4]| {
            (left..=left + wide).contains(&x) && (top..=top + high).contains(&y)
        };
        let all = self.elements();
        assert!(
            all.iter().any(|e| {
                let named = |key: &str| key == name || key.starts_with(&format!("{name} "));
                e.key.as_deref().is_some_and(named) && seen(e.visible)
            }),
            "{name} is out of sight"
        );
        (x, y)
    }

    pub(crate) fn key(&mut self, key: Key) {
        self.chord(key, Mods::default());
    }

    pub(crate) fn ctrl(&mut self, key: Key) {
        self.chord(key, CTRL);
    }

    pub(crate) fn chord(&mut self, key: Key, mods: Mods) {
        self.runtime.key(KeyEvent { key, mods });
        self.wait(FRAME);
    }

    pub(crate) fn typed(&mut self, text: &str) {
        for letter in text.chars() {
            self.key(Key::Text(letter.to_string()));
        }
    }

    /// Everything on screen, without what is on its way out.
    pub(crate) fn elements(&mut self) -> Vec<ElementInfo> {
        let mut elements = self.runtime.elements();
        elements.retain(|element| !element.exiting);
        elements
    }

    pub(crate) fn keys(&mut self) -> Vec<String> {
        let all = self.elements();
        all.into_iter().filter_map(|element| element.key).collect()
    }

    pub(crate) fn find(&mut self, name: &str) -> ElementInfo {
        let mut all = self.elements();
        let at = all
            .iter()
            .position(|element| element.key.as_deref() == Some(name));
        all.swap_remove(at.unwrap_or_else(|| panic!("no {name}")))
    }

    /// Whether a piece of glass is there to be pressed. One that is away is still written.
    pub(crate) fn offers(&mut self, name: &str) -> bool {
        self.has(name) && self.find(name).focusable
    }

    /// Whether a switch, a choice or a line of a menu is told to be the one that holds.
    pub(crate) fn is_on(&mut self, name: &str) -> Option<bool> {
        let tree = self.runtime.accessibility_tree();
        let mut nodes = tree.nodes.iter().map(|(_, node)| node);
        let on = nodes.find(|node| node.author_id() == Some(name))?.toggled();
        on.map(|on| on == Toggled::True)
    }

    /// Whether words on this piece of glass are to be seen.
    pub(crate) fn reads(&mut self, piece: &str) -> bool {
        let inside = |el: &ElementInfo| el.path.split('/').any(|part| part == piece);
        let mut all = self.elements();
        all.retain(|el| el.text.is_some() && inside(el) && el.opacity > 0.01);
        !all.is_empty()
    }

    /// Whether these words are to be read somewhere.
    pub(crate) fn says(&mut self, words: &str) -> bool {
        let mut all = self.elements();
        all.retain(|el| !el.exiting && el.text.as_deref() == Some(words) && el.opacity > 0.01);
        !all.is_empty()
    }

    pub(crate) fn has(&mut self, name: &str) -> bool {
        named(&self.runtime, &[name]).is_some()
    }

    /// Puts the keyboard on a row as a person would: Tab to its list, then down to it.
    pub(crate) fn hold(&mut self, name: &str) {
        let list = name.split(' ').next().unwrap();
        // The menu of the list stands before it.
        let menu = format!("{list} more");
        for _ in 0..80 {
            let at = self.focus().unwrap_or_default();
            if at == name {
                return;
            }
            self.key(if at.starts_with(list) && at != menu {
                Key::Down
            } else {
                Key::Tab
            });
        }
        panic!("the keyboard does not get to {name}");
    }

    /// The control the keyboard is on.
    pub(crate) fn focus(&mut self) -> Option<String> {
        let all = self.elements();
        all.into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key)
    }

    /// What was asked of the engine since the last time, without what loads pages
    /// and the numbers in Settings.
    pub(crate) fn asked(&self) -> Vec<Command> {
        let mut asked = self.engine.asked().clone();
        self.engine.forget();
        asked.retain(|command| {
            !matches!(
                command,
                Command::Open(_)
                    | Command::Close(_)
                    | Command::ExpectSearch
                    | Command::Ask(Question::Storage | Question::Needs)
                    | Command::Unask(Question::Storage | Question::Needs)
            )
        });
        asked
    }
}
