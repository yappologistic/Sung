//! A whole app: a list of notes, the one that is open, and its settings.
//!
//! `cargo run --example notes`
//!
//! It shows who does what. The page, the cards, the text and the dialog are Material's: solid, in
//! the colours of one scheme. Only what floats over them is glass, and there is little of it: the
//! choices and the new note at the foot of the list, and the tools and the menu over a note. A
//! narrow window has one pane in place of two.
//!
//! A picture without a window: `cargo run --example notes -- --snap notes.png --scene light
//! --scale 2`. `--list-scenes` names the scenes, and `phone` is made for `--size 412x860`.

#[path = "../gallery/covers.rs"]
#[expect(dead_code, reason = "painted for the gallery, and only a few are here")]
mod covers;
mod dunes;
mod icons;

use rune::{
    App, AppSpec, Color, Cx, El, Pixels, ScrollPos, ScrollSource, ScrollSpec, Spring, SurfaceFit,
    TextEdit, Tx, col, el, row, text, text_input,
};
use rusty_glass::components::{
    Button, Dialog, Fab, IconButton, Menu, MenuItem, Segments, Size, Slider, Snackbar, Switch,
    Toolbar,
};
use rusty_glass::material3::{Fill, Role, Scheme, Seed, WindowClass, shape, state, type_scale};
use rusty_glass::{Edge, Env, GlassCompositor, Stage, hard_scroll_edge, scroll_edge};

/// What a note can be coloured in.
const COLOURS: [Role; 4] = [
    Role::PrimaryContainer,
    Role::TertiaryContainer,
    Role::SecondaryContainer,
    Role::Surface,
];

#[derive(Clone)]
struct Note {
    title: TextEdit,
    body: TextEdit,
    colour: usize,
    pictures: Vec<Pixels>,
    pinned: bool,
    archived: bool,
}

impl Note {
    fn new(title: &str, body: &str, colour: usize, pictures: Vec<Pixels>) -> Self {
        Self {
            title: TextEdit::new(title),
            body: TextEdit::new(body),
            colour,
            pictures,
            pinned: false,
            archived: false,
        }
    }

    fn fill(&self, scheme: &Scheme) -> Fill {
        let role = COLOURS.get(self.colour % COLOURS.len()).copied();
        scheme.fill(role.unwrap_or(Role::Surface))
    }
}

pub(crate) struct Notebook {
    /// What the glass remembers from one view to the next.
    glass: Stage,
    notes: Vec<Note>,
    /// Which note is open. A narrow window shows the list while there is none.
    open: Option<usize>,
    /// Which notes are listed: all, pinned or archived ones.
    shown: usize,
    /// The note that was archived last, while the message about it is there.
    archived: Option<usize>,
    menu: bool,
    settings: bool,
    /// The note whose tools have left, since one reads on in it, and how far it was scrolled where
    /// one turned round last.
    reading: Option<usize>,
    turned: f32,
    /// The system decides until somebody does.
    dark: Option<bool>,
    strength: f32,
}

impl Default for Notebook {
    fn default() -> Self {
        let paint = |pictures: &[(usize, [u16; 2])]| {
            let pictures = pictures.iter();
            pictures.map(|(n, size)| covers::paint(*n, *size)).collect()
        };
        let sand = dunes::picture(false, [1440, 640]);
        let mut walk = Note::new(
            "Weekend in the dunes",
            "Up before the sun. The path behind the hut climbs through deep sand for an hour, and \
             then the whole valley lies there in layers, each one paler than the one before.\n\n\
             Bring more water next time, and the good thermos.",
            0,
            [vec![sand], paint(&[(0, [768, 512]), (6, [768, 512])])].concat(),
        );
        walk.pinned = true;
        Self {
            glass: Stage::new(),
            notes: vec![
                walk,
                Note::new(
                    "Colours for the kitchen",
                    "Red, yellow and blue, but thin, so that they mix where they meet.",
                    1,
                    paint(&[(4, [1440, 640])]),
                ),
                Note::new(
                    "Poster for the summer party",
                    "Rays from a corner and one hot dot. Ask Ines about the printer.",
                    3,
                    paint(&[(11, [1440, 640])]),
                ),
                Note::new(
                    "Groceries",
                    "Rye bread, lemons, oat milk, a bunch of dill, coffee.",
                    2,
                    Vec::new(),
                ),
                Note::new(
                    "Books to give back",
                    "The one about tides is overdue.",
                    0,
                    Vec::new(),
                ),
            ],
            open: Some(0),
            shown: 0,
            archived: None,
            menu: false,
            settings: false,
            reading: None,
            turned: 0.0,
            dark: None,
            strength: 0.5,
        }
    }
}

