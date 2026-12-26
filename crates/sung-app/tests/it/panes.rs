//! The panes and the bar make room for one another as one movement, and a window that changes its
//! size moves nothing at all.

use std::sync::Arc;

use rune::{Key, Mods};
use sung_testkit::State;

use crate::rig::{FRAME, Rig, WIDE};
use crate::scenes::Scene;

const PLAIN: Scene = Scene {
    name: "",
    state: State::Playing,
    set: |_| {},
    steps: &[],
};

/// Everything with a key that is not where it belongs, for some frames. A pane that was on its way
/// in may go on, and what is in it goes with it.
fn astray(rig: &mut Rig, frames: usize) -> Vec<String> {
    let mut found = Vec::new();
    for frame in 0..frames {
        let all = rig.elements();
        let pane = all.iter().find(|el| el.key.as_deref() == Some("side"));
        let pane = pane.map(|pane| pane.rect[0]);
        for el in all {
            // The handle of the pane goes with it too, and stands before it.
            if pane.is_some_and(|x| el.rect[0] >= x) || el.path.contains("side place") {
                continue;
            }
            let far = el.rect.iter().zip(el.target).map(|(a, b)| (a - b).abs());
            let far = far.fold(0.0, f32::max);
            if let Some(key) = el.key.filter(|_| far > 0.5) {
                found.push(format!("{key} is {far} away in frame {frame}"));
            }
        }
        rig.wait(FRAME);
    }
    found
}

/// The window gets another size in the frame in which something else has changed as well.
fn resize(rig: &mut Rig, (width, height): (f32, f32)) {
    rig.runtime().set_viewport((width, height), 1.0);
    rig.engine.change(|now| {
        let mut player = (*now.player).clone();
        player.volume *= 0.9;
        now.player = Arc::new(player);
    });
    rig.wait(FRAME);
}

/// The compositor says how large the window is just after it has opened.
#[test]
fn a_window_that_is_resized_moves_nothing() {
    for scale in [1.0, 1.6] {
        let mut screen = WIDE;
        screen.scale = scale;
        let mut rig = Rig::opening(&PLAIN, screen);
        rig.wait(FRAME);
        resize(&mut rig, (1524.0, 976.0));
        assert_eq!(astray(&mut rig, 30), Vec::<String>::new(), "as it opens");
        resize(&mut rig, (1100.0, 700.0));
        assert_eq!(astray(&mut rig, 30), Vec::<String>::new(), "at rest");
        rig.click("bar queue");
        rig.wait(0.05);
        resize(&mut rig, (1524.0, 976.0));
        assert_eq!(astray(&mut rig, 30), Vec::<String>::new(), "on the way");
        resize(&mut rig, (420.0, 700.0));
        assert_eq!(astray(&mut rig, 30), Vec::<String>::new(), "to a phone");
    }
}

fn right([x, _, width, _]: [f32; 4]) -> f32 {
    x + width
}

/// What stands at the end of the bar hangs on it, and the page's shelves end where the page does.
#[test]
fn what_hangs_on_an_edge_goes_with_it() {
    let mut rig = Rig::new(State::Playing, WIDE);
    let hangs = |rig: &mut Rig| {
        let mut far = Vec::new();
        let bar = right(rig.find("player").rect);
        for button in ["bar queue", "bar volume"] {
            far.push(bar - right(rig.find(button).rect));
        }
        far
    };
    let rest = hangs(&mut rig);
    for _ in 0..2 {
        rig.click("bar queue");
        for frame in 0..30 {
            let now = hangs(&mut rig);
            let off = now.iter().zip(&rest).map(|(a, b)| (a - b).abs());
            assert!(
                off.fold(0.0, f32::max) < 2.0,
                "{now:?} in {frame}, {rest:?}"
            );
            let (page, shelf) = (
                rig.find("main").rect,
                rig.find("home New in your library strip").rect,
            );
            assert!(right(shelf) > right(page) - 2.0, "{shelf:?} in {page:?}");
            rig.wait(FRAME);
        }
        rig.wait(0.5);
    }
}

