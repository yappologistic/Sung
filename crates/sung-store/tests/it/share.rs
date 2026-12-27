//! Taking the library to another computer.

use std::sync::Arc;

use sung_model::{
    Collection, CollectionKind, DeskChoice, Edit, FolderEdit, Library, Rules, Setting, Settings,
    Staged, Unwanted,
};
use sung_store::{Brought, Event};

use crate::edits::group;
use crate::{next, open, song, titles};

fn brought(inbox: &std::sync::mpsc::Receiver<Event>) -> Brought {
    loop {
        match next(inbox) {
            Event::Brought(brought) => return brought,
            Event::Failed(why) => panic!("{why}"),
            _ => {}
        }
    }
}

#[test]
fn a_library_is_added_to_another_and_nothing_there_is_lost() {
    let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = from.path().join("library.sung");
    let [a, b, c, d] = ["a", "b", "c", "d"].map(|id| song(id, id, "Ann", None));
    let list = |title: &str, tracks: &[&Arc<_>]| Edit::CreatePlaylist {
        title: title.into(),
        tracks: tracks.iter().map(|&song| Arc::clone(song)).collect(),
    };
    let rule = Edit::SaveSmart {
        id: None,
        title: "Rule".into(),
        rules: Rules {
            liked: true,
            ..Rules::default()
        },
    };
    let (store, _, _inbox) = open(from.path());
    store.edit(Edit::LikeAll(vec![a.clone(), b.clone()], true));
    store.edit(list("Same", &[&a, &b]));
    store.edit(list("Mine", &[&c]));
    store.edit(rule);
    store.edit(Edit::Pin(group(CollectionKind::Album, "one"), true));
    store.edit(Edit::Rate(a.clone(), 4));
    store.edit(Edit::Rate(d.clone(), 2));
    for song in [&a, &b] {
        store.edit(Edit::Avoid(Unwanted::Song(song.clone()), true));
    }
    // Those that come go into the folder of the same name.
    let folder = |library: &Library, title: &str| {
        let list = library.playlists.iter().find(|list| *list.title == *title);
        FolderEdit::New("Evening".into(), Some(list.unwrap().id.id.clone()))
    };
    drop(store);
    let (store, saved, inbox) = open(from.path());
    store.edit(Edit::Folder(folder(&saved.library, "Rule")));
    let put = FolderEdit::Put(saved.library.playlists[0].id.id.clone(), Some(1));
    store.edit(Edit::Folder(put));
    let theirs = Settings {
        speed: 125,
        crossfade: 6,
        output: Some("a device there".into()),
        ..Settings::default()
    };
    store.export(file.clone(), Arc::new(theirs));
    while !matches!(next(&inbox), Event::Exported(_)) {}
    drop(store);

    let (store, _, inbox) = open(to.path());
    store.edit(Edit::LikeAll(vec![d.clone(), b.clone()], true));
    store.edit(list("Same", &[&a, &b]));
    // The same name with other songs is another playlist.
    store.edit(list("Mine", &[&d]));
    store.edit(Edit::Rate(d.clone(), 5));
    store.edit(Edit::Avoid(Unwanted::Song(d.clone()), true));
    let here = Arc::new(Settings {
        speed: 75,
        ..Settings::default()
    });
    store.import(file.clone(), here.clone());
    let got = brought(&inbox);
    assert_eq!((got.liked, got.playlists), (1, 2));
    let wanted = Settings {
        crossfade: 6,
        ..(*here).clone()
    };
    assert_eq!(got.settings, wanted);
    store.import(file, Arc::new(got.settings));
    let again = brought(&inbox);
    assert_eq!((again.liked, again.playlists), (0, 0));
    assert_eq!(again.settings, wanted);
    drop(store);
    let library = open(to.path()).1.library;
    assert_eq!(titles(&library.liked), ["d", "b", "a"]);
    let lists: Vec<_> = library.playlists.iter().map(|list| &*list.title).collect();
    assert_eq!(lists, ["Mine", "Mine", "Rule", "Same"]);
    assert_eq!(library.pins.len(), 1);
    // The stars given here stay, and those that come are added.
    let stars = [(a.id.clone(), 4), (d.id.clone(), 5)];
    assert_eq!(*library.stars, stars.into());
    let unwanted = library.unwanted.list().iter();
    let unwanted: Vec<_> = unwanted.map(|one| &**one.name()).collect();
    assert_eq!(unwanted, ["b", "a", "d"]);
    let [folder] = &*library.folders else {
        panic!("{:?}", library.folders)
    };
    let within = |list: &&Collection| folder.lists.contains(&list.id.id);
    let within: Vec<_> = library.playlists.iter().filter(within).collect();
    assert_eq!(&*folder.name, "Evening");
    let songs: Vec<_> = within
        .iter()
        .map(|list| (&*list.title, &*list.detail))
        .collect();
    assert_eq!(songs, [("Mine", "1 song"), ("Rule", "3 songs")]);
}

