//! Songs pulled out of a list and given to a playlist, the liked songs or the queue.

use std::sync::Arc;

use rune::Key;
use sung_model::{CollectionId, CollectionKind, Command, Edit, Track};
use sung_testkit::collection;

use crate::choosing::{count, songs};
use crate::rig::{CTRL, Rig, Screen, WIDE};

fn list(n: usize) -> CollectionId {
    collection(CollectionKind::Playlist, n).id
}

/// The songs a command carries.
fn carried(command: &Command) -> &[Arc<Track>] {
    match command {
        Command::Enqueue(tracks)
        | Command::PutAfter { tracks, .. }
        | Command::Edit(Edit::AddToPlaylist { tracks, .. } | Edit::LikeAll(tracks, true)) => tracks,
        other => panic!("{other:?} carries nothing"),
    }
}

/// The one thing that was asked, and the names of the songs in it.
fn only(rig: &Rig) -> (Command, Vec<String>) {
    let mut asked = rig.asked();
    let command = asked.pop().unwrap();
    assert_eq!(asked, [], "one thing is asked");
    let names = carried(&command).iter().map(|song| song.title.to_string());
    let names = names.collect();
    (command, names)
}

fn title(rig: &mut Rig, row: &str) -> String {
    rig.find(row).label.unwrap()
}

/// Whether something has the line of what takes what is held over it.
fn is_marked(rig: &mut Rig, name: &str) -> bool {
    let row = rig.find(name);
    let inside = format!("{}/", row.path);
    let all = rig.elements();
    let mut parts = all
        .iter()
        .filter(|el| el.path == row.path || el.path.starts_with(&inside));
    parts.any(|el| el.fill.a > 0.5 && el.border_color.is_some_and(|line| line.a > 0.5))
}

/// A playlist, with the playlists beside it.
fn beside() -> (Rig, Vec<String>) {
    let mut rig = Rig::named("playlist", WIDE);
    let rows = songs(&mut rig);
    rig.asked();
    (rig, rows)
}

/// The queue in the pane, which begins with what plays. Its rows have the keys 1 to 18.
fn queued() -> (Rig, Vec<String>) {
    let (mut rig, rows) = beside();
    rig.ctrl(Key::Command('l'));
    rig.wait(1.0);
    rig.asked();
    (rig, rows)
}

#[test]
fn a_song_dropped_on_a_playlist_is_added_to_it() {
    let to = "list Playlist playlist4";
    let (mut rig, rows) = beside();
    let name = title(&mut rig, &rows[1]);
    assert!(!is_marked(&mut rig, to));
    rig.pull(&rows[1], to, 0.5);
    rig.wait(0.5);
    assert!(is_marked(&mut rig, to));
    assert_eq!(rig.asked(), [], "nothing before it is let go");
    rig.drop();
    let (command, songs) = only(&rig);
    assert!(matches!(command, Command::Edit(Edit::AddToPlaylist { id, .. }) if id == list(4)));
    assert!(songs.len() == 1 && name.contains(&songs[0]), "{name}");
    rig.wait(0.5);
    assert!(!is_marked(&mut rig, to));
}

#[test]
fn a_song_dropped_on_the_liked_ones_is_liked() {
    let (mut rig, rows) = beside();
    rig.pull(&rows[2], "list liked", 0.5);
    rig.wait(0.5);
    assert!(is_marked(&mut rig, "list liked"));
    rig.drop();
    let (command, songs) = only(&rig);
    assert!(matches!(command, Command::Edit(Edit::LikeAll(_, true))));
    assert_eq!(songs.len(), 1);
}

/// The playlist it is from has the song, and a smart one finds its songs itself.
#[test]
fn some_playlists_do_not_take_a_song() {
    let mut rig = Rig::named("playlist", Screen::new(1200.0, 1200.0));
    let rows = songs(&mut rig);
    rig.asked();
    for to in ["list Playlist playlist0", "list Playlist smart:1"] {
        rig.pull(&rows[1], to, 0.5);
        rig.wait(0.5);
        assert!(!is_marked(&mut rig, to), "{to}");
        rig.drop();
        assert_eq!(rig.asked(), [], "{to}");
    }
}

#[test]
fn songs_that_are_chosen_come_along_and_are_let_go() {
    let (mut rig, rows) = beside();
    rig.click_with(&rows[3], CTRL);
    rig.click_with(&rows[1], CTRL);
    rig.wait(0.3);
    let names = [title(&mut rig, &rows[1]), title(&mut rig, &rows[3])];
    // One that is not among them goes alone, and they stay chosen.
    rig.drag(&rows[2], "list Playlist playlist4");
    assert_eq!(only(&rig).1.len(), 1);
    rig.wait(0.3);
    assert_eq!(count(&mut rig).as_deref(), Some("2 songs"));
    rig.pull(&rows[3], "list Playlist playlist4", 0.5);
    assert!(rig.says("2 songs"));
    rig.drop();
    let (_, songs) = only(&rig);
    assert_eq!(songs.len(), 2);
    assert!(names[0].contains(&songs[0]) && names[1].contains(&songs[1]));
    rig.wait(0.5);
    assert_eq!(count(&mut rig), None);
}