/// So does what stands at the end of a row: the arrow of a shelf, the menu of a song.
#[test]
fn the_end_of_a_row_goes_with_the_edge() {
    for (scene, end) in [
        ("home", "home New in your library all"),
        ("home", "home Pinned all"),
        ("album", "song youtube:song2/more"),
    ] {
        let mut rig = Rig::named(scene, WIDE);
        rig.wait(0.5);
        let hangs = |rig: &mut Rig| right(rig.find("main").rect) - right(rig.find(end).rect);
        let rest = hangs(&mut rig);
        for _ in 0..2 {
            rig.click("bar queue");
            for frame in 0..30 {
                let now = hangs(&mut rig);
                assert!(
                    (now - rest).abs() < 2.0,
                    "{end}: {now} in {frame}, {rest} at rest"
                );
                rig.wait(FRAME);
            }
            rig.wait(0.5);
        }
    }
}

/// The second of two quick presses falls on what the first one has opened.
#[test]
fn a_second_press_at_once_is_not_one_on_what_comes_up() {
    for pause in [0.0, 0.06, 0.12, 0.2] {
        for button in [
            "bar lyrics",
            "home New in your library Album album3",
            "player song",
        ] {
            let mut rig = Rig::new(State::Playing, WIDE);
            rig.asked();
            let (x, y) = rig.place(button);
            for _ in 0..2 {
                rig.runtime().pointer_move(x, y);
                rig.runtime().pointer_down(x, y);
                rig.runtime().pointer_up(x, y);
                rig.wait(FRAME + pause);
            }
            assert_eq!(rig.asked(), Vec::new(), "{button}, again after {pause}");
            rig.wait(1.0);
            // The button of the lyrics is one that is pressed again to close them.
            assert!(!rig.has("side"), "after {pause}");
        }
    }
}

/// But one beside it is, and so is one a moment later.
#[test]
fn a_press_elsewhere_or_later_counts() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("bar lyrics");
    rig.click("bar play");
    assert_eq!(rig.asked(), [sung_model::Command::Toggle]);
    rig.wait(0.5);
    let (x, y) = rig.place("lyric 3");
    rig.runtime().pointer_move(x, y);
    rig.click("lyric 3");
    assert_eq!(rig.asked().len(), 1);
}

/// Presses a place without looking what is there, as the second half of a double click does.
fn press_at(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.runtime().pointer_move(x, y);
    rig.runtime().pointer_down(x, y);
    rig.runtime().pointer_up(x, y);
    rig.wait(FRAME);
}

/// Many people press twice by habit. The first press plays at once, and the second is none: it
/// would play from the beginning again, or go to the line that has come to lie under the pointer.
#[test]
fn what_plays_is_pressed_twice_and_plays_once() {
    let cases = [
        (
            Key::Command('3'),
            "song youtube:song3",
            "song youtube:song5",
        ),
        (Key::Command('3'), "play page", "shuffle page"),
        (Key::Command('y'), "lyric 12", "lyric 9"),
    ];
    for (open, first, other) in cases {
        for pause in [0.0, 0.06, 0.12, 0.2] {
            let mut rig = Rig::new(State::Playing, WIDE);
            rig.ctrl(open.clone());
            rig.wait(1.0);
            let place = rig.place(first);
            rig.asked();
            press_at(&mut rig, place);
            assert_eq!(rig.asked().len(), 1, "{first} waits");
            rig.wait(pause);
            press_at(&mut rig, place);
            assert_eq!(rig.asked(), [], "{first}, again after {pause}");
            // The pointer has gone elsewhere, so that is meant.
            let place = rig.place(other);
            press_at(&mut rig, place);
            assert_eq!(rig.asked().len(), 1, "{other} after {first} and {pause}");
        }
    }
}

