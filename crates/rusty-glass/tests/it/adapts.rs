//! Glass that turns light and dark with the page behind it.

use rune::{Color, El, ScrollSpec};
use rusty_glass::components::{Button, IconButton};
use rusty_glass::material3::{Role, Seed};
use rusty_glass::{Env, Glass};

use crate::components::SIGN;
use crate::rig::{Picture, Rig, State, contrast, grey};

const LIGHT: f32 = 0.97;
const DARK: f32 = 0.12;

/// A page of one grey under a bar whose own glass is dark.
fn bar(state: &State) -> El {
    let page = [grey(1.0), grey(0.0), grey(0.46)][state.page];
    let mut group = state.glass.group("bar");
    let glass = Glass::regular(grey(DARK), grey(0.95));
    let mut piece = group.piece("bar", glass).size(200.0, 56.0).pill();
    if state.out {
        piece = piece.adapts(Glass::regular(grey(LIGHT), grey(0.08)));
    }
    let bar = piece.el();
    rune::el().w_full().h_full().fill(page).child(
        rune::el()
            .absolute(20.0, 20.0)
            .child(group.el(rune::el().child(bar))),
    )
}

fn rig(page: usize) -> Option<Rig> {
    Rig::new((240.0, 100.0), 1.0, |s| {
        s.view = bar;
        s.out = true;
        s.page = page;
        s.env = Some(Env::default());
    })
}

fn ink(rig: &Rig) -> Color {
    let ink = rig.stepper.runtime().state.glass.group("bar").ink("bar");
    ink.unwrap().get()
}

fn dark(c: Color) -> bool {
    c.g < 0.18
}

fn show(rig: &mut Rig, page: usize) {
    rig.stepper.update(|s, _| s.page = page);
}

/// Steps until nothing moves, and counts the frames. The headless runner does not wait for the card
/// as a display does, so each frame is read.
fn settle(rig: &mut Rig) -> usize {
    for count in 0..200 {
        rig.frames(1);
        rig.collect();
        if !rig.moving() {
            return count;
        }
    }
    panic!("it never comes to rest");
}

#[test]
fn it_turns_with_the_page_and_rests() {
    let Some(mut rig) = rig(0) else { return };
    settle(&mut rig);
    assert!(dark(ink(&rig)), "light glass over white");
    for (page, wanted) in [(1, false), (0, true), (1, false)] {
        show(&mut rig, page);
        let frames = settle(&mut rig);
        assert_eq!(dark(ink(&rig)), wanted, "on page {page}");
        assert!(frames < 60, "{frames} frames");
        // A frame that something else asked for is followed by one more, and then by none.
        rig.frames(1);
        rig.collect();
        assert!(settle(&mut rig) <= 1);
    }
}

/// The page changes in every frame after the first change in turn, also in the one in which the last
/// answer comes, after which no other would be drawn.
#[test]
fn a_change_in_the_last_frame_is_not_missed() {
    for later in 0..5 {
        let Some(mut rig) = rig(1) else { return };
        settle(&mut rig);
        rig.stepper.update(|s, _| s.round += 1);
        for _ in 0..=later {
            rig.frames(1);
            rig.collect();
        }
        show(&mut rig, 0);
        settle(&mut rig);
        assert!(dark(ink(&rig)), "it missed a change {later} frames later");
    }
}

#[test]
fn what_stands_on_it_can_be_read_while_it_turns() {
    let Some(mut rig) = rig(0) else { return };
    settle(&mut rig);
    for page in [1, 0] {
        show(&mut rig, page);
        let mut turned = false;
        let before = dark(ink(&rig));
        for frame in 0..60 {
            // The ink is written for the next frame, which shows it with the glass of then.
            let ink = ink(&rig);
            rig.frames(1);
            let ground = rig.picture().colour(120.0, 48.0);
            let found = contrast(ink, ground);
            assert!(found > 4.4, "{found} in frame {frame} on page {page}");
            turned |= dark(ink) != before;
        }
        assert!(turned, "it did not turn on page {page}");
    }
}