#[test]
fn the_button_of_the_queue_takes_songs_to_its_end() {
    let (mut rig, rows) = beside();
    rig.pull(&rows[1], "bar queue", 0.5);
    rig.wait(0.5);
    assert!(is_marked(&mut rig, "bar queue"));
    rig.drop();
    let (command, songs) = only(&rig);
    assert!(matches!(command, Command::Enqueue(_)));
    assert_eq!(songs.len(), 1);
    rig.wait(0.5);
    assert!(!is_marked(&mut rig, "bar queue"));
    assert!(!rig.has("queue 1"), "the button is not pressed by it");
}

/// The upper half of a row is the place before it, and the lower half the one after it.
#[test]
fn between_two_rows_of_the_queue_songs_are_put_there() {
    let (mut rig, rows) = queued();
    // Before what plays there is no place.
    let places = [
        (5, 0.2, 4),
        (5, 0.8, 5),
        (1, 0.2, 1),
        (1, 0.8, 1),
        (2, 0.2, 1),
    ];
    for (over, down, after) in places {
        rig.pull(&rows[1], &format!("queue {over}"), down);
        rig.wait(0.3);
        // The line is at the foot of the row that they come after.
        let foot = rig.find(&format!("queue {after}")).rect;
        let line = rig.find("queue place").rect;
        assert!(
            (line[1] + 1.0 - foot[1] - foot[3]).abs() < 0.6,
            "{line:?} {foot:?}"
        );
        rig.drop();
        let (command, _) = only(&rig);
        assert!(
            matches!(command, Command::PutAfter { row, .. } if row == after),
            "{command:?} on {over} at {down}"
        );
        rig.wait(0.3);
        assert!(!rig.has("queue place"));
    }
}

/// What was played keeps its rows, and nothing can be put among them.
#[test]
fn among_what_was_played_songs_go_after_what_plays() {
    let (mut rig, rows) = queued();
    rig.engine
        .change(|now| Arc::make_mut(&mut now.queue).current = Some(3));
    rig.wait(0.5);
    // The list has gone along with the music, and somebody goes back.
    rig.reach("queue 2");
    let _ = rig.asked();
    rig.pull(&rows[1], "queue 2", 0.8);
    assert!(rig.has("queue place"));
    rig.drop();
    let (command, _) = only(&rig);
    assert!(
        matches!(command, Command::PutAfter { row: 4, .. }),
        "{command:?}"
    );
}

#[test]
fn a_song_that_is_let_go_anywhere_else_stays_where_it_was() {
    let (mut rig, rows) = queued();
    rig.pull(&rows[1], "queue 5", 0.5);
    assert!(rig.has("queue place"));
    rig.key(Key::Escape);
    rig.wait(0.3);
    assert!(!rig.has("queue place"));
    rig.drop();
    rig.drag(&rows[1], "play page");
    assert_eq!(rig.asked(), [], "it is not played either");
    rig.pull(&rows[1], "queue 5", 0.5);
    let (x, y) = rig.place("play page");
    rig.runtime().pointer_move(x, y);
    rig.wait(0.3);
    assert!(!rig.has("queue place"), "the line goes with the pointer");
}

/// Beside the rows the pane of the queue is its end.
#[test]
fn the_pane_of_the_queue_takes_songs_to_its_end() {
    let (mut rig, rows) = queued();
    rig.pull(&rows[1], "queue more", 0.5);
    rig.wait(0.3);
    // The line is under its last row, and the button tells it where that is out of sight.
    let (foot, line) = (rig.find("queue 18").rect, rig.find("queue place").rect);
    assert!((line[1] + 1.0 - foot[1] - foot[3]).abs() < 0.6);
    assert!(is_marked(&mut rig, "bar queue"));
    rig.drop();
    assert!(matches!(only(&rig).0, Command::Enqueue(_)));
    rig.wait(0.3);
    assert!(
        !rig.has("menu save queue"),
        "the button is not pressed by it"
    );
}

/// The rail takes songs at its playlists, also at one that somebody keeps there, and at no album.
#[test]
fn the_rail_takes_songs() {
    let mut rig = Rig::named("songs", WIDE);
    rig.engine.change(|now| {
        let library = Arc::make_mut(&mut now.library);
        let album = collection(CollectionKind::Album, 2);
        library.rail = Arc::new([collection(CollectionKind::Playlist, 0), album]);
    });
    rig.click("rail menu");
    rig.wait(1.0);
    let rows = songs(&mut rig);
    rig.asked();
    for n in [0, 4] {
        let to = format!("pinned playlist{n}");
        rig.pull(&rows[1], &to, 0.5);
        rig.wait(0.5);
        assert!(is_marked(&mut rig, &to), "{to}");
        rig.drop();
        let (command, _) = only(&rig);
        assert!(matches!(command, Command::Edit(Edit::AddToPlaylist { id, .. }) if id == list(n)));
    }
    rig.drag(&rows[1], "pinned album2");
    assert_eq!(rig.asked(), []);
}
