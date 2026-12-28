//! What macOS itself says about the player.

use std::process::Command as Program;
use std::time::Instant;

use sung_desktop::Wish;
use sung_model::{DeskChoice, Snapshot};

use crate::others::at;
use crate::player::{WAIT, WHO, with_choice};

#[test]
fn the_computer_stays_awake_only_while_music_plays() {
    let place = crate::Place::start();
    let (_presence, board, _commands) = place.serve();
    let me = format!("pid {}(", std::process::id());
    let holds = || {
        let all = Program::new("pmset").args(["-g", "assertions"]).output();
        let all = String::from_utf8(all.unwrap().stdout).unwrap();
        let mut mine = all.lines().filter(|line| line.contains(&me));
        mine.any(|line| {
            line.contains("PreventUserIdleSystemSleep") && line.contains("Music is playing")
        })
    };
    let until = |wanted: bool, now: &Snapshot| {
        board.put(now);
        let begin = Instant::now();
        while holds() != wanted {
            assert!(begin.elapsed() < WAIT, "{wanted}");
        }
    };
    let awake = |plays| with_choice(&at(plays, "a song"), DeskChoice::Awake(true));
    assert!(!holds());
    for _ in 0..2 {
        until(true, &awake(true));
        until(false, &awake(false));
    }
}

#[test]
fn a_second_start_has_the_first_show_its_window() {
    let place = crate::Place::start();
    let show = || sung_desktop::show(WHO, Some(&place.address));
    assert!(!show(), "nobody is there");
    let (_presence, _board, _commands, wishes) = place.serve_window();
    assert!(show());
    assert_eq!(wishes.try_recv(), Ok(Wish::Open(None)));
}