impl Notebook {
    fn note(&mut self) -> Option<&mut Note> {
        self.notes.get_mut(self.open?)
    }

    /// Puts `note` at the end of the list and opens it, where the person can write at once.
    fn write(&mut self, note: Note, tx: &mut Tx) {
        let index = self.notes.len();
        self.notes.push(Note {
            archived: false,
            ..note
        });
        self.open = Some(index);
        self.shown = 0;
        tx.scroll_into_view(card_key(index));
        tx.focus(title_key(index), false);
    }

    /// Whether the tools of a note yield. Like Apple's bars they leave when one reads on, and come
    /// back when one turns round or is at the start.
    fn read(&mut self, note: usize, at: ScrollPos, tx: &mut Tx) {
        let away = self.reading == Some(note);
        // What springs back at an end is no turn.
        let down = at.offset[1].clamp(0.0, at.max[1].max(0.0));
        let by_hand = matches!(at.source, ScrollSource::Direct | ScrollSource::Momentum);
        self.turned = if away {
            self.turned.max(down)
        } else {
            self.turned.min(down)
        };
        let far = (down - self.turned).abs() > TURN;
        if away && (far || down <= 0.0) {
            self.reading = None;
        } else if !away && far && by_hand {
            self.reading = Some(note);
        } else {
            tx.live_only();
            return;
        }
        // Rune takes what a scroll changes for a part of it, and would not let it move by itself.
        tx.animated();
        self.turned = down;
    }

    fn archive(&mut self) {
        let open = self.open;
        if let Some(note) = self.note() {
            note.archived = !note.archived;
            self.archived = if note.archived { open } else { None };
        }
    }

    fn undo(&mut self) {
        let last = self.archived.take();
        if let Some(note) = last.and_then(|index| self.notes.get_mut(index)) {
            note.archived = false;
        }
    }
}

/// Where the compositor finds the glass.
pub(crate) fn stage(app: &Notebook) -> &Stage {
    &app.glass
}

pub(crate) fn view(app: &Notebook, cx: &mut Cx<Notebook>) -> El {
    let dark = app.dark.unwrap_or(cx.system_dark());
    let seed = Seed::new(Color::srgb(0x0067_50a4)).system_contrast(cx);
    let scheme = &seed.scheme(dark);
    app.glass.set_env(Env {
        strength: app.strength,
        ..Env::of(cx, scheme.on_surface)
    });

    // Larger text of the system makes everything larger, and the window has fewer points then.
    cx.zoom(cx.system_text_scale());
    let width = cx.window_width();
    let class = WindowClass::of(width);
    let open = app.open.and_then(|index| app.notes.get(index));
    let page = row().w_full().h_full().fill(scheme.surface_container);
    let page = if class.panes() > 1 {
        let list = list(app, scheme, class.pane()).w(class.pane());
        let note = row()
            .key("beside")
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .py(12.0)
            .pr(12.0);
        page.child(list).child(note.children(
            open.map(|open| pane(app, scheme, open, width, false).clip_rounded(shape::EXTRA_LARGE)),
        ))
    } else if let Some(open) = open {
        page.child(pane(app, scheme, open, width, true))
    } else {
        page.child(list(app, scheme, width).w_full())
    };
    el().w_full()
        .h_full()
        .child(page)
        .child(settings(app, scheme, dark))
}

/// Every note has fields and a page of its own. With one name for all of them the next note would
/// begin where the last one was scrolled to, and its words would fade into the new ones.
fn title_key(index: usize) -> String {
    format!("title {index}")
}

fn card_key(index: usize) -> String {
    format!("note {index}")
}

/// Points that one scrolls the other way before the tools believe it.
const TURN: f32 = 16.0;
/// Height of the head over the list, which the cards go under.
const HEAD: f32 = 76.0;
/// Room at its foot: the glass there, 56 points high and 24 above the end, and 40 before it, over
/// which the cards begin to pass away.
const FOOT: f32 = 120.0;
/// The same under a note, whose tools are 64 points high.
const PAGE_FOOT: f32 = 128.0;