/// A second one that comes later is a press of its own, and the keyboard never has to wait.
#[test]
fn what_plays_is_played_again_later_or_by_keys() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.ctrl(Key::Command('3'));
    rig.wait(1.0);
    let place = rig.place("song youtube:song3");
    rig.asked();
    press_at(&mut rig, place);
    rig.wait(0.5);
    press_at(&mut rig, place);
    assert_eq!(rig.asked().len(), 2);
    rig.hold("song youtube:song2");
    rig.asked();
    rig.key(Key::Enter);
    rig.key(Key::Enter);
    assert_eq!(rig.asked().len(), 2);
}

/// The slider is there before and after, so it is there on the way.
#[test]
fn a_part_that_stays_in_the_bar_is_never_gone() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for _ in 0..2 {
        rig.click("bar queue");
        for frame in 0..30 {
            for part in ["bar times", "bar previous", "bar next", "bar volume"] {
                let share = rig.find(part).opacity;
                assert!(share > 0.99, "{part} is at {share} in frame {frame}");
            }
            // And none lies on the one after it.
            let order = [
                "bar previous",
                "bar play",
                "bar next",
                "bar times",
                "bar queue",
            ];
            for two in order.windows(2) {
                let (a, b) = (rig.find(two[0]).rect, rig.find(two[1]).rect);
                assert!(
                    right(a) < b[0] + 1.0,
                    "{two:?} at {a:?} and {b:?} in {frame}"
                );
            }
            rig.wait(FRAME);
        }
        rig.wait(0.5);
    }
}

/// What was played last stands in two rows, each as wide as the page.
#[test]
fn the_tiles_of_home_fill_two_rows() {
    for (width, columns) in [(1200.0, 4), (840.0, 2), (420.0, 2)] {
        let mut rig = Rig::new(State::Playing, crate::rig::Screen::new(width, 800.0));
        let mut tiles = rig.elements();
        tiles.retain(|el| {
            el.key
                .as_deref()
                .is_some_and(|key| key.starts_with("tile "))
        });
        let first = tiles[0].rect;
        let row = tiles
            .iter()
            .filter(|el| (el.rect[1] - first[1]).abs() < 1.0);
        let row: Vec<_> = row.map(|el| el.rect).collect();
        assert_eq!(row.len(), columns, "at {width}");
        let main = rig.find("main").rect;
        let sides = (first[0] - main[0], right(main) - right(row[columns - 1]));
        assert!((sides.0 - sides.1).abs() < 1.0, "{sides:?} at {width}");
        assert!(row.iter().all(|tile| (tile[2] - first[2]).abs() < 0.5));
    }
}

/// A cover that flies is painted over everything. What stands on it is raised above it while the
/// app knows that it flies, so the app may not believe it has landed before it has.
#[test]
fn the_transport_stays_above_the_cover_until_that_has_landed() {
    let large = crate::rig::Screen::new(3840.0, 2160.0);
    for screen in [large, WIDE, crate::rig::NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        let mut presses = vec!["player song"];
        if screen.size.0 < 600.0 {
            presses.extend(["faces/1", "faces/0"]);
        }
        for press in presses {
            rig.click(press);
            let mut flew = 0;
            for frame in 0..90 {
                let all = rig.runtime().elements();
                if all.iter().any(|el| el.flying) {
                    flew += 1;
                    let known = rig.runtime().state.travels();
                    assert!(known, "{press}: it still flies in frame {frame}");
                }
                rig.wait(FRAME);
            }
            assert!(flew > 10, "{press}: nothing flew");
            assert!(!rig.runtime().state.travels(), "{press}: for ever");
        }
    }
}

