//! The person's own files, servers, Cider and ListenBrainz, as a person uses them.

use std::path::PathBuf;
use std::sync::Arc;

use rune::{FileDialogKind, Key};
use sung_app::Engine as _;
use sung_model::{
    Command, Edit, Fact, Link, Listens, Loadable, More, PageBody, PageRequest, Question,
    SearchFilter, Secret, Setting, Source, Track, View,
};
use sung_testkit::State;

use crate::rig::{NARROW, Rig, WIDE};
use crate::scenes::{SCENES, Scene};

/// The pages that were asked for and given up.
fn turned(rig: &Rig) -> Vec<String> {
    let all = rig.engine.asked().clone();
    rig.engine.forget();
    let said = all.iter().filter_map(|command| match command {
        Command::Open(request) => Some(format!("open {request:?}")),
        Command::Close(request) => Some(format!("close {request:?}")),
        _ => None,
    });
    let mut said: Vec<String> = said.collect();
    said.sort();
    said
}

fn says(rig: &mut Rig, words: &str) -> bool {
    let all = rig.elements();
    all.iter()
        .any(|e| !e.exiting && e.text.as_deref().is_some_and(|text| text.contains(words)))
}

/// Types into the field with the keyboard, in place of what stands there.
fn write(rig: &mut Rig, words: &str) {
    rig.ctrl(Key::Command('a'));
    rig.typed(words);
}

#[test]
fn a_server_is_connected_by_the_keys_alone() {
    let mut rig = Rig::named("server-form", WIDE);
    rig.asked();
    // It cannot be tried without a name.
    write(&mut rig, "nas:8096");
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), []);
    assert!(!rig.offers("connect"));
    rig.key(Key::Tab);
    rig.typed("someone");
    rig.key(Key::Tab);
    rig.typed("hunter2");
    rig.wait(0.1);
    assert!(!says(&mut rig, "hunter2"), "the password can be read");
    rig.click("server kind/1");
    rig.wait(0.1);
    rig.click("connect");
    let wanted = Command::ConnectServer {
        source: Source::Jellyfin,
        address: "http://nas:8096".into(),
        user: "someone".into(),
        password: Some(Secret::new("hunter2")),
    };
    assert_eq!(rig.asked(), [wanted]);

    // While it is asked there is nothing to press twice.
    let server = |rig: &Rig, link: Link| {
        rig.engine.change(|now| {
            let mut sources = (*now.sources).clone();
            sources.server.source = Source::Jellyfin;
            sources.server.name = "Jellyfin 10.9".into();
            sources.server.link = link;
            now.sources = sources.into();
        });
    };
    server(&rig, Link::Connecting);
    rig.wait(0.3);
    assert!(!rig.offers("connect"));
    server(&rig, Link::Refused);
    rig.wait(0.3);
    assert!(says(&mut rig, "Wrong name or password"));
    assert!(rig.offers("connect"));
    server(&rig, Link::Ready);
    rig.wait(0.6);
    assert!(rig.offers("done") && !rig.has("secret"));
    rig.click("server reports");
    rig.click("disconnect");
    rig.wait(0.5);
    assert!(!rig.has("dialog"));
    let reports = rig.engine.snapshot().settings.server_reports;
    assert_eq!(
        rig.asked(),
        [
            Command::Set(Setting::ServerReports(!reports)),
            Command::DisconnectServer
        ]
    );
}

#[test]
fn an_empty_address_is_the_usual_one() {
    let mut rig = Rig::named("listens-refused", WIDE);
    rig.asked();
    // Without a token there is nothing to try.
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), []);
    rig.typed("abc");
    rig.click("address");
    rig.ctrl(Key::Command('a'));
    rig.key(Key::Backspace);
    rig.key(Key::Enter);
    let wanted = Command::ConnectListens {
        address: Some(Listens::ADDRESS.into()),
        token: Some(Secret::new("abc")),
    };
    assert_eq!(rig.asked(), [wanted]);

    let mut rig = Rig::named("listens-dialog", WIDE);
    rig.asked();
    rig.click("send listens");
    assert_eq!(rig.asked(), [Command::SendListens]);
}

#[test]
fn a_kind_is_another_part_of_the_same_page() {
    let mut rig = Rig::named("server", WIDE);
    turned(&rig);
    rig.click("source kinds 4/1");
    rig.wait(0.6);
    assert_eq!(
        turned(&rig),
        [
            "close Browse { source: Subsonic, view: Playlists }",
            "open Browse { source: Subsonic, view: Albums }"
        ]
    );
    // The liked songs are a page of their own, with a way back to the same kind.
    rig.click("source kinds 4/0");
    rig.wait(0.6);
    rig.click("Subsonic Liked songs");
    rig.wait(0.6);
    assert!(rig.has("song"));
    rig.click("back");
    rig.wait(0.6);
    assert!(rig.has("Subsonic Liked songs"));
    rig.click("back");
    rig.wait(0.6);
    assert!(!rig.offers("back") && rig.has("source Subsonic"));
}