/// The list, Material's cards, and the glass at its foot. Its `width` is for the glass.
fn list(app: &Notebook, scheme: &Scheme, width: f32) -> El {
    // Where the two pieces of glass have no room beside each other the button stands above.
    let narrow = width < 340.0;
    let (line, foot) = if narrow {
        (col().items_end(), FOOT + 64.0)
    } else {
        (row().items_center(), FOOT)
    };
    let listed = app
        .notes
        .iter()
        .enumerate()
        .filter(|(_, note)| match app.shown {
            0 => !note.archived,
            1 => note.pinned && !note.archived,
            _ => note.archived,
        });
    let cards: Vec<El> = listed
        .map(|(index, note)| card(scheme, index, note, app.open == Some(index)))
        .collect();
    let nothing = cards.is_empty().then(|| {
        text("Nothing here yet")
            .font(type_scale::BODY_LARGE)
            .color(scheme.on_surface_variant)
            .px(16.0)
    });
    let cards = col()
        .w_full()
        .px(12.0)
        .pt(HEAD + 12.0)
        .pb(foot)
        .gap(12.0)
        .children(cards)
        .children(nothing);

    let mut group = app.glass.group("list");
    let choices = Segments::new(scheme, "shown", "Notes to list", app.shown)
        .item("All")
        .item("Pinned")
        .item("Archive")
        .item_width(84.0)
        .on_choose(&mut group, |app: &mut Notebook, shown, _| app.shown = shown)
        .shrink();
    let new = Fab::new(scheme, "new", &icons::EDIT, "New note")
        .on_press(|app: &mut Notebook, tx: &mut Tx| {
            app.write(Note::new("New note", "", 2, Vec::new()), tx);
        })
        .el(&mut group);
    let both = if narrow {
        [new, choices]
    } else {
        [choices, new]
    };
    let glass = over("list", group.el(line.gap(8.0).children(both)));

    let page = scheme.surface_container;
    el().key("notes")
        .h_full()
        .child(scrolled("list", cards).scroll_margin(foot))
        // Words stand on it, so it is the even one.
        .child(hard_scroll_edge(Edge::Top, page, HEAD))
        .child(scroll_edge(Edge::Bottom, page, foot, 0.0))
        .child(
            text("Notes")
                .font(type_scale::HEADLINE_MEDIUM_EMPHASIZED)
                .color(scheme.on_surface)
                .role("heading")
                .level(1)
                .absolute(28.0, 20.0),
        )
        .child(at_the_foot(glass))
}

/// A card is content, so it is solid, and answers with Material's layers and not with light.
fn card(scheme: &Scheme, index: usize, note: &Note, open: bool) -> El {
    let Fill { color, ink } = note.fill(scheme);
    let words = col()
        .w_full()
        .padding(16.0)
        .gap(4.0)
        .child(
            text(&*note.title.text)
                .font(type_scale::TITLE_MEDIUM_EMPHASIZED)
                .color(ink)
                .truncate(),
        )
        .children((!note.body.text.is_empty()).then(|| {
            text(&*note.body.text)
                .font(type_scale::BODY_MEDIUM)
                .color(ink)
                .wrap()
                .max_lines(2)
        }));
    // Only what is on the card is cut to its corners. The card is not, or its focus ring, which
    // lies outside of it, would be cut off as well.
    let picture = note.pictures.first();
    let mut content = col()
        .w_full()
        .radius(shape::LARGE_INCREASED)
        .clip_rounded(shape::LARGE_INCREASED)
        .children(picture.map(|p| el().w_full().h(96.0).pixels_fit(p, SurfaceFit::Fill)))
        .child(words.key("words"));
    if open {
        // Here it lies over the picture. That of the card would lie under it.
        content = content.border(2.0, scheme.primary);
    }
    col()
        .key(card_key(index))
        .w_full()
        .radius(shape::LARGE_INCREASED)
        .fill(color)
        .hover_fill(state::layer(color, ink, state::HOVER))
        .press_fill(state::layer(color, ink, state::PRESSED))
        .role("button")
        .label(&*note.title.text)
        .a11y_selected(open)
        .focusable(true)
        .press_on_return()
        .focus_ring(2.0, 2.0, scheme.secondary)
        .on_press(move |app: &mut Notebook| app.open = Some(index))
        .child(content)
}