/// With reduced motion the cover does not fly: it stands there while the page fades in, and at once
/// where the words were. Neither the transport nor the words may be half there with it.
#[test]
fn with_reduced_motion_nothing_is_read_on_the_cover() {
    let mut rig = Rig::new(State::Playing, crate::rig::NARROW);
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        settings.reduce_motion = true;
        now.settings = settings.into();
    });
    rig.wait(0.5);
    for press in ["player song", "faces/1", "faces/0"] {
        rig.click(press);
        for frame in 0..40 {
            let all = rig.runtime().elements();
            let share = |key: &str| {
                let shares = all.iter().filter(|el| el.key.as_deref() == Some(key));
                shares.map(|el| el.opacity).fold(0.0, f32::max)
            };
            let (cover, words) = (share("page cover"), share("face words"));
            assert!(cover.min(words) < 0.01, "{press}: {words} in frame {frame}");
            let whole = share("now playing") > 0.9;
            assert!(whole || !rig.offers("page play"), "{press}: in {frame}");
            rig.wait(FRAME);
        }
        assert_eq!(rig.has("page play"), press != "faces/1");
    }
}

/// Glass takes in what is behind it, which it cannot do within something that fades: Rune would
/// draw that by itself first, and the glass would be missing until it is whole.
#[test]
fn no_glass_of_the_page_is_within_something_that_fades() {
    let mut rig = Rig::new(State::Playing, crate::rig::NARROW);
    for press in ["player song", "faces/1", "faces/0", "faces/2", "faces/0"] {
        rig.click(press);
        for frame in 0..60 {
            let all = rig.elements();
            for key in ["page play", "page previous", "close page", "page faces"] {
                let glass = all.iter().find(|el| el.key.as_deref() == Some(key));
                let share = glass.map_or(1.0, |el| el.opacity.min(el.layer_opacity));
                assert!(share > 0.999, "{press}: {key} is at {share} in {frame}");
            }
            rig.wait(FRAME);
        }
        let shown = rig.has("page play");
        assert_eq!(shown, press == "player song" || press == "faces/0");
    }
}

/// The page comes up while the cover is higher than it, and nothing may cut the cover there.
#[test]
fn the_cover_is_whole_on_its_way_up() {
    for screen in [WIDE, crate::rig::NARROW] {
        let mut rig = Rig::new(State::Playing, screen);
        rig.click("player song");
        let mut above = 0;
        for frame in 0..20 {
            let cover = rig.find("page cover");
            let page = rig.find("now playing").rect[1];
            above += usize::from(cover.rect[1] < page + 60.0);
            let [_, y, _, _] = cover.rect;
            let shown = cover.visible;
            assert!(
                (shown[1] - y).abs() < 1.0,
                "{shown:?} of {:?} in {frame}",
                cover.rect
            );
            rig.wait(FRAME);
        }
        assert!(above > 3, "it is never where it could be cut");
    }
}

/// With its menu open the pointer is not on the row any more.
#[test]
fn the_row_a_menu_is_for_keeps_its_shade() {
    for (scene, row) in [("queue", "queue 3"), ("album", "song")] {
        let mut rig = Rig::named(scene, WIDE);
        let (x, y) = rig.place(row);
        let shades = |rig: &mut Rig| {
            let all = rig.elements();
            let inside = all.into_iter().filter(|el| {
                let [left, top, w, h] = el.rect;
                w > 200.0
                    && h < 70.0
                    && (left..left + w).contains(&x)
                    && (top..top + h).contains(&y)
            });
            inside
                .filter(|el| el.fill.a > 0.03 && el.fill.a < 0.5)
                .count()
        };
        let before = shades(&mut rig);
        rig.runtime().pointer_move(x, y);
        rig.runtime().secondary_down(x, y);
        rig.runtime().secondary_up(x, y);
        rig.runtime().pointer_leave();
        rig.wait(0.6);
        assert_eq!(shades(&mut rig), before + 1, "{scene}");
        rig.key(Key::Escape);
        rig.wait(0.6);
        assert_eq!(shades(&mut rig), before, "{scene}");
    }
}

