//! The example app `notes`, used as a person uses it, beside a model of what it should show.

use rune::{Key, KeyEvent, Mods, WheelEvent};

use crate::history::{Bare, FRAME, below};
use crate::rig::Dice;

#[path = "../../examples/notes/main.rs"]
#[expect(dead_code, reason = "a program has a start of its own")]
mod app;

use app::Notebook;

const WIDE: (f32, f32) = (1200.0, 800.0);
/// Enough for every control several times, and for a list that scrolls.
const STEPS: usize = 120;

fn open(size: (f32, f32)) -> Bare<Notebook> {
    // What is tested here does not move, and without motion every step takes a few frames.
    let mut rig = Bare::sized(size, Notebook::default(), app::view, app::stage);
    rig.runtime.set_system_reduced_motion(true);
    rig.rest();
    rig
}

/// What stands on a card, where, and whether it is the open one.
struct Card {
    title: String,
    rect: [f32; 4],
    open: bool,
}

fn cards(rig: &Bare<Notebook>) -> Vec<Card> {
    let all = rig.runtime.elements();
    // Whatever draws it, there is a line around the card.
    let lined = |rect| {
        all.iter()
            .any(|el| el.rect.map(f32::to_bits) == rect && el.border_color.is_some())
    };
    let is_card = |key: &str| key.starts_with("note ");
    all.iter()
        .filter(|el| el.role == "button" && !el.exiting)
        .filter(|el| el.key.as_deref().is_some_and(is_card))
        .map(|el| Card {
            title: el.accessible_name.clone().unwrap_or_default(),
            rect: el.rect,
            open: lined(el.rect.map(f32::to_bits)),
        })
        .collect()
}

/// The words in a field, if it is there.
fn field(rig: &Bare<Notebook>, name: &str) -> Option<String> {
    let mut all = rig.runtime.elements().into_iter();
    all.find(|el| el.accessible_name.as_deref() == Some(name) && el.role == "textbox")
        .map(|el| el.text.unwrap_or_default())
}

fn there(rig: &Bare<Notebook>, role: &str, name: &str) -> bool {
    rig.runtime.find_by_role(role, name).is_ok()
}

fn click_at(rig: &mut Bare<Notebook>, [x, y, w, h]: [f32; 4]) {
    let (x, y) = (x + w * 0.5, y + h * 0.5);
    rig.runtime.pointer_move(x, y);
    rig.runtime.pointer_down(x, y);
    rig.frame(FRAME);
    rig.runtime.pointer_up(x, y);
    rig.rest();
}

fn click(rig: &mut Bare<Notebook>, role: &str, name: &str) {
    let found = rig.runtime.find_by_role(role, name);
    let rect = found.unwrap_or_else(|_| panic!("no {role} {name}")).rect;
    click_at(rig, rect);
}

fn write(rig: &mut Bare<Notebook>, words: &str) {
    for letter in words.chars() {
        rig.key(Key::Text(letter.to_string()));
        rig.frame(FRAME);
    }
    rig.rest();
}

#[derive(Clone)]
struct Note {
    title: String,
    pinned: bool,
    archived: bool,
}

/// What the app should be, in as few words as possible.
struct Model {
    notes: Vec<Note>,
    open: usize,
    shown: usize,
    told: Option<usize>,
}

impl Model {
    fn new() -> Self {
        let titles = [
            "Weekend in the dunes",
            "Colours for the kitchen",
            "Poster for the summer party",
            "Groceries",
            "Books to give back",
        ];
        let note = |(index, title): (usize, &str)| Note {
            title: title.to_owned(),
            pinned: index == 0,
            archived: false,
        };
        Self {
            notes: titles.into_iter().enumerate().map(note).collect(),
            open: 0,
            shown: 0,
            told: None,
        }
    }

    fn listed(&self) -> Vec<usize> {
        let shows = |note: &Note| match self.shown {
            0 => !note.archived,
            1 => note.pinned && !note.archived,
            _ => note.archived,
        };
        (0..self.notes.len())
            .filter(|&n| shows(&self.notes[n]))
            .collect()
    }

