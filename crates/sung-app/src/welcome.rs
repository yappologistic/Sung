//! The first time: where the music is, how it should look, where to begin. All of it is in
//! Settings too, so every step can be passed over.

use rune::{El, col, el, icon, row};
use sung_assets::{DISC, Glyph, HOME, TUNE};
use sung_language::{mark, tr};
use sung_model::{Command, Setting, Source, StartPage};
use sung_theme::{Theme, metrics, motion, shape, space, type_scale};
use sung_ui::{Button, Look, outline, paragraph, segments};

use crate::App;
use crate::connect::Kind;
use crate::{colour, needs, settings, shelving, sources};

/// One step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Music,
    Looks,
    Start,
}

impl Step {
    /// In English: its page is known by it.
    fn title(self) -> &'static str {
        match self {
            Self::Music => mark!("Where is your music?"),
            Self::Looks => mark!("How should Sung look?"),
            Self::Start => mark!("Where should Sung open?"),
        }
    }

    /// Its sign, and the shape that stands on: each step has another, and one becomes the next.
    fn sign(self) -> (&'static Glyph, [f32; 2]) {
        match self {
            Self::Music => (&DISC, [1.0, 0.0]),
            Self::Looks => (&TUNE, [0.0, 1.0]),
            Self::Start => (&HOME, [0.0, 0.0]),
        }
    }
}

/// The steps there are. Where Sung opens is only a question once there is something of the
/// person's own to open: before that every answer but Home is an empty page.
fn steps(app: &App) -> &'static [Step] {
    if starts(app).len() > 1 {
        &[Step::Music, Step::Looks, Step::Start]
    } else {
        &[Step::Music, Step::Looks]
    }
}

/// The pages Sung can open on, of those that have something. The names are short: four of them
/// stand side by side in the narrowest window.
pub(crate) fn starts(app: &App) -> Vec<(StartPage, &'static str)> {
    let mut all = vec![(StartPage::Home, mark!("Home"))];
    for source in app.sources() {
        match source {
            Source::Local => all.push((StartPage::Files, mark!("Files"))),
            // One that is set up. It has not answered yet when Sung starts.
            Source::Subsonic | Source::Jellyfin => all.push((StartPage::Server, mark!("Server"))),
            _ => {}
        }
    }
    if !app.now.library.liked.is_empty() {
        all.push((StartPage::Liked, mark!("Liked")));
    }
    all
}

impl App {
    /// Whether this is the first time and the steps are to be seen.
    pub(crate) fn is_new(&self) -> bool {
        !self.now.settings.welcomed
    }

    /// Goes on by a step, or back. After the last one it is over.
    fn step(&mut self, by: isize) {
        let last = steps(self).len() - 1;
        match self.welcome.min(last).checked_add_signed(by) {
            Some(at) if at > last => self.end_steps(),
            Some(at) => self.welcome = at,
            None => {}
        }
    }

    fn end_steps(&mut self) {
        // The old library was offered here, and Settings keeps it.
        self.import_later = true;
        self.send(Command::Set(Setting::Welcomed(true)));
    }

    /// Escape goes back a step.
    pub(crate) fn step_back(&mut self) {
        self.step(-1);
    }
}

/// The page over the whole window, for as long as this is the first time.
pub(crate) fn page(app: &App) -> Option<El> {
    if !app.is_new() {
        return None;
    }
    let t = &app.theme();
    let layout = app.layout.get();
    let steps = steps(app);
    let at = app.welcome.min(steps.len() - 1);
    let step = steps.get(at).copied()?;
    let margin = layout.class.margin();
    let wide = (layout.width - 2.0 * margin).min(metrics::SETTINGS_MAX);
    // A low window has room for the question and its answers alone.
    let low = layout.height < LOW;
    let above = if low {
        space::S
    } else {
        (layout.height * ABOVE).round()
    };
    let page = col()
        .key("welcome")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .pt(above)
        .fill(t.surface)
        .role("region")
        .label(tr!("First steps"))
        .children((!low).then(|| col().w(wide).child(sign(t, step))))
        .child(deck(app, step, at, wide))
        .child(foot(t, steps.len(), at).w(wide));
    Some(motion::slide(page, rune::Edge::Leading, app.still()))
}

