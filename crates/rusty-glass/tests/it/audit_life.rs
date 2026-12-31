//! Random lives of a window full of components: an app that says anything, a person who does
//! anything, a system that changes its mind. It runs without a graphics card.

use rune::{Color, Cx, Direction, El, Icon, Key, ScrollSpec, TextEdit, TouchPhase};
use rusty_glass::components::{
    Badge, Button, ButtonGroup, Checkbox, Fab, FabMenu, FabSize, Ground, IconButton, Menu,
    MenuItem, NavigationBar, NavigationRail, Progress, RadioGroup, SearchBar, Segments, Size,
    Slider, Snackbar, SplitButton, Switch, Toolbar, Width, tooltip,
};
use rusty_glass::material3::{Role, Scheme, Seed, Style};
use rusty_glass::{Env, Stage};

use crate::history::{Bare, FRAME, SIZE, below, number};
use crate::rig::{Dice, grey};
use crate::soak::soak;

const ROUNDS: usize = 500;

static SIGN: Icon = Icon {
    name: "sign",
    view: 24.0,
    body: r#"<path d="M5 5h14v14H5z"/>"#,
};
static MARK: Icon = Icon {
    name: "mark",
    view: 24.0,
    body: r#"<path d="M12 4l8 16H4z"/>"#,
};

const SIZES: [Size; 5] = [
    Size::ExtraSmall,
    Size::Small,
    Size::Medium,
    Size::Large,
    Size::ExtraLarge,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Buttons,
    Fab,
    Actions,
    Toolbar,
    Bar,
    Rail,
    Segments,
    Menu,
    Snackbar,
    Group,
    Split,
    Search,
    Progress,
    Choices,
}

pub(crate) const KINDS: [Kind; 14] = [
    Kind::Buttons,
    Kind::Fab,
    Kind::Actions,
    Kind::Toolbar,
    Kind::Bar,
    Kind::Rail,
    Kind::Segments,
    Kind::Menu,
    Kind::Snackbar,
    Kind::Group,
    Kind::Split,
    Kind::Search,
    Kind::Progress,
    Kind::Choices,
];

/// Whatever an app can say of a component. Each kind reads what it knows.
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent wishes, as in the crate"
)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    pub(crate) id: usize,
    pub(crate) kind: Kind,
    /// Open, shown or on.
    pub(crate) out: bool,
    pub(crate) there: bool,
    pub(crate) disabled: bool,
    pub(crate) checked: Option<bool>,
    pub(crate) count: usize,
    pub(crate) selected: usize,
    pub(crate) size: usize,
    pub(crate) role: Role,
    pub(crate) long: bool,
    pub(crate) width: Option<f32>,
    pub(crate) value: f32,
    pub(crate) range: Option<[f32; 2]>,
    pub(crate) step: Option<f32>,
}

pub(crate) fn part(dice: &mut Dice, id: usize) -> Part {
    let maybe = |dice: &mut Dice| dice.next() < 0.5;
    Part {
        id,
        kind: KINDS[below(dice, KINDS.len())],
        out: maybe(dice),
        there: dice.next() < 0.8,
        disabled: dice.next() < 0.2,
        checked: maybe(dice).then(|| maybe(dice)),
        count: below(dice, 6),
        selected: below(dice, 6),
        size: below(dice, 5),
        role: Role::ALL[below(dice, 10)],
        long: maybe(dice),
        width: maybe(dice).then(|| number(dice, 300.0)),
        value: number(dice, 1.0),
        range: maybe(dice).then(|| [number(dice, 4.0), number(dice, 9.0)]),
        step: maybe(dice).then(|| number(dice, 1.0)),
    }
}