/// Black and white are read equally well on this grey. Whatever it wears it keeps.
#[test]
fn near_the_middle_it_stays_as_it_is() {
    for page in [0, 1] {
        let Some(mut rig) = rig(page) else { return };
        settle(&mut rig);
        let before = dark(ink(&rig));
        show(&mut rig, 2);
        settle(&mut rig);
        assert_eq!(dark(ink(&rig)), before, "from page {page}");
    }
}

#[test]
fn a_page_that_flashes_turns_it_twice_in_a_second_at_most() {
    let Some(mut rig) = rig(0) else { return };
    settle(&mut rig);
    let mut turns = 0;
    let mut last = dark(ink(&rig));
    for frame in 0..120_usize {
        show(&mut rig, frame / 6 % 2);
        rig.frames(1);
        rig.collect();
        let now = dark(ink(&rig));
        turns += usize::from(now != last);
        last = now;
    }
    assert!((1..=5).contains(&turns), "{turns} turns in two seconds");
}

#[test]
fn glass_that_does_not_adapt_asks_for_nothing() {
    let Some(mut rig) = rig(0) else { return };
    rig.stepper.update(|s, _| s.out = false);
    settle(&mut rig);
    assert!(!dark(ink(&rig)), "it has its own glass again");
    show(&mut rig, 1);
    rig.frames(1);
    assert!(!rig.moving(), "it waits for something");
}

/// The page changes while the bar is away. It must come back in the glass for the new page: never
/// is there a frame in which it is seen in the old one.
#[test]
fn one_that_was_away_comes_back_in_the_glass_of_the_new_page() {
    fn coming(state: &State) -> El {
        let page = [grey(1.0), grey(0.0)][state.page];
        let mut group = state.glass.group("bar");
        let bar = group
            .piece("bar", Glass::regular(grey(DARK), grey(0.95)))
            .size(200.0, 56.0)
            .pill()
            .adapts(Glass::regular(grey(LIGHT), grey(0.08)))
            .shown(state.out)
            .el();
        let bar = group.el(rune::el().child(bar));
        rune::el()
            .w_full()
            .h_full()
            .fill(page)
            .child(rune::el().absolute(20.0, 20.0).child(bar))
    }
    for (old, new) in [(0, 1), (1, 0)] {
        let Some(mut rig) = Rig::new((240.0, 100.0), 1.0, |s| {
            (s.view, s.out, s.page) = (coming, true, old);
            s.env = Some(Env::default());
        }) else {
            return;
        };
        settle(&mut rig);
        assert_eq!(dark(ink(&rig)), old == 0);
        rig.stepper.update(|s, _| s.out = false);
        settle(&mut rig);
        rig.stepper
            .update(move |s, _| (s.out, s.page) = (true, new));
        // Dark glass darkens a white page and light glass lights a black one, each more than the
        // right one does.
        let mut film = vec![];
        for _ in 0..60 {
            rig.frames(1);
            let level = rig.picture().level(120.0, 48.0);
            film.push(if new == 0 { 255.0 - level } else { level });
        }
        assert!(!rig.moving(), "it still moves after {} frames", film.len());
        let most = film.iter().copied().fold(0.0, f32::max);
        assert!(most <= film[59] + 3.0, "from {old}: {film:?}");
        assert_eq!(dark(ink(&rig)), new == 0);
    }
}

