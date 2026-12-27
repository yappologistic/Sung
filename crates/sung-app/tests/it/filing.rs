//! Folders of playlists and the rail, as a person uses them.

use std::sync::Arc;

use rune::Key;
use sung_model::{CollectionKind, Command, Edit, FolderEdit, Library};
use sung_testkit::{State, collection};

use crate::rig::{NARROW, Rig, WIDE};
use crate::scenes::{Step, act};

fn edit(edit: FolderEdit) -> Command {
    Command::Edit(Edit::Folder(edit))
}

fn put(list: &str, to: Option<u64>) -> Command {
    edit(FolderEdit::Put(list.into(), to))
}

/// Whether a folder is told to be open.
fn is_open(rig: &mut Rig, name: &str) -> Option<bool> {
    let tree = rig.runtime().accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    nodes
        .find(|node| node.author_id() == Some(name))?
        .is_expanded()
}

/// The names of the lines in the list of playlists, from the top.
fn lines(rig: &mut Rig) -> Vec<String> {
    let mut all: Vec<_> = rig
        .elements()
        .into_iter()
        .filter(|one| !one.exiting && one.role == "listitem")
        .filter(|one| {
            let key = one.key.as_deref().unwrap_or_default();
            key.starts_with("folder ") || key.starts_with("list ")
        })
        .map(|one| (one.rect[1], one.label.unwrap_or_default()))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter()
        .map(|(_, label)| label.split(',').next().unwrap().to_owned())
        .collect()
}

#[test]
fn folders_stand_before_the_other_playlists_with_what_is_in_them() {
    let mut rig = Rig::named("library", WIDE);
    let without = lines(&mut rig);
    let mut rig = Rig::new(State::Filed, WIDE);
    rig.ctrl(Key::Command('3'));
    rig.wait(1.0);
    let with = lines(&mut rig);
    assert_eq!(with[..4], ["Liked songs", "At work", "Later", "Weekend"]);
    assert_eq!(with[4..7], ["Late kitchen", "Long walks", "Focus"]);
    assert_eq!(with[7], "Evening drive");
    // Nobody who has no folder sees one, and the others keep their places.
    assert_eq!(without[..2], ["Liked songs", "Evening drive"]);
    // The keyboard opens one, and what is said says that it is closed.
    assert_eq!(is_open(&mut rig, "folder 2"), Some(false));
    assert_eq!(is_open(&mut rig, "folder 1"), Some(true));
    rig.asked();
    rig.click("folder 2");
    assert_eq!(rig.asked(), [edit(FolderEdit::Open(2, true))]);
}

#[test]
fn a_playlist_is_dragged_into_a_folder_and_out_of_it() {
    let mut rig = Rig::new(State::Filed, WIDE);
    rig.ctrl(Key::Command('3'));
    rig.wait(1.0);
    rig.asked();
    rig.drag("list Playlist playlist0", "folder 2");
    assert_eq!(rig.asked(), [put("playlist0", Some(2))]);
    // On a playlist that is in one it goes there too, and among the others it is in none.
    rig.drag("list Playlist playlist0", "list Playlist playlist4");
    assert_eq!(rig.asked(), [put("playlist0", Some(1))]);
    rig.drag("list Playlist playlist4", "list Playlist playlist0");
    assert_eq!(rig.asked(), [put("playlist4", None)]);
    // Nothing happens where it is already, and none of this opened a page.
    rig.drag("list Playlist playlist4", "folder 1");
    assert_eq!(rig.asked(), []);
}

#[test]
fn a_menu_does_what_dragging_does() {
    let mut rig = Rig::named("folder-pick", NARROW);
    rig.asked();
    rig.click("file 2");
    assert_eq!(rig.asked(), [put("playlist4", Some(2))]);
    let mut rig = Rig::named("folder-pick", WIDE);
    rig.asked();
    rig.click("file none");
    assert_eq!(rig.asked(), [put("playlist4", None)]);
    let mut rig = Rig::named("folder-pick", WIDE);
    rig.click("file new");
    rig.wait(0.5);
    rig.asked();
    rig.typed("Rainy days");
    rig.key(Key::Enter);
    let new = FolderEdit::New("Rainy days".into(), Some("playlist4".into()));
    assert_eq!(rig.asked(), [edit(new)]);
    let mut rig = Rig::named("folder-name", WIDE);
    rig.wait(0.5);
    rig.asked();
    rig.typed("Sunday");
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [edit(FolderEdit::Rename(1, "Sunday".into()))]);
    let mut rig = Rig::named("folder-menu", WIDE);
    rig.asked();
    rig.click("menu delete folder");
    assert_eq!(rig.asked(), [edit(FolderEdit::Delete(1))]);
}

#[test]
fn what_is_kept_in_the_rail_stands_there_once_and_goes_by_its_menu() {
    let mut rig = Rig::named("filed", WIDE);
    assert!(rig.has("pinned album2") && rig.has("pinned folder 2"));
    assert!(rig.has("pinned playlist4"), "it is in an open folder");
    assert!(!rig.has("pinned playlist2"), "it is in a closed one");
    let kept = collection(CollectionKind::Playlist, 0);
    rig.engine.change(|now| {
        let library = Arc::make_mut(&mut now.library);
        library.rail = library.rail.iter().cloned().chain([kept.clone()]).collect();
    });
    rig.wait(0.5);
    let count = |rig: &mut Rig, key: &str| {
        let all = rig.elements();
        let one = |e: &&rune::ElementInfo| e.key.as_deref() == Some(key) && !e.exiting;
        all.iter().filter(one).count()
    };
    assert_eq!(count(&mut rig, "pinned playlist0"), 1);
    rig.asked();
    act(rig.runtime(), Step::Menu("pinned album2")).unwrap();
    rig.wait(0.5);
    rig.click("menu rail");
    let album = collection(CollectionKind::Album, 2);
    assert_eq!(rig.asked(), [Command::Edit(Edit::Rail(album, false))]);
}

/// However many there are, the rail stays as short as it was.
#[test]
fn the_rail_has_an_end() {
    let mut rig = Rig::named("filed", WIDE);
    rig.engine.change(|now| {
        let library: &mut Library = Arc::make_mut(&mut now.library);
        library.playlists = (0..200)
            .map(|n| collection(CollectionKind::Playlist, n))
            .collect();
    });
    rig.wait(0.5);
    let all = rig.keys();
    let lists = all.iter().filter(|key| key.starts_with("pinned "));
    assert_eq!(lists.count(), 13, "twelve and the one that is kept");
}