#[derive(Default)]
pub(crate) struct Window {
    pub(crate) stage: Stage,
    pub(crate) env: Env,
    /// What was typed, for the parts by their ids.
    pub(crate) words: [TextEdit; 4],
    pub(crate) parts: Vec<Part>,
    pub(crate) seed: Option<Seed>,
    pub(crate) dark: bool,
    pub(crate) mirrored: bool,
    /// What lies behind it all: grey without this.
    pub(crate) page: Option<Color>,
    /// What answered: which part, and which of its controls.
    pub(crate) log: Vec<(usize, &'static str, usize)>,
    /// What a slider said, and every value that the app gave to one.
    pub(crate) said: Vec<(usize, f32)>,
    pub(crate) had: Vec<u32>,
}

impl Window {
    fn change(&mut self, dice: &mut Dice) {
        match below(dice, 15) {
            14 => {
                let words = [
                    "",
                    "a",
                    "two words",
                    "more words than there is room for in any field",
                ];
                self.words[below(dice, 4)] = TextEdit::new(words[below(dice, 4)]);
            }
            0 => {
                self.env = Env {
                    reduced_motion: dice.next() < 0.3,
                    reduced_transparency: dice.next() < 0.3,
                    increased_contrast: dice.next() < 0.3,
                    show_borders: dice.next() < 0.3,
                    reduced_bright_effects: dice.next() < 0.3,
                    focused: dice.next() < 0.8,
                    strength: number(dice, 1.0),
                    ring: Color::BLACK,
                };
            }
            1 => {
                let seed = Seed::new(dice.colour()).style(Style::ALL[below(dice, 6)]);
                self.seed = Some(seed.contrast(number(dice, 2.0) - 1.0));
                self.dark = dice.next() < 0.5;
            }
            2 if dice.next() < 0.4 => self.mirrored = !self.mirrored,
            3..=5 if self.parts.len() < 4 => {
                let id = (0..4).find(|id| self.parts.iter().all(|p| p.id != *id));
                let at = below(dice, self.parts.len() + 1);
                self.parts.insert(at, part(dice, id.unwrap()));
            }
            _ if self.parts.is_empty() => {}
            6 if dice.next() < 0.5 => {
                let gone = below(dice, self.parts.len());
                self.parts.remove(gone);
            }
            what => {
                let which = below(dice, self.parts.len());
                let part = &mut self.parts[which];
                let new = self::part(dice, part.id);
                match what {
                    7 => *part = new,
                    8 => part.count = new.count,
                    9 => part.disabled = !part.disabled,
                    10 => part.there = !part.there,
                    11 => part.value = new.value,
                    12 => (part.selected, part.checked) = (new.selected, new.checked),
                    _ => part.out = !part.out,
                }
            }
        }
    }

