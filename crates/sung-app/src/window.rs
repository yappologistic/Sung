//! The window as the toolkit is told about it.

use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use rune::{AppHandle, AppSpec, KeyEvent, PrewarmEffects, Tx, Waker};
use rusty_glass::GlassCompositor;
use sung_assets::{FONT, FONT_FAMILY};
use sung_desktop::Wish;
use sung_theme::metrics;

use crate::lettering::MONO;
use crate::{App, Engine, keeping, keys, mini, placing, view};

/// The window's title.
pub const TITLE: &str = "Sung";

/// The name the desktop knows the program by.
pub const ID: &str = "io.github.yappologistic.sung-next";

/// Wakes the window from another thread. The engine starts before the window does, so it is
/// given this, which does nothing until there is a window to wake.
#[derive(Clone, Default)]
pub struct Bell {
    waker: Arc<OnceLock<Waker>>,
    front: Arc<Mutex<Front>>,
}

/// The window, or what is asked for before there is one: the player answers a little earlier.
enum Front {
    Coming(Vec<Wish>),
    There(AppHandle<App>),
}

impl Default for Front {
    fn default() -> Self {
        Self::Coming(Vec::new())
    }
}

impl std::fmt::Debug for Bell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Bell")
            .field(&self.waker.get().is_some())
            .finish()
    }
}

impl Bell {
    /// Asks the window for a frame.
    pub fn ring(&self) {
        if let Some(waker) = self.waker.get() {
            waker();
        }
    }

    /// The same as the toolkit wants it.
    pub fn waker(&self) -> Waker {
        let bell = self.clone();
        Arc::new(move || bell.ring())
    }

    fn hang(&self, waker: Waker) {
        // A window is set up once. A second time would be the same window's own waker again.
        let _ = self.waker.set(waker);
    }

    /// Does what is asked for outside the window, which may be closed.
    pub(crate) fn wish(&self, wish: Wish) {
        match &mut *self.front.lock() {
            Front::Coming(wishes) => wishes.push(wish),
            Front::There(window) => fulfil(window, wish),
        }
    }

    /// What was asked for until now is done as soon as the window runs.
    fn open(&self, window: AppHandle<App>) {
        let mut front = self.front.lock();
        if let Front::Coming(wishes) = &mut *front {
            wishes.drain(..).for_each(|wish| fulfil(&window, wish));
        }
        *front = Front::There(window);
    }
}

fn fulfil(window: &AppHandle<App>, wish: Wish) {
    match wish {
        Wish::Open(token) => window.update(move |app, _| app.come_back(token)),
        Wish::Quit => window.quit(),
    }
}

/// Opens the window over `engine` and returns when it is closed.
pub fn run(engine: Box<dyn Engine>, bell: Bell) {
    let app = App::new(engine, bell);
    window(app).run();
}

/// The window over a state, not opened yet: for [`run`], and for drawing it without a screen.
pub fn window(mut app: App) -> rune::App<App> {
    // From its first frame on. Later `follow_clear` changes it.
    app.clear = app.is_clear();
    let clear = app.clear;
    let letters = app.begin_lettering();
    #[cfg(target_os = "macos")]
    let keys = Arc::clone(&app.now.settings.desk.keys);
    let last = app.engine.place();
    let (desk, bell) = (app.mini.desk.clone(), app.bell().clone());
    // For every window there is, or the mini player would be a stranger to the desktop.
    rune::set_app_id(ID);
    // The one that the build puts into the program, where Explorer finds it too.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    let window = set_in(spec(), letters)
        .with_state(app)
        .transparent(clear)
        .on_open_url(|app: &mut App, link: &str, tx: &mut Tx| app.visit(link, tx))
        .on_key_capture(crate::rebinding::capture)
        // Closing it may leave the music on. `closed` ends the application where it does not.
        .keep_running()
        .release_gpu_when_closed()
        .on_close_request(keeping::closing)
        .on_close(keeping::closed)
        .on_rest(|app: &mut App, _| app.rested())
        // What a dialog grows and fades with. Made when the first one opens, it holds that frame
        // for 75 ms or more, so it is made on a thread of its own once the window rests.
        .prewarm_effects(PrewarmEffects::ISOLATION | PrewarmEffects::AFFINE)
        .prewarm_shaders(shaders())
        .compositor(GlassCompositor::new(App::glass));
    #[cfg(target_os = "macos")]
    let window = as_on_a_mac(window, &keys);
    let window = placing::placed(window, last);
    desk.hang(window.handle());
    bell.open(window.handle());
    window
}

/// A title bar over the window's content, and not over a part of it.
#[cfg(target_os = "macos")]
pub(crate) const TITLED: rune::Chrome = rune::Chrome {
    full_size_content: false,
    ..rune::Chrome::DEFAULT
};

/// What is made while the window rests, so that no frame waits for it. Windows takes 0.4 s for each
/// of the scenes.
fn shaders() -> Vec<rune::ShaderSpec> {
    let mut shaders = vec![sung_ui::cut_shader(), crate::sweep::shader()];
    if cfg!(windows) {
        shaders.extend(crate::stage::shaders());
    }
    shaders
}

/// With a menu bar, and under a title bar in the window's own colour, which macOS moves the window
/// by.
#[cfg(target_os = "macos")]
fn as_on_a_mac(window: rune::App<App>, keys: &sung_model::Keys) -> rune::App<App> {
    let window = window
        .standard_menus()
        .chrome(TITLED)
        .on_window(|_| sung_native::title::blend());
    let items = crate::bar::items(keys).into_iter();
    items.fold(window, rune::App::menu_item)
}

/// The mini player over a state, for drawing it without a screen.
pub fn mini_window(app: App) -> rune::App<App> {
    let spec = AppSpec {
        view: mini::view,
        on_key: Some(mini::press),
        // The large window's and its own, as they run side by side.
        poll: Some(|app, clock, tx| poll(app, clock, tx) | mini::poll(app, clock, tx)),
        ..spec()
    };
    let mut app = app;
    let spec = set_in(spec, app.begin_lettering());
    app.mini.open = true;
    let size = app.size_mini();
    AppSpec {
        size,
        min_size: Some(size),
        ..spec
    }
    .with_state(app)
    .compositor(GlassCompositor::new(App::mini_glass))
}

/// The description with these fonts from the first frame on. The toolkit wants their names for as long
/// as the program runs, and a program opens such a window once.
fn set_in(spec: AppSpec<App>, families: String) -> AppSpec<App> {
    AppSpec {
        families: (families.leak(), MONO),
        ..spec
    }
}

/// The window's description, for tests that run it without drawing.
pub fn spec() -> AppSpec<App> {
    AppSpec {
        min_size: Some(metrics::WINDOW_MIN),
        setup: Some(|app, waker| app.bell().hang(waker)),
        poll: Some(poll),
        on_key: Some(on_key),
        fonts: &[FONT],
        families: (FONT_FAMILY, MONO),
        ..AppSpec::without_init(TITLE, placing::size(), view::view)
    }
}

fn poll(app: &mut App, clock: f64, tx: &mut Tx) -> bool {
    let changed = app.poll(clock, tx);
    // Other colours come all at once. On their way, each at the speed of what it paints, text
    // and ground would meet in the middle.
    let repainted = app.repainted();
    if changed && !repainted {
        // Rune applies a change that no input in this window caused at once. Here that is every
        // answer of the engine, also the one to a press, so without this no spring would run
        // for play and pause, the lyrics moving on or a message coming up.
        tx.animated();
    }
    changed
}

fn on_key(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    keys::press(app, key, tx)
}