/// The note that is open, with its tools over it. `alone` when there is no list beside it.
fn pane(app: &Notebook, scheme: &Scheme, note: &Note, width: f32, alone: bool) -> El {
    let index = app.open.unwrap_or_default();
    let page = format!("page {index}");
    let mut pictures = note.pictures.iter();
    let head = pictures
        .next()
        .map(|p| el().w_full().h(288.0).pixels_fit(p, SurfaceFit::Fill));
    let room = if head.is_some() { 32.0 } else { 88.0 };
    let others = pictures.map(|p| {
        el().grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .h(248.0)
            .radius(shape::EXTRA_LARGE)
            .pixels_fit(p, SurfaceFit::Fill)
    });
    let title = text_input(&note.title, type_scale::DISPLAY_SMALL_EMPHASIZED)
        .key(title_key(index))
        .label("Title")
        .select_all_on_focus(true)
        .w_full()
        .color(scheme.on_surface)
        .on_edit_opt(|app: &mut Notebook| app.note().map(|note| &mut note.title));
    let body = text_input(&note.body, type_scale::BODY_LARGE)
        .key(format!("body {index}"))
        .label("Note")
        .w_full()
        .color(scheme.on_surface)
        .placeholder("Write something", scheme.on_surface_variant)
        .return_inserts_newline(true)
        .on_edit_opt(|app: &mut Notebook| app.note().map(|note| &mut note.body));
    let words = col()
        .w_full()
        .px(if alone { 24.0 } else { 40.0 })
        .pt(room)
        .pb(PAGE_FOOT)
        .gap(16.0)
        .child(title)
        .child(body)
        .child(row().w_full().pt(8.0).gap(16.0).children(others));

    let mut start = app.glass.group("back");
    let back = IconButton::new(scheme, "back", &icons::BACK, "Back to the list")
        .size(Size::Medium)
        .on_press(|app: &mut Notebook| app.open = None)
        .el(&mut start);
    let back = over(&page, start.el(row().child(back)))
        .key("way back")
        .absolute(12.0, 12.0);
    let words = col().w_full().children(head).child(words.key("words"));
    let mut words = scrolled(&page, words);
    if alone {
        words = words.on_scroll_offset_state(move |app: &mut Notebook, at, tx| {
            app.read(index, at, tx);
        });
    }
    // The message comes out of the tools and needs them.
    let there = !alone || app.reading != Some(index) || app.archived.is_some();
    el().key("note")
        .w_full()
        .h_full()
        .fill(scheme.surface)
        .child(words)
        .child(
            scroll_edge(Edge::Bottom, scheme.surface, PAGE_FOOT, 0.0)
                .opacity(if there { 1.0 } else { 0.0 })
                .opacity_motion(Spring::new(0.3, 0.0)),
        )
        .children(alone.then_some(back))
        .child(
            more(app, scheme, width)
                .key("corner")
                .pin(None, Some(12.0), Some(12.0), None),
        )
        .child(at_the_foot(over(&page, tools(app, scheme, note, there))).key("foot"))
}

/// The button that opens the menu, which is glass because it comes out of glass.
fn more(app: &Notebook, scheme: &Scheme, width: f32) -> El {
    let mut group = app.glass.group("more");
    let button = IconButton::new(scheme, "more", &icons::MORE, "More")
        .size(Size::Medium)
        .on_press(|app: &mut Notebook| app.menu = true);
    let menu = Menu::new(scheme, "note menu", button, app.menu)
        .width((width - 24.0).min(224.0))
        .item(MenuItem::new("Duplicate").icon(&icons::COPY))
        .item(MenuItem::new("Settings").icon(&icons::KNOBS).apart())
        .on_choose(|app: &mut Notebook, line, tx| {
            app.menu = false;
            if line == 1 {
                app.settings = true;
            } else if let Some(note) = app.note().cloned() {
                app.write(note, tx);
            }
        })
        .on_dismiss(|app: &mut Notebook| app.menu = false)
        .el(&mut group);
    group.el(row().child(menu))
}