/// Another place has other panes, and they are there when it is.
#[test]
fn the_panes_of_another_place_do_not_push_it() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("rail Library");
    for frame in 0..20 {
        for pane in ["list", "main"] {
            let el = rig.find(pane);
            assert_eq!(el.rect, el.target, "{pane} in frame {frame}");
        }
        // And both are seen at once.
        let shares = [rig.find("list").opacity, rig.find("deck Library").opacity];
        assert!(
            (shares[0] - shares[1]).abs() < 0.05,
            "{shares:?} in {frame}"
        );
        rig.wait(FRAME);
    }
}

/// The list beside a playlist becomes the page when another pane needs its room. It was there
/// before, so it is there on the way: whole, on a ground without a hole, its name readable.
#[test]
fn a_list_that_becomes_the_page_is_never_gone() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("rail Library");
    rig.wait(1.0);
    let beside = |rig: &mut Rig| rig.keys().iter().any(|key| key == "list");
    assert!(beside(&mut rig), "it is not beside the page to begin with");
    let rest = rig.find("list liked").opacity;
    rig.click("bar queue");
    for frame in 0..40 {
        let all = rig.runtime().elements();
        let one = |key: &str| {
            // The one that leaves has the same name.
            let found = all.iter().filter(|el| el.key.as_deref() == Some(key));
            found
                .max_by(|a, b| a.opacity.total_cmp(&b.opacity))
                .expect(key)
                .clone()
        };
        let row = one("list liked").opacity;
        assert!(row > rest - 0.01, "the list is at {row} in frame {frame}");
        let (ground, side) = (one("main ground").rect, one("side").rect);
        let hole = side[0] - right(ground);
        assert!(hole < 9.0, "a hole of {hole} in frame {frame}");
        let old = all.iter().filter(|el| {
            let key = el.key.as_deref().unwrap_or_default();
            key.starts_with("list set ") && el.opacity > 0.01
        });
        assert_eq!(old.count(), 0, "signs on the tabs in frame {frame}");
        rig.wait(FRAME);
    }
    assert!(!beside(&mut rig), "it has kept its pane");
}

/// On the now playing page too, one of the two texts is gone before the other can be read.
#[test]
fn the_faces_of_the_page_are_not_read_through_each_other() {
    let mut rig = Rig::new(State::Playing, WIDE);
    rig.click("player song");
    rig.wait(1.0);
    rig.click("faces/1");
    let mut between = 0;
    for _ in 0..20 {
        let all = rig.runtime().elements();
        let share = |key: &str| {
            let one = all.iter().find(|el| el.key.as_deref() == Some(key));
            one.map_or(0.0, |el| el.opacity)
        };
        let (old, new) = (share("page face lyrics"), share("page face queue"));
        assert!(old.min(new) < 0.3, "{old} of one and {new} of the other");
        between += usize::from((0.1..0.9).contains(&old) || (0.1..0.9).contains(&new));
        rig.wait(FRAME);
    }
    assert!(between >= 3, "it is a cut");
}

/// The tiles of Home stand in other columns beside a pane. None passes over another on the way:
/// those of one arrangement are gone before those of the other can be seen.
#[test]
fn tiles_that_get_other_columns_do_not_cross() {
    let mut rig = Rig::new(State::Playing, WIDE);
    for (old, new) in [(4, 2), (2, 4)] {
        rig.click("bar queue");
        for frame in 0..20 {
            let all = rig.runtime().elements();
            let share = |columns: i32| {
                let key = format!("jump back in {columns}");
                let one = all.iter().find(|el| el.key.as_ref() == Some(&key));
                one.map_or(0.0, |el| el.opacity)
            };
            let (old, new) = (share(old), share(new));
            assert!(
                old.min(new) < 0.3,
                "{old} of one and {new} of the other in {frame}"
            );
            rig.wait(FRAME);
        }
        rig.wait(0.5);
    }
}