#[test]
fn a_long_list_asks_for_more_before_its_end_and_once() {
    let request = PageRequest::Browse {
        source: Source::Subsonic,
        view: View::Albums,
    };
    let more = Command::More(request.clone());
    let long = |rig: &Rig, times: usize, more: More| {
        rig.engine.change(|now| {
            let Some(Loadable::Ready(PageBody::Search(found))) = now.page(&request).cloned() else {
                panic!("no albums");
            };
            let mut found = found;
            let one = found.albums.to_vec();
            let named = |n: usize| {
                one.iter().cloned().map(move |mut album| {
                    album.id.id = format!("{} {n}", album.id.id).into();
                    album
                })
            };
            found.albums = (0..times).flat_map(named).collect();
            found.more = more;
            let mut pages = (*now.pages).clone();
            let body = Loadable::Ready(PageBody::Search(found));
            pages.insert(request.clone(), body.into());
            now.pages = pages.into();
        });
    };
    let mut rig = Rig::named("server-albums", NARROW);
    rig.asked();
    // Five times as many are not reached by looking ahead.
    long(&rig, 5, More::There);
    rig.wait(0.5);
    assert_eq!(rig.asked(), []);
    let [x, y, w, h] = rig.find("main").rect;
    let mut turns = 0;
    while !rig.asked().contains(&more) {
        rig.runtime().wheel(x + w * 0.5, y + h * 0.5, -200.0);
        rig.wait(0.4);
        turns += 1;
        assert!(turns < 90, "the end never asked");
    }
    // It asked before the end was in sight, and does not ask again while it waits.
    let [_, end, _, _] = rig.find("more 120").rect;
    assert!(end > h, "asked at the end itself: {end}");
    long(&rig, 5, More::Coming);
    rig.wait(0.5);
    rig.runtime().wheel(x + w * 0.5, y + h * 0.5, -4000.0);
    rig.wait(0.5);
    assert_eq!(rig.asked(), []);
    long(&rig, 6, More::End);
    rig.wait(0.5);
    assert!(!rig.has("more 144"));
}

#[test]
fn a_song_whose_file_is_gone_is_found_again_or_removed() {
    let gone = "song local_youtube:song2";
    let id = sung_model::TrackId("local_youtube:song2".into());
    let mut rig = Rig::named("files", WIDE);
    assert!(says(&mut rig, "The file is missing"));
    let open = |rig: &mut Rig| {
        rig.click(&format!("{gone}/more"));
        rig.wait(0.5);
    };
    open(&mut rig);
    assert!(!rig.offers("menu play next"));
    rig.asked();
    // The two lines are the last.
    rig.key(Key::End);
    rig.key(Key::Up);
    assert_eq!(rig.focus().as_deref(), Some("menu locate"));
    rig.key(Key::Enter);
    rig.wait(0.1);
    let file = PathBuf::from("/tmp/found.flac");
    assert_eq!(
        rig.runtime().file_dialog().map(|(kind, _)| kind),
        Some(FileDialogKind::Open)
    );
    rig.runtime()
        .resolve_file_dialog(Some(file.clone()))
        .unwrap();
    rig.wait(0.1);
    let located = Command::Locate {
        id: id.clone(),
        file,
    };
    assert_eq!(rig.asked(), [located]);
    open(&mut rig);
    rig.key(Key::End);
    rig.key(Key::Enter);
    assert_eq!(rig.asked(), [Command::ForgetFiles(vec![id])]);
    // One that is there has neither line.
    rig.wait(0.5);
    rig.click("song local_youtube:song0/more");
    rig.wait(0.5);
    assert!(rig.offers("menu play next") && !rig.has("menu locate") && !rig.has("menu forget"));
}

#[test]
fn folders_are_added_several_at_once_and_taken_away() {
    let mut rig = Rig::named("folders", WIDE);
    rig.asked();
    rig.click("add folder");
    rig.wait(0.1);
    let all = ["/music/a", "/music/b"].map(PathBuf::from);
    assert_eq!(
        rig.runtime().file_dialog().map(|(kind, _)| kind),
        Some(FileDialogKind::Folder)
    );
    rig.runtime()
        .resolve_file_dialog_files(Some(all.to_vec()))
        .unwrap();
    rig.wait(0.1);
    assert_eq!(rig.asked(), all.map(Command::AddFolder));
}