/// What can be done with the note, and the message that comes out of these tools.
fn tools(app: &Notebook, scheme: &Scheme, note: &Note, there: bool) -> El {
    let mut group = app.glass.group("tools");
    let pin = IconButton::new(scheme, "pin", &icons::PIN_LINE, "Pin")
        .icon_checked(&icons::PIN)
        .checked(note.pinned)
        .on_press(|app: &mut Notebook| {
            if let Some(note) = app.note() {
                note.pinned = !note.pinned;
            }
        });
    let colour = IconButton::new(scheme, "colour", &icons::DROP, "Next colour").on_press(
        |app: &mut Notebook| {
            if let Some(note) = app.note() {
                note.colour = (note.colour + 1) % COLOURS.len();
            }
        },
    );
    let archive = IconButton::new(scheme, "archive", &icons::BOX_LINE, "Archive")
        .icon_checked(&icons::BOX)
        .checked(note.archived)
        .on_press(Notebook::archive);
    let bar = Toolbar::new(scheme, "tools", "Note")
        .shown(there)
        .item(pin)
        .item(colour)
        .item(archive)
        .el(&mut group);
    let told = app.archived.is_some();
    let message = Snackbar::new(scheme, "archived", "Note archived", told)
        .behind("tools")
        .action("Undo", Notebook::undo)
        .dismiss("Dismiss", |app: &mut Notebook| app.archived = None)
        .el(&mut group);
    let column = col().w_full().items_center().gap(8.0);
    group.el(column.child(message).child(bar))
}

/// A dialog asks for attention and is read, so it is solid, over a scrim.
fn settings(app: &Notebook, scheme: &Scheme, dark: bool) -> El {
    let line = |name: &'static str, control: El| {
        let name = text(name)
            .font(type_scale::BODY_LARGE)
            .color(scheme.on_surface)
            .wrap()
            .shrink()
            .min_w(0.0);
        row()
            .w_full()
            .min_h(56.0)
            .items_center()
            .justify_between()
            .gap(16.0)
            .child(name)
            .child(control)
    };
    let theme = Switch::new("dark", "Dark theme", dark)
        .on_press(move |app: &mut Notebook| app.dark = Some(!dark));
    let strength = Slider::new("strength", "How much glass", app.strength)
        .fills()
        .on_change(|app: &mut Notebook, strength, _| app.strength = strength);
    let done = Button::new(scheme, "done", "Done")
        .color(Role::Primary)
        .on_press(|app: &mut Notebook| app.settings = false);
    Dialog::new(scheme, &app.glass, "settings", "Settings", app.settings)
        .child(move |ground| line("Dark theme", theme.on(ground)))
        .child(move |ground| line("Glass", strength.on(ground)))
        .action(done)
        // What opened it went with the menu, so the keyboard goes back to the menu's button.
        .returns_to("more")
        .on_dismiss(|app: &mut Notebook| app.settings = false)
        .el()
}

fn scrolled(key: &str, content: El) -> El {
    let spec = ScrollSpec {
        stick_bottom: false,
    };
    col().key(key).w_full().h_full().scroll(spec).child(content)
}

/// Glass over what scrolls as `key`: whoever turns the wheel there means what is under it.
fn over(key: &str, glass: El) -> El {
    let key = key.to_owned();
    glass.on_wheel(move |_: &mut Notebook, _, tx| {
        tx.forward_wheel_to(key.as_str());
        false
    })
}

/// Glass in the middle of the foot of a pane, 24 points above its end.
fn at_the_foot(glass: El) -> El {
    row()
        .pin(Some(0.0), None, Some(0.0), Some(24.0))
        .px(16.0)
        .justify_center()
        .child(glass)
}

fn main() {
    let _warming = rusty_glass::warm();
    App::new(AppSpec::<Notebook> {
        scenes: &[
            ("light", |app| app.dark = Some(false)),
            ("dark", |app| app.dark = Some(true)),
            ("menu", |app| {
                app.dark = Some(false);
                app.menu = true;
            }),
            ("archived", |app| {
                app.dark = Some(true);
                app.archive();
            }),
            ("settings", |app| {
                app.dark = Some(false);
                app.settings = true;
            }),
            ("settings-dark", |app| {
                app.dark = Some(true);
                app.settings = true;
            }),
            ("phone", |app| {
                app.dark = Some(false);
                app.open = None;
            }),
            ("phone-note", |app| app.dark = Some(false)),
        ],
        ..AppSpec::new("Notes", (1200.0, 800.0), Notebook::default, view)
    })
    .compositor(GlassCompositor::new(stage))
    .run();
}