/// The icon and the words of a button turn along with it. They are read from the pixels in every
/// frame, and the view does not run for it.
#[test]
fn a_button_turns_with_all_that_stands_on_it() {
    fn buttons(state: &State) -> El {
        let seed = Seed::new(Color::srgb(0x0067_50a4));
        let (scheme, other) = (seed.scheme(false), seed.scheme(true).fill(Role::Surface));
        let mut group = state.glass.group("top");
        let icon = IconButton::new(&scheme, "icon", &SIGN, "Icon").adapts(other.glass_icon());
        let words = Button::new(&scheme, "words", "MMMM").adapts(other.glass());
        let (icon, words) = (icon.el(&mut group), words.el(&mut group));
        let row = rune::row().gap(12.0).child(icon).child(words);
        rune::el()
            .w_full()
            .h_full()
            .fill([grey(1.0), grey(0.0)][state.page])
            .child(rune::el().absolute(20.0, 20.0).child(group.el(row)))
    }
    /// The most that anything in the box stands out from its corner.
    fn stands_out(picture: &Picture, [x, y, w, h]: [f32; 4]) -> f32 {
        let under = picture.colour(x + 1.0, y + 1.0);
        let mut most = 1.0_f32;
        let steps = |far: f32| (0..32_u8).map(move |step| far * f32::from(step) / 32.0);
        for (dx, dy) in steps(w).flat_map(|dx| steps(h).map(move |dy| (dx, dy))) {
            most = most.max(contrast(picture.colour(x + dx, y + dy), under));
        }
        most
    }
    let Some(mut rig) = Rig::new((240.0, 100.0), 1.0, |s| {
        s.view = buttons;
        s.env = Some(Env::default());
    }) else {
        return;
    };
    settle(&mut rig);
    let words = rig.stepper.runtime().elements().into_iter();
    let words = words.filter(|el| el.text.is_some()).map(|el| el.rect);
    let [x, y, w, h] = words.into_iter().next().unwrap();
    let icon = [32.0, 32.0, 24.0, 24.0];
    let mut last = rig.picture().level(33.0, 33.0);
    for page in [1, 0] {
        show(&mut rig, page);
        rig.frames(1);
        let views = rig.stepper.runtime().state.views.get();
        for frame in 0..60 {
            let picture = rig.picture();
            for (name, place, least) in [("icon", icon, 3.0), ("words", [x, y, w, h], 4.4)] {
                let seen = stands_out(&picture, place);
                assert!(
                    seen >= least,
                    "{name}: {seen} in frame {frame} on page {page}"
                );
            }
            rig.frames(1);
        }
        assert_eq!(rig.stepper.runtime().state.views.get(), views);
        let now = rig.picture().level(33.0, 33.0);
        assert!((now - last).abs() > 100.0, "it did not turn on page {page}");
        last = now;
    }
}

/// Three groups over a page that is white, then black and white again, in stretches of 600 points.
fn over_a_list(state: &State) -> El {
    let page = rune::col().children((0..9).map(|n| {
        let part = rune::el().w_full().h(600.0);
        part.fill(grey([1.0, 0.0][n % 2]))
    }));
    let list = rune::col().key("list").w_full().h_full();
    let mut window = rune::el()
        .w_full()
        .h_full()
        .child(list.scroll(ScrollSpec::default()).child(page));
    for (key, y) in [("bar", 20.0), ("middle", 90.0), ("low", 160.0)] {
        let mut group = state.glass.group(key);
        let glass = Glass::regular(grey(DARK), grey(0.95));
        let piece = group.piece("bar", glass).size(200.0, 56.0).pill();
        let piece = piece.adapts(Glass::regular(grey(LIGHT), grey(0.08)));
        let piece = piece.el();
        let glass = group.el(rune::el().child(piece));
        window = window.child(rune::el().absolute(20.0, y).child(glass));
    }
    window
}

/// Nothing writes the view while a page scrolls. The glass turns with what comes under it all the
/// same: within 8 frames, and
/// once for each stretch.
#[test]
fn it_turns_with_a_page_that_scrolls_and_no_view_is_written() {
    let Some(mut rig) = Rig::new((240.0, 240.0), 1.0, |s| {
        s.view = over_a_list;
        s.env = Some(Env::default());
    }) else {
        return;
    };
    settle(&mut rig);
    assert!(dark(ink(&rig)), "light glass over white");
    let views = rig.stepper.runtime().state.views.get();
    let (mut turns, mut last) = (Vec::new(), true);
    for frame in 0..150 {
        rig.stepper.runtime_mut().wheel(120.0, 230.0, -8.0);
        rig.frames(1);
        rig.collect();
        let now = dark(ink(&rig));
        if now != last {
            turns.push(frame);
        }
        last = now;
    }
    assert_eq!(rig.stepper.runtime().state.views.get(), views);
    // The next stretch begins under the middle of the bar 69 and 144 frames later.
    assert_eq!(turns.len(), 2, "{turns:?}");
    for (turn, under) in turns.iter().zip([69, 144]) {
        assert!((under - 2..under + 8).contains(turn), "{turns:?}");
    }
}