/// A folder takes its songs with it, so it is asked first, and either answer leads back to the
/// other folders.
#[test]
fn a_folder_is_taken_away_after_a_question() {
    let mut rig = Rig::named("folders", WIDE);
    rig.asked();
    rig.key(Key::Tab);
    assert_eq!(rig.focus().as_deref(), Some("folder 0/remove"));
    rig.key(Key::Enter);
    rig.wait(0.5);
    assert_eq!(rig.asked(), []);
    assert!(rig.says("Remove “Music” with 1,284 songs?"));
    assert!(says(&mut rig, "The files stay on the disk"));
    assert_eq!(rig.focus().as_deref(), Some("cancel"));
    rig.key(Key::Escape);
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("folder 0/remove"));
    assert_eq!(rig.asked(), []);

    rig.click("folder 1/remove");
    rig.wait(0.5);
    rig.click("yes");
    rig.wait(0.5);
    let gone = Command::RemoveFolder("/media/disk/Old records".into());
    assert_eq!(rig.asked(), [gone]);
    rig.click("watch folders");
    assert_eq!(rig.asked(), [Command::Set(Setting::WatchFolders(false))]);
}

/// The first field, or after a refusal the one that has to be written again.
#[test]
fn the_dialog_begins_where_there_is_something_to_write() {
    for (scene, field) in [
        ("server-form", "address"),
        ("server-refused", "secret"),
        ("cider-form", "address"),
        ("listens-refused", "secret"),
    ] {
        for screen in [WIDE, NARROW] {
            let mut rig = Rig::named(scene, screen);
            assert_eq!(rig.focus().as_deref(), Some(field), "{scene}");
        }
    }
}

/// What goes wrong while somebody writes is said, and does not take the pen away.
#[test]
fn trouble_leaves_the_keyboard_where_it_is() {
    let scene = SCENES.iter().find(|scene| scene.name == "cider-form");
    let scene = Scene {
        state: State::Playing,
        ..*scene.unwrap()
    };
    let mut rig = Rig::scene(&scene, WIDE);
    assert_eq!(rig.focus().as_deref(), Some("secret"));
    rig.typed("to");
    rig.engine.change(|now| {
        let mut sources = (*now.sources).clone();
        sources.cider.link = Link::Absent;
        now.sources = sources.into();
    });
    rig.wait(0.5);
    assert!(says(&mut rig, "Cider does not answer"));
    assert_eq!(rig.focus().as_deref(), Some("secret"));
}

#[test]
fn a_song_on_a_server_gets_stars() {
    let mut rig = Rig::named("rating", WIDE);
    let song = rig.engine.snapshot().player.track.clone().unwrap();
    assert!(
        matches!(rig.asked().last(), Some(Command::Ask(Question::Details(id))) if *id == song.id)
    );
    rig.engine.change(|now| {
        let question = Question::Details(song.id.clone());
        let mut facts = (*now.facts).clone();
        let mut known = facts
            .values()
            .find_map(|answer| match &**answer {
                Loadable::Ready(Fact::Details(known)) => Some((**known).clone()),
                _ => None,
            })
            .expect("no details");
        known.rating = Some(4);
        facts.insert(
            question,
            Loadable::Ready(Fact::Details(known.into())).into(),
        );
        now.facts = facts.into();
    });
    rig.wait(0.2);
    // The line that is chosen is filled.
    let fills = [4, 5, 3].map(|stars| rig.find(&format!("stars {stars}")).effective_fill);
    assert!(fills[0] != fills[1] && fills[1] == fills[2], "{fills:?}");
    rig.click("stars 2");
    let asked = rig.asked();
    assert_eq!(asked.first(), Some(&Command::Edit(Edit::Rate(song, 2))));
}

/// A server cannot take a deletion back, so it is asked for; and it takes its own songs only.
#[test]
fn playlists_on_a_server_are_theirs() {
    let mut rig = Rig::new(State::Server, WIDE);
    let list = rig
        .engine
        .snapshot()
        .sources
        .server
        .playlists
        .first()
        .cloned()
        .unwrap();
    let row = format!("Subsonic list OnlinePlaylist {}", list.id.id);
    rig.click("rail Library");
    rig.wait(0.5);
    rig.click("source Subsonic");
    rig.wait(0.6);
    rig.asked();
    let (x, y) = rig.place(&row);
    rig.runtime().secondary_down(x, y);
    rig.runtime().secondary_up(x, y);
    rig.wait(0.5);
    rig.click("menu delete");
    rig.wait(0.5);
    assert_eq!(rig.asked(), []);
    rig.click("yes");
    let wanted = Command::Edit(Edit::DeletePlaylist(list.id.clone()));
    assert_eq!(rig.asked(), [wanted]);

    // A new one is made from the menu of its page, or for a song.
    let named = |rig: &mut Rig, press: &str, tracks: Vec<Arc<Track>>| {
        rig.click(press);
        rig.wait(0.5);
        rig.asked();
        rig.typed(" Evenings ");
        rig.key(Key::Enter);
        let title = "Evenings".into();
        let wanted = Command::Edit(Edit::CreateServerPlaylist { title, tracks });
        assert_eq!(rig.asked(), [wanted]);
    };
    let mut menu = Rig::named("server-menu", WIDE);
    named(&mut menu, "menu new there", Vec::new());

    // The song that is on is the server's, and one of the catalogue is not.
    let pick = format!("pick OnlinePlaylist {}", list.id.id);
    for source in [Source::Subsonic, Source::YouTube] {
        let mut rig = Rig::new(State::Server, WIDE);
        rig.engine.change(|now| {
            let mut player = (*now.player).clone();
            let mut track = (**player.track.as_ref().unwrap()).clone();
            track.source = source;
            player.track = Some(track.into());
            now.player = player.into();
        });
        rig.wait(0.2);
        let (x, y) = rig.place("player");
        rig.runtime().secondary_down(x, y);
        rig.runtime().secondary_up(x, y);
        rig.wait(0.5);
        rig.click("menu add");
        rig.wait(0.5);
        assert!(rig.has("pick"));
        assert_eq!(rig.has(&pick), source == Source::Subsonic, "{source:?}");
        if source == Source::Subsonic {
            let track = rig.engine.snapshot().player.track.clone().unwrap();
            named(&mut rig, "pick new there", vec![track]);
        }
    }
}