    /// Writes a note that nobody has put away yet, and opens it.
    fn add(&mut self, note: Note) {
        let archived = false;
        self.notes.push(Note { archived, ..note });
        self.open = self.notes.len() - 1;
        self.shown = 0;
    }

    fn holds(&self, rig: &Bare<Notebook>, after: &str) {
        let cards = cards(rig);
        let found: Vec<_> = cards
            .iter()
            .map(|card| (card.title.as_str(), card.open))
            .collect();
        let listed = self.listed().into_iter();
        let wanted: Vec<_> = listed
            .map(|n| (self.notes[n].title.as_str(), n == self.open))
            .collect();
        assert_eq!(found, wanted, "the list after {after}");
        let title = field(rig, "Title");
        let open = &self.notes[self.open];
        assert_eq!(
            title.as_deref(),
            Some(&*open.title),
            "the note after {after}"
        );
        let told = there(rig, "button", "Undo");
        assert_eq!(told, self.told.is_some(), "the message after {after}");
    }
}

/// Every control of the main window in any order, and after each step what is listed, what is open
/// and what is told are what they should be.
#[test]
fn notes_does_what_a_person_expects_in_any_order() {
    let mut dice = Dice::new(5);
    let mut rig = open(WIDE);
    let mut model = Model::new();
    model.holds(&rig, "the start");
    for step in 0..STEPS {
        let before = model.notes.len();
        let after = match below(&mut dice, 9) {
            0 => {
                click(&mut rig, "button", "New note");
                // The person sees it chosen in the list, and writes without a click.
                write(&mut rig, "Tea");
                let title = "Tea".to_owned();
                model.add(Note {
                    title,
                    pinned: false,
                    archived: false,
                });
                "a new note"
            }
            1 => {
                click(&mut rig, "button", "More");
                click(&mut rig, "menuitem", "Duplicate");
                model.add(model.notes[model.open].clone());
                "a duplicate"
            }
            2 => {
                click(&mut rig, "button", "Pin");
                let note = &mut model.notes[model.open];
                note.pinned = !note.pinned;
                "a pin"
            }
            3 | 4 => {
                // A choice has the same name, and is no button.
                click(&mut rig, "button", "Archive");
                let note = &mut model.notes[model.open];
                note.archived = !note.archived;
                model.told = note.archived.then_some(model.open);
                "the archive"
            }
            5 if model.told.is_some() => {
                click(&mut rig, "button", "Undo");
                if let Some(last) = model.told.take() {
                    model.notes[last].archived = false;
                }
                "an undo"
            }
            6 => {
                model.shown = below(&mut dice, 3);
                click(&mut rig, "radio", ["All", "Pinned", "Archive"][model.shown]);
                "a choice"
            }
            _ => {
                let listed = model.listed();
                // One that no glass lies over.
                let cards = cards(&rig);
                let near = |at: &usize| (90.0..600.0).contains(&cards[*at].rect[1]);
                let near: Vec<usize> = (0..cards.len()).filter(near).collect();
                if near.is_empty() {
                    continue;
                }
                let at = near[below(&mut dice, near.len())];
                click_at(&mut rig, cards[at].rect);
                model.open = listed[at];
                "a card"
            }
        };
        model.holds(&rig, &format!("{after}, step {step}"));
        if model.notes.len() > before {
            // It can be seen in the list, between the head and the glass at the foot.
            let cards = cards(&rig);
            let [_, y, _, h] = cards.iter().find(|card| card.open).unwrap().rect;
            assert!(
                y >= 76.0 && y + h <= 720.0,
                "{y} to {} after {after}",
                y + h
            );
        }
    }
}

/// Each note is a page of its own, however far the one before it was scrolled.
#[test]
fn notes_opens_each_note_at_its_head() {
    let mut rig = open((WIDE.0, 480.0));
    let head = |rig: &Bare<Notebook>| {
        let title = rig.runtime.find_by_role("textbox", "Title");
        title.unwrap().rect[1]
    };
    let second = |rig: &mut Bare<Notebook>| {
        let rect = cards(rig)[1].rect;
        click_at(rig, rect);
        head(rig)
    };
    let fresh = second(&mut rig);
    let first = cards(&rig)[0].rect;
    click_at(&mut rig, first);
    let before = head(&rig);
    rig.runtime.wheel(800.0, 300.0, -300.0);
    rig.rest();
    assert!((before - head(&rig)).abs() > 40.0, "it did not scroll");
    assert!((second(&mut rig) - fresh).abs() < 0.5);
}