#[test]
fn a_file_that_is_something_else_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, inbox) = open(home.path());
    let file = home.path().join("file");
    let deep = "[".repeat(100_000);
    for text in [
        "",
        "{}",
        "[1, 2]",
        "{\"sung\": 2}",
        "{\"sung\": 1, \"liked\": [{\"id\": 5}]}",
        &deep,
        "\u{0}\u{1}\u{2}",
    ] {
        std::fs::write(&file, text).unwrap();
        store.import(file.clone(), Arc::default());
        assert!(matches!(next(&inbox), Event::Failed(_)), "{text:.30}");
    }
    store.import(home.path().join("missing"), Arc::default());
    assert!(matches!(next(&inbox), Event::Failed(_)));
    store.export(home.path().join("no/such/place"), Arc::default());
    assert!(matches!(next(&inbox), Event::Failed(_)));
    drop(store);
    assert_eq!(open(home.path()).1.library, saved.library);
}

/// Settings go along unless the person left them out, and the way out of a network never does: it
/// is of no use in another one, and there may be a password in it.
#[test]
fn settings_go_along_only_if_they_are_to() {
    let home = tempfile::tempdir().unwrap();
    let (store, saved, inbox) = open(home.path());
    let mut settings = saved.settings;
    settings.apply(Setting::Desk(DeskChoice::Awake(true)));
    let way = DeskChoice::Proxy(Some("socks5://ann:a-secret@10.0.0.2".into()));
    settings.apply(Setting::Desk(way));
    settings.apply(Setting::Stage(Staged::Picture(Some(
        "/private/me.jpg".into(),
    ))));
    for bare in [false, true] {
        settings.apply(Setting::Desk(DeskChoice::BareExport(bare)));
        let file = home.path().join(format!("{bare}.json"));
        store.export(file.clone(), Arc::new(settings.clone()));
        while !matches!(next(&inbox), Event::Exported(_)) {}
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            !text.contains("a-secret") && !text.contains("/private"),
            "{text}"
        );
        assert_eq!(text.contains("awake"), !bare, "{text}");
        store.import(file, Arc::new(Settings::default()));
        let brought = brought(&inbox).settings;
        assert_eq!((brought.desk.awake, brought.desk.proxy), (!bare, None));
    }
}

/// Whoever made the file would hear of everything that is asked for from then on.
#[test]
fn a_file_brings_no_way_out_of_the_network_and_no_place_on_the_disk() {
    let home = tempfile::tempdir().unwrap();
    let (store, _saved, inbox) = open(home.path());
    let file = home.path().join("theirs.json");
    let mut theirs = Settings::default();
    theirs.desk.awake = true;
    store.export(file.clone(), Arc::new(theirs));
    while !matches!(next(&inbox), Event::Exported(_)) {}
    let text = std::fs::read_to_string(&file).unwrap();
    let mut made: serde_json::Value = serde_json::from_str(&text).unwrap();
    made["settings"]["desk"]["proxy"] = "http://10.0.0.9:8080".into();
    made["settings"]["stage"]["picture"] = "/theirs.jpg".into();
    std::fs::write(&file, made.to_string()).unwrap();
    store.import(file, Arc::new(Settings::default()));
    let brought = brought(&inbox).settings;
    assert!(brought.desk.awake);
    assert_eq!((brought.desk.proxy, brought.stage.picture), (None, None));
}