/// Below this height the page does without its sign.
const LOW: f32 = 640.0;
/// The room over the sign otherwise, as a share of the height.
const ABOVE: f32 = 0.12;

/// The solid shape with the sign of the step on it.
fn sign(t: &Theme, step: Step) -> El {
    let (glyph, form) = step.sign();
    let size = metrics::WELCOME;
    col()
        .size(size, size)
        .center()
        .a11y_hidden()
        .child(outline(size, form, t.primary))
        .child(
            icon(glyph.at(metrics::GLYPH_LARGE), metrics::GLYPH_LARGE)
                .key(step.title())
                .color(t.on_primary)
                .transition(motion::through()),
        )
}

/// The step that is on, beside the others, as the pages of a destination are.
#[expect(clippy::cast_precision_loss, reason = "three steps")]
fn deck(app: &App, step: Step, at: usize, wide: f32) -> El {
    let along = at as f32 * metrics::PAGE_SLIDE;
    let t = &app.theme();
    let (help, body) = match step {
        Step::Music => {
            let kinds = [Kind::Server, Kind::Cider];
            let help = tr!("Songs on the web need no setup. Just search.");
            let help = app.missing.is_empty().then_some(help);
            let old = settings::old_library(app).into_iter();
            let all = old.chain(sources::places(app, &kinds));
            (help, all.collect())
        }
        Step::Looks => (
            None,
            vec![crate::themes::row_of(app, wide), colour::setting(app)],
        ),
        Step::Start => (None, vec![shelving::start(app)]),
    };
    let content = col()
        .w(wide)
        .pt(space::L)
        .pb(space::L)
        .gap(space::L)
        .child(
            paragraph(tr(step.title()), type_scale::HEADLINE_MEDIUM, t.on_surface)
                .role("heading")
                .level(1),
        )
        .children(help.map(|words| paragraph(words, type_scale::BODY_LARGE, t.on_surface_variant)))
        .children((step == Step::Music).then(|| needs::told(app)).flatten())
        .child(segments(
            t,
            body.into_iter().map(|entry| entry.el).collect(),
        ));
    let page = col()
        .key(step.title())
        .absolute(0.0, 0.0)
        .offset(along, 0.0)
        .pixel_snap_offset(false)
        .w_full()
        .h_full()
        .items_center()
        .scroll(rune::ScrollSpec::default())
        .transition(motion::through())
        .child(content);
    let deck = el()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .offset(-along, 0.0)
        .pixel_snap_offset(false)
        .child(page);
    let deck = if app.still() {
        deck
    } else {
        deck.offset_motion(motion::DEFAULT_SPATIAL)
    };
    el().w_full().grow(1.0).min_h(0.0).child(deck)
}

/// The way on and the way back, and between them how far it is.
fn foot(t: &Theme, count: usize, at: usize) -> El {
    let back = if at == 0 {
        Button::new(t, "welcome skip", tr!("Skip"), Look::Text)
            .build()
            .on_press(App::end_steps)
    } else {
        Button::new(t, "welcome back", tr!("Back"), Look::Text)
            .build()
            .on_press(|app: &mut App| app.step(-1))
    };
    let on = if at + 1 == count {
        tr!("Done")
    } else {
        tr!("Next")
    };
    let on = Button::new(t, "welcome on", on, Look::Filled)
        .build()
        .on_press(|app: &mut App| app.step(1));
    let dots = (0..count).map(|i| {
        let here = i == at;
        el().size(if here { 3.0 * space::S } else { space::S }, space::S)
            .radius(shape::full(space::S))
            .frame_motion(motion::FAST_SPATIAL)
            .motion(motion::FAST_EFFECTS)
            .fill(if here { t.primary } else { t.outline_variant })
    });
    row()
        .py(space::L)
        .center_y()
        .child(row().w(0.0).grow(1.0).child(back))
        .child(
            row()
                .gap(space::S)
                .role("status")
                .label(tr!("Step {number} of {count}", number = at + 1, count))
                .children(dots),
        )
        .child(row().w(0.0).grow(1.0).justify_end().child(on))
}
