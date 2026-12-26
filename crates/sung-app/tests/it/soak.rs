//! Nothing is kept, however long the window is used. nextest gives each of these a process of
//! its own, because they count what the whole process holds.

use rune::Key;
use sung_testkit::{State, assert_no_leak};
use sung_theme::motion;

use crate::rig::{NARROW, Rig, WIDE};

/// What memory may still grow by in the second half: what the allocator has not given back.
const SLACK: usize = 3 * 1024;

/// Two hundred of everything: a warm-up of forty and twice eighty.
const ROUNDS: usize = 80;

/// Long enough for every spring to come to rest. Rune keeps a list of what has moved until it has
/// drawn a window that lies still, so it gets to once a round, as it does for a person.
const REST: f64 = 0.7;

/// Goes from a tab of the library into something and back, over and over.
fn in_and_out(tab: &str, way: &str) {
    let mut rig = Rig::new(State::Playing, WIDE);
    assert_no_leak(ROUNDS, SLACK, |_| {
        rig.ctrl(Key::Command('3'));
        // The choice is on its way out of the glass.
        rig.wait(0.2);
        rig.click(tab);
        rig.wait(0.05);
        rig.click(way);
        rig.wait(0.05);
        assert!(rig.offers("back"));
        rig.ctrl(Key::Command('3'));
        rig.rest(REST);
        rig.engine.forget();
    });
}

#[test]
fn soak_albums_opened_and_closed() {
    in_and_out("library tabs/2", "albums Album");
}

#[test]
fn soak_artists_opened_and_closed() {
    in_and_out("library tabs/3", "artists Artist");
}

#[test]
fn soak_playlists_opened_and_closed() {
    in_and_out("library tabs/0", "list Playlist");
}

#[test]
fn soak_settings_opened_and_left() {
    let mut rig = Rig::new(State::Playing, WIDE);
    assert_no_leak(ROUNDS, SLACK, |_| {
        rig.ctrl(Key::Command(','));
        rig.wait(0.05);
        rig.ctrl(Key::Command('1'));
        rig.wait(0.05);
        rig.engine.forget();
    });
}

#[test]
fn soak_the_side_pane_opened_and_closed() {
    let mut rig = Rig::new(State::Playing, WIDE);
    assert_no_leak(ROUNDS, SLACK, |_| {
        rig.ctrl(Key::Command('l'));
        rig.wait(0.05);
        rig.ctrl(Key::Command('l'));
        rig.wait(0.05);
        rig.engine.forget();
    });
}

/// Opens the now playing page, turns it to this face and closes it.
fn now_playing(face: &str) {
    let mut rig = Rig::new(State::Playing, NARROW);
    assert_no_leak(ROUNDS, SLACK, |_| {
        rig.key(Key::Function(11));
        rig.wait(0.1);
        rig.click(face);
        rig.wait(0.1);
        rig.key(Key::Function(11));
        // The cover of the song flies longer than anything else moves.
        rig.rest(motion::FLIGHT_SECONDS + 0.2);
        rig.engine.forget();
    });
}

#[test]
fn soak_now_playing_turned_to_the_words() {
    now_playing("faces/1");
}

#[test]
fn soak_now_playing_turned_to_the_queue() {
    now_playing("faces/2");
}

#[test]
fn soak_now_playing_opened_on_the_cover() {
    now_playing("faces/0");
}