/// Whoever uses the keys alone sees where they are, on every stop of the way round, and a dialog
/// gives the keyboard back to where it was opened.
#[test]
fn notes_shows_where_the_keyboard_is() {
    let mut rig = open(WIDE);
    let mut names = Vec::new();
    for stop in 1.. {
        // Beside everything, which takes the ring away.
        click_at(&mut rig, [1192.0, 792.0, 4.0, 4.0]);
        for _ in 0..stop {
            rig.key(Key::Tab);
            rig.frame(FRAME);
        }
        rig.rest();
        let mut all = rig.runtime.elements().into_iter();
        let on = all.find(|el| el.focused).unwrap();
        let name = (on.role, on.accessible_name.unwrap_or_default());
        if names.first() == Some(&name) {
            break;
        }
        let with = rig.paint(0.0, true);
        rig.runtime.pointer_move(1194.0, 794.0);
        rig.runtime.pointer_down(1194.0, 794.0);
        rig.runtime.pointer_up(1194.0, 794.0);
        rig.rest();
        let without = rig.paint(0.0, true);
        let [x, y, w, h] = on.rect;
        let near = |n: usize| {
            let [px, py] = [n % 1200, n / 1200].map(|v| f32::from(u16::try_from(v).unwrap()));
            px > x - 6.0 && px < x + w + 6.0 && py > y - 6.0 && py < y + h + 6.0
        };
        let pixels = with
            .as_chunks::<4>()
            .0
            .iter()
            .zip(without.as_chunks::<4>().0)
            .enumerate();
        let seen = pixels.filter(|(n, (a, b))| near(*n) && a != b).count();
        // A caret is a line as high as the words. A ring is all the way round.
        let least = if on.role == "textbox" { 20 } else { 80 };
        assert!(seen >= least, "{name:?} shows its focus in {seen} pixels");
        names.push(name);
    }
    assert!(names.len() > 10, "{names:?}");

    click(&mut rig, "button", "More");
    click(&mut rig, "menuitem", "Settings");
    rig.key(Key::Escape);
    rig.rest();
    assert_eq!(crate::audit::focused(&rig).as_deref(), Some("More"));
}

/// Whoever needs larger text gets it, and nothing to press is pushed out of a window for it, however
/// narrow that is.
#[test]
fn notes_keeps_its_controls_in_the_window_at_any_text_size() {
    let ways: [&[(&str, &str)]; 4] = [
        &[("button", "Back to the list")],
        &[("button", "More")],
        &[("button", "Archive")],
        &[("button", "More"), ("menuitem", "Settings")],
    ];
    let windows = [(340.0, 1.0), (340.0, 1.6), (412.0, 1.3), (412.0, 2.0)];
    let windows = windows.into_iter().chain([(700.0, 2.0), (1200.0, 1.0)]);
    let mut seen = Vec::new();
    for way in ways {
        let mut rig = open((412.0, 860.0));
        for (role, name) in way {
            click(&mut rig, role, name);
            rig.rest();
        }
        for (width, scale) in windows.clone() {
            rig.runtime.set_viewport((width, 860.0), 1.0);
            rig.runtime.set_system_text_scale(scale);
            rig.rest();
            let room = width / scale;
            for el in rig.runtime.elements() {
                let control = ["button", "radio", "switch", "slider", "menuitem"];
                if !control.contains(&el.role) || el.inert {
                    continue;
                }
                let ([x, _, w, _], about) = (el.rect, el.accessible_name);
                assert!(
                    x > -0.1 && x + w < room + 0.1,
                    "{about:?} from {x} to {} of {room} after {way:?} at {scale}",
                    x + w
                );
                seen.push(el.role);
            }
        }
    }
    for role in ["radio", "switch", "slider", "menuitem"] {
        assert!(seen.contains(&role), "no {role}");
    }
}