#[test]
fn a_source_that_does_not_answer_is_asked_again() {
    let mut rig = Rig::named("cider-absent", WIDE);
    rig.asked();
    assert!(says(&mut rig, "Cider does not answer"));
    rig.click("try again");
    let again = Command::ConnectCider {
        address: None,
        token: None,
    };
    assert_eq!(rig.asked(), [again]);
}

#[test]
fn a_search_looks_where_it_was_begun() {
    let mut rig = Rig::named("files", WIDE);
    rig.click("find here");
    rig.wait(0.5);
    assert_eq!(rig.focus().as_deref(), Some("search"));
    turned(&rig);
    rig.typed("glass");
    rig.wait(0.6);
    let find = PageRequest::Find {
        source: Source::Local,
        query: "glass".into(),
        filter: SearchFilter::All,
    };
    assert!(turned(&rig).contains(&format!("open {find:?}")));
    assert!(says(&mut rig, "Glasshouse"), "nothing was found");
    // The same words elsewhere, by one press.
    rig.click("search in YouTube");
    rig.wait(0.3);
    let search = PageRequest::Search {
        query: "glass".into(),
        filter: SearchFilter::All,
    };
    assert!(turned(&rig).contains(&format!("open {search:?}")));
    // With one place there is nothing to choose.
    let mut rig = Rig::named("results", WIDE);
    assert!(!rig.has("search places"));
}

/// Why a song cannot be played is said wherever the song is, and to its last word.
#[test]
fn a_song_that_cannot_be_played_says_why_in_every_list() {
    const WHY: &str = "The file is missing";
    let song = sung_testkit::track(1);
    let told = |rig: &mut Rig, row: &str| {
        let row = rig.find(row);
        assert!(row.label.is_some_and(|name| name.contains(WHY)));
        assert!(rig.says(WHY));
    };
    for screen in [NARROW, WIDE] {
        for scene in ["queue", "album"] {
            let mut rig = Rig::named(scene, screen);
            assert!(!rig.says(WHY));
            rig.engine.change(|now| {
                let mut gone = (*now.sources.files.gone).clone();
                gone.insert(song.id.clone(), Arc::clone(&song));
                Arc::make_mut(&mut now.sources).files.gone = Arc::new(gone);
            });
            rig.wait(0.5);
            let row = match scene {
                "queue" if rig.has("page queue 2") => "page queue 2".to_owned(),
                "queue" => "queue 2".to_owned(),
                _ => format!("song {}", song.id.0),
            };
            told(&mut rig, &row);
        }
    }
}

/// After every start a server is still being reached. Nobody knows yet that its songs cannot be
/// played, and those that are kept can.
#[test]
fn songs_are_not_refused_while_their_server_is_being_reached() {
    for (link, refused) in [
        (Link::Ready, false),
        (Link::Connecting, false),
        (Link::Absent, true),
        (Link::Refused, true),
    ] {
        for screen in [NARROW, WIDE] {
            let mut rig = Rig::named("server-album", screen);
            rig.engine.change(|now| {
                Arc::make_mut(&mut now.sources).server.link = link.clone();
            });
            rig.wait(0.5);
            let rows = rig.elements().into_iter().filter(|el| {
                let key = el.key.as_deref().unwrap_or_default();
                key.starts_with("song ") && !key.contains('/')
            });
            let names: Vec<_> = rows.filter_map(|row| row.label).collect();
            assert_ne!(names, Vec::<String>::new());
            for name in names {
                let told = name.contains("is not connected");
                assert_eq!(told, refused, "{link:?}: {name}");
            }
        }
    }
}