/// A pane that waits for a wider window is not told as open, and is in nobody's way.
#[test]
fn a_pane_without_room_counts_as_closed_until_it_is_back() {
    let shift = Mods {
        ctrl: true,
        shift: true,
        ..Mods::NONE
    };
    for (scene, button, pane, face) in [
        ("queue", "bar queue", "side Queue", "page face queue"),
        ("lyrics", "bar lyrics", "side Lyrics", "page face lyrics"),
    ] {
        for width in [420.0, 700.0, 839.0, 840.0, 1200.0] {
            let at = format!("{scene} at {width}");
            let narrow = |rig: &mut Rig| {
                rig.ctrl(Key::Command(','));
                rig.rest(0.8);
                rig.runtime().set_viewport((width, 800.0), 1.0);
                rig.rest(0.8);
            };
            // The bar has no room for the button at every width.
            let told = |rig: &mut Rig| rig.has(button).then(|| rig.is_on(button));
            let mut rig = Rig::named(scene, WIDE);
            narrow(&mut rig);
            let open = rig.has(pane);
            assert_eq!(open, width >= 840.0, "{at}");
            assert!(told(&mut rig).is_none_or(|on| on == Some(open)), "{at}");

            // The first Escape does something that is seen.
            assert!(rig.offers("back"), "{at}");
            rig.key(Key::Escape);
            rig.rest(0.8);
            assert!(!rig.has(pane), "{at}");
            assert_eq!(rig.offers("back"), open, "{at}");

            // Asked for by name, it is shown.
            let mut rig = Rig::named(scene, WIDE);
            narrow(&mut rig);
            rig.chord(Key::Command('p'), shift);
            rig.rest(0.5);
            rig.typed(scene);
            rig.rest(0.2);
            rig.key(Key::Enter);
            rig.rest(0.8);
            assert!(rig.has(if open { pane } else { face }), "{at}");

            // It was not closed by anybody, so it comes back with the room.
            let mut rig = Rig::named(scene, WIDE);
            narrow(&mut rig);
            rig.runtime().set_viewport(WIDE.size, 1.0);
            rig.rest(0.8);
            assert!(rig.has(pane), "{at}");
            assert!(told(&mut rig).is_none_or(|on| on == Some(true)), "{at}");
        }
    }
}

/// Close stands at one side and More at the other, so the choice between them belongs in the
/// middle of the window, whatever is beneath it.
#[test]
fn the_choice_of_a_face_is_in_the_middle_of_the_window() {
    for width in [420.0, 700.0, 1000.0, 1200.0, 1800.0] {
        for state in [State::Playing, State::Idle] {
            let mut rig = Rig::new(state, crate::rig::Screen::new(width, 800.0));
            if !rig.has("player song") {
                continue;
            }
            rig.click("player song");
            rig.wait(1.0);
            let [x, _, wide, _] = rig.find("page faces").rect;
            let off = x + wide * 0.5 - width * 0.5;
            assert!(off.abs() <= 1.0, "{off} from the middle at {width}");
        }
    }
}

/// Glass covers only a part of a line. The words end before it, or the rest would stand out
/// at its sides.
#[test]
fn the_words_of_the_page_end_between_the_controls_and_the_player() {
    for (scene, face, screen) in [
        ("playing", "page face lyrics", WIDE),
        ("playing-queue", "page face queue", WIDE),
        ("playing-lyrics", "page face lyrics", crate::rig::NARROW),
        ("queue", "page face queue", crate::rig::NARROW),
    ] {
        let mut rig = Rig::named(scene, screen);
        let [_, top, _, high] = rig.find("page faces").rect;
        let [_, y, _, h] = rig.find(face).rect;
        assert!(y >= top + high, "{scene}: from {y} under {}", top + high);
        if screen.size.0 < 600.0 {
            let player = rig.find("player").rect[1];
            assert!(y + h <= player + 0.5, "{scene}: to {} over {player}", y + h);
        }
    }
}