/// Glass stands over what scrolls, and whoever turns the wheel there means the page under it.
#[test]
fn notes_scrolls_where_its_glass_stands_as_anywhere() {
    for (role, name, list) in [
        ("radio", "Pinned", true),
        ("button", "New note", true),
        ("button", "Next colour", false),
        ("button", "Pin", false),
    ] {
        let mut rig = open((WIDE.0, 480.0));
        let [x, y, w, h] = rig.runtime.find_by_role(role, name).unwrap().rect;
        let at = |rig: &Bare<Notebook>| {
            let title = rig.runtime.find_by_role("textbox", "Title");
            [cards(rig)[0].rect[1], title.unwrap().rect[1]]
        };
        let (before, count) = (at(&rig), cards(&rig).len());
        let turn = WheelEvent::new(0.0, -80.0).at(x + w * 0.5, y + h * 0.5);
        rig.runtime.wheel_event(turn);
        rig.rest();
        assert_eq!(cards(&rig).len(), count, "{name} was pressed");
        let after = at(&rig);
        let moved = [0, 1].map(|pane| before[pane] - after[pane]);
        let (this, other) = if list { (0, 1) } else { (1, 0) };
        assert!(moved[this] > 50.0, "{name}: {moved:?}");
        assert!(moved[other].abs() < 0.5, "{name}: {moved:?}");
    }
}

/// On a phone the tools leave whoever reads on, and come back to whoever turns round, is at the
/// start again, or is offered to take back what the tools did. They stay where there is room.
#[test]
fn notes_puts_its_tools_away_while_one_reads() {
    let there = |rig: &Bare<Notebook>| {
        let tool = rig.runtime.find_by_role("button", "Next colour");
        tool.is_ok_and(|el| !el.inert)
    };
    let turn = |rig: &mut Bare<Notebook>, by: f32| {
        let event = WheelEvent::new(0.0, by).at(200.0, 200.0);
        rig.runtime.wheel_event(event);
        rig.rest();
    };
    let mut rig = open((412.0, 560.0));
    // How far the wheel goes, down first, and whether the tools are there then.
    for (by, wanted) in [
        (-10.0, true),
        (-10.0, false),
        (-60.0, false),
        (10.0, false),
        (-10.0, false),
        (20.0, true),
        (-1e4, false),
        (-50.0, false),
        (1e4, true),
        (-60.0, false),
    ] {
        turn(&mut rig, by);
        assert_eq!(there(&rig), wanted, "after {by}");
    }
    turn(&mut rig, 30.0);
    click(&mut rig, "button", "Archive");
    rig.rest();
    turn(&mut rig, -60.0);
    assert!(there(&rig), "the message lost its tools");

    let mut rig = open((WIDE.0, 480.0));
    let event = WheelEvent::new(0.0, -200.0).at(900.0, 200.0);
    rig.runtime.wheel_event(event);
    rig.rest();
    assert!(there(&rig), "there is room for them");
}

/// The card that the keyboard is on lies between the head and the glass, on the way down and back
/// up, and the last one comes to rest clear of the soft end.
#[test]
fn notes_scrolls_the_card_with_the_keyboard_clear_of_the_bars() {
    let mut rig = open((WIDE.0, 480.0));
    for back in [false, true] {
        let mut seen = 0;
        for _ in 0..12 {
            rig.runtime.key(KeyEvent {
                key: Key::Tab,
                mods: Mods {
                    shift: back,
                    ..Mods::default()
                },
            });
            rig.rest();
            let all = rig.runtime.elements();
            let on = all.iter().find(|el| el.focused).unwrap();
            if on
                .key
                .as_deref()
                .is_some_and(|key| key.starts_with("note "))
            {
                let [_, y, _, h] = on.rect;
                let (name, end) = (&on.accessible_name, y + h);
                assert!(y >= 76.0 && end <= 360.5, "{name:?} from {y} to {end}");
                seen += 1;
            }
        }
        assert!(seen >= 5, "{seen} cards");
    }
}