    /// What was pressed may be gone by the time that is told.
    fn change_part(&mut self, id: usize, change: impl FnOnce(&mut Part)) {
        if let Some(part) = self.parts.iter_mut().find(|p| p.id == id) {
            change(part);
        }
    }
}

fn note(id: usize, what: &'static str) -> impl Fn(&mut Window) + 'static {
    move |state| state.log.push((id, what, 0))
}

fn flip(id: usize, what: &'static str) -> impl Fn(&mut Window) + 'static {
    move |state| {
        state.log.push((id, what, 0));
        state.change_part(id, |part| part.out = !part.out);
    }
}

fn slider(part: &Part) -> Slider {
    let id = part.id;
    let mut slider = Slider::new("level", "Level", part.value).disabled(part.disabled);
    if let Some(width) = part.width {
        slider = slider.width(width);
    }
    if let Some([low, high]) = part.range {
        slider = slider.range(low, high);
    }
    if let Some(step) = part.step {
        slider = slider.step(step);
    }
    if part.long {
        // One that runs would never rest.
        slider = slider.wavy(false);
    }
    slider.on_change(move |state: &mut Window, value, _| {
        state.said.push((id, value));
        state.change_part(id, |part| part.value = value);
    })
}

/// The component, in a group of its own.
pub(crate) fn draw(state: &Window, scheme: &Scheme, part: &Part) -> El {
    let id = part.id;
    let mut group = state.stage.group(&format!("group {id}"));
    let words = |index: usize| match (part.long, index) {
        (true, 1) => "A name that is much too long for its place".to_owned(),
        _ => format!("Item {index}"),
    };
    let icon = |key: &str| {
        let mut button = IconButton::new(scheme, key, &SIGN, format!("Icon {key}"))
            .size(SIZES[part.size])
            .width([Width::Narrow, Width::Uniform, Width::Wide][part.count % 3])
            .color(part.role)
            .disabled(part.disabled);
        if let Some(checked) = part.checked {
            button = button.checked(checked).icon_checked(&MARK);
        }
        if part.selected == 1 {
            button = button.badge(Badge::dot("new"));
        }
        button
    };
    let el = match part.kind {
        Kind::Buttons => {
            let one = icon("one").shown(part.there).on_press(note(id, "one"));
            let mut two = Button::new(scheme, "two", words(1))
                .behind("one")
                .shown(part.out)
                .color(part.role)
                .disabled(part.disabled)
                .on_press(note(id, "two"));
            if part.count > 2 {
                two = two.icon(&MARK).square();
            }
            let (one, two) = (one.el(&mut group), two.el(&mut group));
            rune::row().gap(8.0).child(one).child(two)
        }
        Kind::Fab => {
            let sizes = [FabSize::Baseline, FabSize::Medium, FabSize::Large];
            let mut fab = Fab::new(scheme, "one", &SIGN, words(1))
                .size(sizes[part.size % 3])
                .shown(part.there)
                .color(part.role)
                .on_press(note(id, "one"));
            if part.out {
                fab = fab.extended();
            }
            fab.el(&mut group)
        }
        Kind::Actions => {
            let mut menu = FabMenu::new(scheme, "one", &SIGN, "Create", part.out);
            for index in 0..part.count {
                menu = menu.item(&MARK, words(index));
            }
            menu.on_toggle(flip(id, "one"))
                .on_choose(move |state: &mut Window, index, _| {
                    state.log.push((id, "item", index));
                    state.change_part(id, |part| part.out = false);
                })
                .el(&mut group)
        }
        Kind::Toolbar => {
            let mut bar = Toolbar::new(scheme, "bar", "Bar").shown(part.there);
            if part.count > 3 {
                bar = bar.vertical();
            }
            for index in 0..part.count % 3 {
                bar = bar.item(icon(&format!("tool {index}")).on_press(note(id, "one")));
            }
            if part.count.is_multiple_of(2) {
                let slider = slider(part);
                let switch = Switch::new("grid", "Grid", part.out).disabled(part.disabled);
                let switch = switch.on_press(flip(id, "grid"));
                bar = bar.child(|ground| slider.on(ground));
                bar = bar.child(|ground| switch.on(ground));
            } else {
                let fab = Fab::new(scheme, "add", &SIGN, "Add").on_press(note(id, "add"));
                bar = bar.action(fab, part.out);
            }
            bar.el(&mut group)
        }
        Kind::Bar => {
            let mut bar = NavigationBar::new(scheme, "bar", "Bar", part.selected);
            for index in 0..part.count {
                bar = bar.item(&SIGN, &MARK, words(index));
                if index > 0 {
                    let many = [0, 7, 100][index % 3];
                    bar = bar.badge(Badge::count(many, "new"));
                }
            }
            if let Some(width) = part.width {
                bar = bar.item_width(width / 3.0);
            }
            bar.right_to_left(state.mirrored).on_choose(
                &mut group,
                move |state: &mut Window, index, _| {
                    state.log.push((id, "item", index));
                    state.change_part(id, |part| part.selected = index);
                },
            )
        }
        Kind::Rail => {
            let mut rail = NavigationRail::new(scheme, "bar", "Rail", part.selected);
            for index in 0..part.count {
                rail = rail.item(&SIGN, &MARK, words(index));
                if index > 0 {
                    let many = [0, 7, 100][index % 3];
                    rail = rail.badge(Badge::count(many, "new"));
                }
            }
            rail.on_choose(&mut group, move |state: &mut Window, index, _| {
                state.log.push((id, "item", index));
                state.change_part(id, |part| part.selected = index);
            })
        }
        Kind::Segments => {
            let mut spans = Segments::new(scheme, "bar", "Span", part.selected);
            for index in 0..part.count {
                spans = if index == 0 {
                    spans.icon_item(&SIGN, words(index))
                } else {
                    spans.item(words(index))
                };
            }
            if let Some(width) = part.width {
                spans = spans.item_width(width / 3.0);
            }
            spans.right_to_left(state.mirrored).on_choose(
                &mut group,
                move |state: &mut Window, index, _| {
                    state.log.push((id, "item", index));
                    state.change_part(id, |part| part.selected = index);
                },
            )
        }
        Kind::Menu => {
            let button = icon("one").shown(part.there).on_press(flip(id, "one"));
            let mut menu = Menu::new(scheme, "menu", button, part.out);
            if part.size > 2 {
                menu = menu.above();
            }
            if let Some([_, most]) = part.range {
                menu = menu.max_height(most * 30.0);
            }
            for index in 0..part.count {
                let mut item = MenuItem::new(words(index)).disabled(part.disabled && index == 2);
                item = match index {
                    0 => item.icon(&MARK).hint("F2"),
                    1 => item.apart(),
                    _ => item.checked(part.selected == index),
                };
                menu = menu.item(item);
            }
            if let Some(width) = part.width {
                menu = menu.width(width);
            }
            if part.long {
                menu = menu.at_start();
            }
            menu.on_choose(move |state: &mut Window, index, _| {
                state.log.push((id, "item", index));
                state.change_part(id, |part| part.out = false);
            })
            .on_dismiss(move |state: &mut Window| state.change_part(id, |part| part.out = false))
            .el(&mut group)
        }
        Kind::Group => {
            let mut all = ButtonGroup::new("Together").size(SIZES[part.size]);
            if part.out {
                all = all.connected();
            }
            if part.checked.is_some() {
                all = all.choice();
            }
            let on = |index| part.checked.is_some() && index == part.selected;
            for index in 0..part.count {
                let key = format!("tool {index}");
                all = if index % 2 == 0 {
                    let tool = icon(&key).checked(on(index)).shown(part.there);
                    all.item(tool.on_press(note(id, "one")))
                } else {
                    let words = Button::new(scheme, &key, words(index)).color(part.role);
                    let words = words.checked(on(index));
                    all.button(words.disabled(part.disabled).on_press(note(id, "one")))
                };
            }
            all.el(&mut group)
        }
        Kind::Split => {
            let split = SplitButton::new(scheme, "one", words(1), "More")
                .size(SIZES[part.size])
                .color(part.role)
                .disabled(part.disabled)
                .on_press(note(id, "one"))
                .on_more(flip(id, "one"));
            let mut menu = Menu::new(scheme, "menu", split, part.out);
            for index in 0..part.count {
                menu = menu.item(MenuItem::new(words(index)));
            }
            menu.on_choose(move |state: &mut Window, index, _| {
                state.log.push((id, "item", index));
                state.change_part(id, |part| part.out = false);
            })
            .on_dismiss(move |state: &mut Window| state.change_part(id, |part| part.out = false))
            .el(&mut group)
        }
        Kind::Choices => {
            let mut radios = RadioGroup::new("radios", "Sort by", part.selected);
            for index in 0..part.count {
                radios = radios.item(words(index));
            }
            let radios =
                radios
                    .disabled(part.disabled)
                    .on_choose(move |state: &mut Window, index, _| {
                        state.log.push((id, "item", index));
                        state.change_part(id, |part| part.selected = index);
                    });
            let check = Checkbox::new("check", words(1), part.out)
                .disabled(part.disabled)
                .on_press(flip(id, "check"));
            let piece = group.piece("card", scheme.glass()).shown(part.there);
            let ground = Ground::of(scheme, &piece);
            // Narrower than two are high, so that the words need more than one line.
            let content = rune::col().padding(12.0).w(114.0);
            let content = content.child(radios.on(&ground)).child(check.on(&ground));
            piece.radius(20.0).child(content).el()
        }
        Kind::Search => {
            let which = id % 4;
            let mut bar = SearchBar::new(scheme, "bar", words(1), &state.words[which])
                .on_edit(move |state: &mut Window| &mut state.words[which])
                .on_submit(note(id, "any"));
            if part.out {
                bar = bar.clear("Clear");
            }
            if part.count > 3 {
                bar = bar.leading(icon("back").on_press(note(id, "one")));
            }
            if let Some(width) = part.width {
                bar = bar.width(width);
            }
            bar.el(&mut group)
        }
        Kind::Progress => {
            let piece = group.piece("card", scheme.glass()).radius(16.0);
            let piece = piece.shown(part.there);
            let ground = Ground::of(scheme, &piece);
            let make = [Progress::linear, Progress::circular][part.count % 2];
            // One without a value never rests.
            let mut one = make(&format!("progress {id}"), words(1)).value(part.value);
            if let Some(width) = part.width {
                one = one.size(width);
            }
            let content = rune::row().padding(16.0).child(one.on(&ground));
            piece.child(content).el()
        }
        Kind::Snackbar => {
            let mut bar = Snackbar::new(scheme, "bar", words(1), part.there);
            if let Some(width) = part.width {
                bar = bar.width(width);
            }
            if part.count.is_multiple_of(2) {
                bar = bar.action("Undo", note(id, "one"));
            }
            if part.count > 2 {
                bar = bar.dismiss("Close", move |state: &mut Window| {
                    state.change_part(id, |part| part.there = false);
                });
            }
            bar.el(&mut group)
        }
    };
    group.el(rune::row().child(el))
}

pub(crate) fn view(state: &Window, cx: &mut Cx<Window>) -> El {
    state.stage.set_env(state.env);
    let seed = state.seed.unwrap_or(Seed::new(Color::srgb(0x0067_50a4)));
    let scheme = seed.scheme(state.dark);
    cx.help_look(tooltip(&scheme));
    let parts = state.parts.iter().map(|part| {
        let key = format!("part {}", part.id);
        rune::row()
            .key(key)
            .padding(12.0)
            .child(draw(state, &scheme, part))
    });
    let list = rune::col().w_full().children(parts);
    let list = rune::col()
        .key("list")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(list);
    let page = rune::el()
        .w_full()
        .h_full()
        .fill(state.page.unwrap_or(grey(0.5)))
        .child(list);
    page.dir([Direction::Ltr, Direction::Rtl][usize::from(state.mirrored)])
}

/// One input. The pointer goes to where a control may be.
fn act(rig: &mut Bare<Window>, dice: &mut Dice, clock: f64) {
    let controls: Vec<_> = rig.runtime.elements().into_iter().collect();
    let controls: Vec<_> = controls.iter().filter(|el| el.focusable).collect();
    let runtime = &mut rig.runtime;
    let anywhere = (dice.next() * SIZE.0, dice.next() * SIZE.1);
    let (x, y) = if controls.is_empty() || dice.next() < 0.2 {
        anywhere
    } else {
        let [x, y, w, h] = controls[below(dice, controls.len())].rect;
        (x + w * dice.next(), y + h * dice.next())
    };
    match below(dice, 16) {
        0 | 1 => runtime.pointer_move(x, y),
        2..=4 => {
            runtime.pointer_move(x, y);
            runtime.pointer_down(x, y);
        }
        5 | 6 => runtime.pointer_up(x, y),
        7 => runtime.pointer_leave(),
        8 => runtime.cancel_pointer(),
        9 => {
            let phases = [
                TouchPhase::Started,
                TouchPhase::Moved,
                TouchPhase::Ended,
                TouchPhase::Cancelled,
            ];
            runtime.touch(1, phases[below(dice, 4)], x, y, clock);
        }
        10 => runtime.wheel(x, y, dice.next() * 160.0 - 80.0),
        11 => {
            let (w, h) = SIZE;
            let sizes = [
                SIZE,
                (w, 40.0),
                (30.0, h),
                (1.0, 1.0),
                (0.0, 0.0),
                (w * 2.0, h * 2.0),
            ];
            let scale = [1.0, 1.5, 2.0][below(dice, 3)];
            runtime.set_viewport(sizes[below(dice, sizes.len())], scale);
        }
        12 => rig.let_go_of_space(),
        _ => {
            let keys = [
                Key::Tab,
                Key::Tab,
                Key::Enter,
                Key::Text(" ".to_owned()),
                Key::Left,
                Key::Right,
                Key::Up,
                Key::Down,
                Key::Home,
                Key::End,
                Key::Escape,
                Key::Backspace,
                Key::Text("word".to_owned()),
            ];
            rig.key(keys[below(dice, keys.len())].clone());
        }
    }
}

/// Whether the control that answered was one that may.
fn allowed(state: &Window, (id, what, index): (usize, &str, usize)) -> bool {
    let Some(part) = state.parts.iter().find(|p| p.id == id) else {
        return false;
    };
    match (part.kind, what) {
        (_, "item") => {
            index < part.count && !(part.kind == Kind::Menu && part.disabled && index == 2)
        }
        (Kind::Buttons, "one") | (Kind::Menu, _) => part.there && !part.disabled,
        (Kind::Buttons | Kind::Group | Kind::Split, _) | (Kind::Search, "one") => !part.disabled,
        (Kind::Toolbar, "add") | (Kind::Fab, _) => part.there,
        (Kind::Toolbar, _) => part.there && !part.disabled,
        _ => true,
    }
}

fn live(seed: u32) {
    let mut dice = Dice::new(seed);
    let mut rig = Bare::new(Window::default(), view, |state| &state.stage);
    let mut clock = 0.0;
    for _ in 0..40 {
        rig.runtime.update(|state, _| {
            for _ in 0..3 {
                state.change(&mut dice);
            }
        });
        let mut seen = false;
        while dice.next() < 0.85 {
            let before = rig.runtime.state.parts.clone();
            let heard = rig.runtime.state.log.len();
            let given = before.iter().map(|part| part.value.to_bits());
            rig.runtime.state.had.extend(given);
            rig.runtime.state.said.clear();
            if dice.next() < 0.7 {
                act(&mut rig, &mut dice, clock);
            }
            let times = [FRAME, FRAME, 1.0 / 165.0, 0.0, 5.0];
            let dt = times[below(&mut dice, 5)];
            clock += dt;
            rig.frame(dt);
            let state = &rig.runtime.state;
            for who in &state.log[heard..] {
                let was = Window {
                    parts: before.clone(),
                    ..Window::default()
                };
                assert!(
                    !seen || allowed(&was, *who),
                    "seed {seed}: {who:?} {before:?}"
                );
            }
            for (id, value) in &state.said {
                // A drag that ends early, as when the slider is greyed out, takes the value back to
                // where it was, wherever that is.
                if state.had.contains(&value.to_bits()) {
                    continue;
                }
                let Some(part) = before.iter().find(|p| p.id == *id) else {
                    continue;
                };
                let ends = part.range.unwrap_or([0.0, 1.0]);
                // Ends that are none stand for others.
                let odd = ends.iter().any(|end| !end.is_finite());
                let within = odd || !(*value < ends[0] || *value > ends[1].max(ends[0]));
                assert!(
                    !seen || value.is_finite() && within && !part.disabled,
                    "seed {seed}: {value} {part:?}"
                );
            }
            let told = rig.runtime.state.said.clone();
            let told = told.iter().map(|(_, value)| value.to_bits());
            rig.runtime.state.had.extend(told);
            seen = true;
        }
    }
    rig.runtime.touch(1, TouchPhase::Cancelled, 0.0, 0.0, clock);
    rig.runtime.cancel_pointer();
    rig.runtime.set_viewport(SIZE, 1.0);
    rig.let_go_of_space();
    rig.rest();
    for way in [-1e4, 1e4] {
        rig.runtime.wheel(5.0, 5.0, way);
        rig.runtime.pointer_leave();
        rig.rest();
    }
    if rig.runtime.presented_focus_key().is_none() {
        let old = rig.paint(0.0, true);
        let state = &rig.runtime.state;
        let again = Window {
            env: state.env,
            parts: state.parts.clone(),
            seed: state.seed,
            dark: state.dark,
            mirrored: state.mirrored,
            words: state.words.clone(),
            ..Window::default()
        };
        let mut fresh = Bare::new(again, view, |state| &state.stage);
        fresh.rest();
        let new = fresh.paint(0.0, true);
        let off = old.iter().zip(&new).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(
            off < Some(3),
            "seed {seed}: the past shows by {off:?} in {:?}",
            rig.runtime.state.parts
        );
    }
    rig.runtime.update(|state, _| state.parts.clear());
    rig.frame(FRAME);
    rig.frame(FRAME);
    assert_eq!(rig.runtime.state.stage.held(), (0, 0), "seed {seed}");
}

/// `GLASS_LIVES=1000+5000` while it is built has it run 5,000 others.
#[test]
fn any_life_of_a_window_of_components_ends_like_none() {
    let (first, count) = option_env!("GLASS_LIVES").map_or((1, 8), |v| {
        let (a, b) = v.split_once('+').unwrap();
        (a.parse().unwrap(), b.parse().unwrap())
    });
    let mut bad = 0;
    for seed in first..first + count {
        let done = std::panic::catch_unwind(|| live(seed));
        bad += usize::from(done.is_err());
    }
    assert_eq!(bad, 0);
}

/// Every component comes, opens, answers and goes, under keys nobody saw before.
#[test]
fn soak_components_that_come_and_go_leave_nothing() {
    let mut rig = Bare::new(Window::default(), view, |state| &state.stage);
    let mut dice = Dice::new(1);
    soak(ROUNDS, |round| {
        let mut new = part(&mut dice, round);
        (new.kind, new.out, new.there) = (KINDS[round % KINDS.len()], false, true);
        new.disabled = false;
        rig.runtime.update(|state, _| {
            state.parts = vec![new];
            state.log.clear();
            state.said.clear();
        });
        rig.frame(FRAME);
        rig.runtime.update(|state, _| state.parts[0].out = true);
        for _ in 0..4 {
            rig.frame(FRAME);
        }
        rig.key(Key::Tab);
        rig.key(Key::Enter);
        rig.runtime.pointer_move(40.0, 30.0);
        rig.runtime.pointer_down(40.0, 30.0);
        rig.frame(FRAME);
        rig.runtime.pointer_up(40.0, 30.0);
        rig.frame(FRAME);
        let (groups, pieces) = rig.runtime.state.stage.held();
        assert!(groups <= 2 && pieces <= 16, "{groups} {pieces} in {round}");
    });
    rig.runtime.update(|state, _| state.parts.clear());
    rig.frame(FRAME);
    rig.frame(FRAME);
    assert_eq!(rig.runtime.state.stage.held(), (0, 0));
}
