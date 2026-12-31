//! Changes to the library and what can be taken back, queues that are put away, questions about
//! what was heard, and what is kept on the disk.

use std::sync::Arc;
use std::time::Duration;

use sung_model::{
    Appearance, Backdrop, Clearing, CollectionId, Colour, Command, Crossfeed, Desk, DeskChoice,
    Edit, Fact, Finds, Fitted, FolderEdit, Keys, Layout, LightUp, LineSpace, Loadable, Looks,
    Loudness, MiniShape, Need, NoticeKind, OwnTone, PageBody, PageRequest, Quality, Question, Room,
    Rules, Scene, Season, ServerQuality, Setting, Settings, Shaping, Shortcut, Snapshot, Span,
    Staged, Staging, StartPage, Status, Unwanted,
};

use crate::rig::{Rig, current, position, queued, texts, track};

const SECOND: Duration = Duration::from_secs(1);

fn songs(now: &Snapshot, id: &CollectionId) -> Vec<String> {
    match now.collection(id) {
        Some(Loadable::Ready(PageBody::Playlist(list))) => list
            .tracks
            .iter()
            .map(|song| song.id.0.to_string())
            .collect(),
        _ => Vec::new(),
    }
}

fn open_list(rig: &mut Rig, ids: &[&str]) -> CollectionId {
    rig.send(Command::Edit(Edit::CreatePlaylist {
        title: "Mine".into(),
        tracks: ids.iter().map(|id| track(id)).collect(),
    }));
    let now = rig.until(|now| now.library.playlists.len() == 1);
    let id = now.library.playlists[0].id.clone();
    rig.send(Command::Open(PageRequest::Collection(id.clone())));
    rig.until(|now| songs(now, &id) == ids);
    id
}

#[test]
fn songs_that_are_there_already_are_offered_again() {
    let mut rig = Rig::new();
    let id = open_list(&mut rig, &["tone-1", "tone-2"]);
    rig.send(Command::Edit(Edit::AddToPlaylist {
        id: id.clone(),
        tracks: ["tone-2", "tone-3", "tone-4"].map(track).to_vec(),
    }));
    let now = rig.until(|now| songs(now, &id).len() == 4 && !now.notices.is_empty());
    assert_eq!(texts(&now), ["Added 2 songs to “Mine”"]);
    let notice = now.notices[0].clone();
    assert_eq!(notice.kind, NoticeKind::Undoable);
    let offer = notice.offer.unwrap();
    assert_eq!(&*offer.label, "Add again");
    rig.send(*offer.command);
    let after = ["tone-1", "tone-2", "tone-3", "tone-4", "tone-2"];
    rig.until(|now| songs(now, &id) == after);
    // Each step back is one change.
    rig.send(Command::Undo);
    rig.until(|now| songs(now, &id) == after[..4]);
    rig.send(Command::Undo);
    rig.until(|now| songs(now, &id) == after[..2]);
    // Nothing was added, so there is nothing to undo but the offer.
    rig.send(Command::Edit(Edit::AddToPlaylist {
        id: id.clone(),
        tracks: vec![track("tone-1")],
    }));
    let wanted = "It is in “Mine” already";
    let now = rig.until(|now| texts(now).last() == Some(&wanted));
    let last = now.notices.last().unwrap();
    assert_eq!(last.kind, NoticeKind::Done);
    assert!(last.offer.is_some());
}

#[test]
fn many_rows_go_and_come_back_as_one() {
    let mut rig = Rig::new();
    let ids = ["tone-1", "tone-2", "tone-3", "tone-4"];
    let id = open_list(&mut rig, &ids);
    let rows = |places: &[usize]| {
        let rows = places.iter();
        rows.map(|at| (*at, track(ids[*at]).id.clone())).collect()
    };
    rig.send(Command::Edit(Edit::MoveRows {
        id: id.clone(),
        rows: rows(&[2, 3]),
        to: 0,
    }));
    rig.until(|now| songs(now, &id) == ["tone-3", "tone-4", "tone-1", "tone-2"]);
    rig.send(Command::Undo);
    rig.until(|now| songs(now, &id) == ids);
    rig.send(Command::Edit(Edit::RemoveRows {
        id: id.clone(),
        rows: rows(&[0, 2]),
    }));
    let now = rig.until(|now| songs(now, &id).len() == 2 && !now.notices.is_empty());
    assert_eq!(texts(&now), ["Removed 2 songs from “Mine”"]);
    // What it was before is there to be looked up as well.
    let question = Question::Versions(id.clone());
    rig.send(Command::Ask(question.clone()));
    let versions = |now: &Snapshot| match now.fact(&question) {
        Some(Loadable::Ready(Fact::Versions(all))) => all.to_vec(),
        _ => Vec::new(),
    };
    let now = rig.until(|now| versions(now).len() == 1);
    let before = versions(&now)[0].clone();
    assert_eq!(before.songs, 4);
    rig.send(Command::Edit(Edit::RestoreVersion {
        id: id.clone(),
        version: before.id,
    }));
    rig.until(|now| songs(now, &id) == ids && versions(now).len() == 2);
    rig.send(Command::Undo);
    rig.until(|now| songs(now, &id).len() == 2 && versions(now).len() == 1);
    rig.send(Command::Unask(question));
    rig.until(|now| now.facts.is_empty());
}

#[test]
fn likes_come_back_in_their_order() {
    let mut rig = Rig::new();
    let ids = ["tone-1", "tone-2", "tone-3"];
    rig.send(Command::Edit(Edit::LikeAll(ids.map(track).to_vec(), true)));
    let liked = |now: &Snapshot| {
        let songs = now.library.liked.iter();
        songs.map(|song| song.id.0.to_string()).collect::<Vec<_>>()
    };
    rig.until(|now| liked(now) == ids);
    let two = [ids[0], ids[1]].map(track).to_vec();
    rig.send(Command::Edit(Edit::LikeAll(two, false)));
    let now = rig.until(|now| liked(now) == ids[2..] && now.notices.len() == 2);
    assert_eq!(texts(&now)[1], "Removed 2 songs from Liked songs");
    rig.send(Command::Undo);
    rig.until(|now| liked(now) == ids);
}

#[test]
fn a_queue_that_was_put_away_goes_on_where_it_was() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    rig.play_from(&["tone-1", "long-1", "tone-2"], 1);
    rig.until_playing("long-1");
    rig.send(Command::Set(Setting::Speed(150)));
    rig.send(Command::Seek(20 * SECOND));
    rig.until(|now| position(now) > 20 * SECOND);
    rig.send(Command::SaveSession("Evening".into()));
    let now = rig.until(|now| now.library.sessions.len() == 1);
    let session = now.library.sessions[0].clone();
    assert_eq!((&*session.name, session.songs), ("Evening", 3));
    rig.send(Command::Set(Setting::Speed(100)));
    rig.play(&["long-2", "long-3"]);
    rig.until_playing("long-2");
    rig.send(Command::OpenSession(session.id));
    let now = rig.until_playing("long-1");
    assert_eq!(queued(&now), ["tone-1", "long-1", "tone-2"]);
    assert_eq!(now.settings.speed, 150);
    let at = position(&now);
    assert!(at >= 20 * SECOND && at < 25 * SECOND, "{at:?}");
    // The queue it replaced is not lost.
    rig.send(Command::Undo);
    let now = rig.until_playing("long-2");
    assert_eq!(queued(&now), ["long-2", "long-3"]);
    rig.send(Command::UpdateSession(session.id));
    rig.until(|now| now.library.sessions[0].songs == 2);
    rig.send(Command::RenameSession(session.id, "Morning".into()));
    rig.until(|now| &*now.library.sessions[0].name == "Morning");
    rig.send(Command::DeleteSession(session.id));
    rig.until(|now| now.library.sessions.is_empty());
}

#[test]
fn what_was_heard_counts_while_somebody_looks() {
    let mut rig = Rig::new();
    let question = Question::Statistics(Span::Week);
    let plays = |now: &Snapshot| match now.fact(&question) {
        Some(Loadable::Ready(Fact::Statistics(all))) => Some(all.plays),
        _ => None,
    };
    rig.send(Command::Ask(question.clone()));
    rig.until(|now| plays(now) == Some(0));
    for number in 1..3 {
        // The second time the history stays as it was.
        rig.play(&["tone-1"]);
        rig.until(|now| plays(now) == Some(number));
    }
    rig.send(Command::Clear(Clearing::Statistics));
    let now = rig.until(|now| plays(now) == Some(0));
    assert_eq!(now.library.history.len(), 1);
    rig.send(Command::Clear(Clearing::History));
    rig.until(|now| now.library.history.is_empty());
}

fn kept(now: &Snapshot) -> Option<usize> {
    match now.fact(&Question::Storage) {
        Some(Loadable::Ready(Fact::Storage(storage))) => Some(storage.song_count),
        _ => None,
    }
}

#[test]
fn songs_on_the_disk_are_counted_and_can_be_removed_while_one_plays() {
    let mut rig = Rig::new();
    rig.send(Command::Ask(Question::Storage));
    rig.until(|now| kept(now) == Some(0));
    for (number, id) in (1..).zip(["tone-1", "tone-2", "long-1"]) {
        rig.play(&[id]);
        rig.until_playing(id);
        rig.until(|now| kept(now) == Some(number));
    }
    rig.send(Command::Clear(Clearing::Songs));
    rig.until(|now| kept(now) == Some(1));
    // The one that plays goes on from any place.
    rig.send(Command::Seek(SECOND));
    let now = rig.until(|now| now.player.status == Status::Playing && position(now) >= SECOND);
    assert_eq!(current(&now), "long-1");
    assert_eq!(rig.downloads().len(), 3);
    rig.play(&["tone-1"]);
    rig.until_playing("tone-1");
    assert_eq!(rig.downloads().len(), 4);
}

#[test]
fn what_is_not_installed_is_told_when_somebody_asks() {
    let missing = |now: &Snapshot| match now.fact(&Question::Needs) {
        Some(Loadable::Ready(Fact::Needs(missing))) => Some(missing.to_vec()),
        _ => None,
    };
    let mut rig = Rig::new();
    rig.send(Command::Ask(Question::Needs));
    let now = rig.until(|now| missing(now).is_some());
    assert_eq!(missing(&now), Some(Vec::new()));
    rig.open_with(|parts| parts.python = "/no/python".into());
    rig.send(Command::Ask(Question::Needs));
    let now = rig.until(|now| missing(now).is_some());
    let without = [Need::Python, Need::Catalogue, Need::Addresses];
    assert_eq!(missing(&now), Some(without.to_vec()));
}

#[test]
fn no_song_is_kept_if_nobody_wants_that() {
    let mut rig = Rig::new();
    rig.send(Command::Ask(Question::Storage));
    rig.play(&["tone-1"]);
    rig.until(|now| kept(now) == Some(1));
    rig.send(Command::Set(Setting::KeptSongs(0)));
    rig.play(&["long-1", "tone-2", "tone-3", "tone-4"]);
    rig.until_playing("long-1");
    rig.send(Command::Next);
    rig.until_playing("tone-3");
    rig.until_playing("tone-4");
    // At most the one that plays, the one that follows, and the one before it.
    rig.until(|now| kept(now).is_some_and(|left| (1..=2).contains(&left)));
    rig.send(Command::Seek(Duration::ZERO));
    rig.until_playing("tone-4");
}

#[test]
fn the_details_of_a_song_follow_what_is_known() {
    let mut rig = Rig::new();
    let question = Question::Details(track("long-1").id.clone());
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    rig.send(Command::Ask(question.clone()));
    let about = |now: &Snapshot| match now.fact(&question) {
        Some(Loadable::Ready(Fact::Details(about))) => Some((**about).clone()),
        _ => None,
    };
    let now = rig.until(|now| about(now).is_some_and(|about| about.size.is_some()));
    let first = about(&now).unwrap();
    assert!(first.sound.codec.is_some() && first.file.is_none());
    rig.send(Command::Trim(track("long-1").id.clone(), 3.0));
    rig.until(|now| about(now).is_some_and(|about| about.trim > 2.9));
    let nobody = Question::Details(sung_model::TrackId("nobody".into()));
    rig.send(Command::Ask(nobody.clone()));
    rig.until(|now| matches!(now.fact(&nobody), Some(Loadable::Failed(_))));
}

/// Each start keeps the settings it begins with, and going back to them keeps those of now. The way
/// out of the network stays, and no song is deleted for want of room.
#[test]
fn settings_of_earlier_come_back() {
    let mut rig = Rig::new();
    let first = rig.until(|now| now.kept_settings.len() == 1);
    rig.send(Command::Set(Setting::Desk(DeskChoice::Stars(true))));
    let way = DeskChoice::Proxy(Some("10.0.0.2:80".into()));
    rig.send(Command::Set(Setting::Desk(way)));
    rig.send(Command::Set(Setting::KeptSongs(16_384)));
    rig.until(|now| now.settings.desk.stars && now.settings.kept_songs == 16_384);
    rig.send(Command::SettingsOf(first.kept_settings[0]));
    let now = rig.until(|now| now.kept_settings.len() == 2);
    assert!(!now.settings.desk.stars && now.settings.welcomed);
    let way = now.settings.desk.proxy.as_deref();
    assert_eq!(
        (way, now.settings.kept_songs),
        (Some("http://10.0.0.2:80"), 16_384)
    );
    let there = &now.kept_settings;
    assert_eq!(there[1], first.kept_settings[0]);
    rig.send(Command::SettingsOf(there[0]));
    rig.until(|now| now.settings.desk.stars);
    // One that is not there changes nothing and says so.
    rig.send(Command::SettingsOf(1));
    let now = rig.until(|now| {
        let mut notices = now.notices.iter();
        notices.any(|notice| notice.kind == NoticeKind::Problem)
    });
    assert!(now.settings.desk.stars);
}

/// Power is saved while the computer says it runs on its battery, and only if that is wished for.
#[test]
fn power_is_saved_on_a_battery_if_that_is_wished_for() {
    let mut rig = Rig::new();
    rig.send(Command::OnBattery(true));
    assert!(!rig.until(|now| now.on_battery).saves_power());
    rig.send(Command::Set(Setting::Desk(DeskChoice::SavePower(true))));
    rig.until(Snapshot::saves_power);
    rig.send(Command::OnBattery(false));
    rig.until(|now| !now.saves_power());
}

/// Every option as nobody has it who chose nothing. It names all of them, so that one that is new
/// does not go without a word on whether it goes back.
fn all_chosen() -> Settings {
    let list = Layout {
        grid: Some(true),
        ..Layout::default()
    };
    let mut keys = Keys::default();
    keys.choose(Shortcut::PlayPause, &["Ctrl+K".parse().unwrap()]);
    let titles = |title: &str| Arc::from([Arc::from(title)]);
    let tone = [4, 0, 0, 0, 0, 0, 0, 0, 0, -4];
    let crossfeed = Crossfeed::Wide;
    Settings {
        appearance: Appearance::Dark,
        glass: 10,
        transparency: 35,
        reduce_motion: true,
        high_contrast: true,
        interface_size: Some(125),
        language: sung_language::Language::Spanish,
        font: Some("DejaVu Sans".into()),
        colour: Colour::Cover,
        compact: true,
        layouts: Arc::new([("albums".into(), list)].into()),
        side_width: 400,
        start: StartPage::Files,
        home_order: titles("Pinned"),
        home_hidden: titles("Mixes"),
        moving_covers: false,
        album_covers: false,
        visualiser: true,
        notifications: true,
        autoplay: false,
        quality: Quality::Saver,
        even_loudness: false,
        speed: 125,
        keep_pitch: false,
        crossfade: 4,
        sleep_fade: false,
        resume_long: false,
        pause_on_disconnect: true,
        volume_step: 2,
        kept_songs: 4096,
        online_lyrics: false,
        lyrics_size: 30,
        lyrics_hide_sung: true,
        lyrics_poster: true,
        server_quality: ServerQuality::Low,
        server_reports: false,
        watch_folders: false,
        output: Some("the desk".into()),
        welcomed: true,
        desk: Desk {
            keys: Arc::new(keys),
            background: !Settings::default().desk.background,
            ask_closing: true,
            awake: true,
            save_power: true,
            discord: true,
            stars: true,
            mark_explicit: true,
            bare_export: true,
            proxy: Some("socks5://10.0.0.2:1080".into()),
        },
        sound: Shaping {
            outlets: Arc::new([("the desk".into(), Fitted { tone, crossfeed })].into()),
            own: Arc::new([OwnTone {
                name: "Kitchen".into(),
                tone,
            }]),
            room: Room::Hall,
            room_depth: 10,
            singer: true,
            singer_depth: 20,
            by_ear: true,
            loudness: Loudness::Loud,
            highest: 80,
            facts: true,
        },
        stage: Staging {
            scene: Scene::Wide,
            backdrop: Backdrop::Picture,
            picture: Some("/pictures/one.jpg".into()),
            shade: 60,
            softness: 30,
            strength: 70,
            everywhere: true,
            season: Season::Snow,
            mini: MiniShape::Strip,
            mini_sizes: [125; 4],
            mini_moves: true,
            lively_wave: true,
            glow: true,
            flights: false,
            fill: true,
            bold_text: true,
            focus_ring: true,
            recent_colours: Arc::new([0x0012_3456]),
        },
        finds: Finds {
            country: "JP".into(),
            looks: Looks {
                light_up: LightUp::Words,
                centred: true,
                fade: true,
                times: true,
                latin: true,
                voices: true,
                follow: true,
                light: true,
                rise: true,
                space: LineSpace::Wide,
            },
            plays: true,
            lift: true,
        },
    }
}

/// All options go back at once, and nothing else does: not what a person made, not the way out of
/// their network, and no song is deleted because there is less room.
#[test]
fn every_option_goes_back_to_the_usual_and_nothing_else_does() {
    let chosen = all_chosen();
    let (told, usual) = (
        serde_json::to_value(&chosen).unwrap(),
        serde_json::to_value(Settings::default()).unwrap(),
    );
    for of in ["", "/desk", "/sound", "/finds", "/finds/looks", "/stage"] {
        for (name, value) in told.pointer(of).unwrap().as_object().unwrap() {
            let same = usual.pointer(of).unwrap().get(name) == Some(value);
            assert_eq!(same, name == "welcomed", "{name} is not chosen here");
        }
    }

    let mut rig = Rig::new();
    let list = open_list(&mut rig, &["tone-1", "tone-2"]);
    for edit in [
        Edit::Like(track("tone-1"), true),
        Edit::Rate(track("tone-2"), 4),
        Edit::Avoid(Unwanted::Song(track("tone-3")), true),
        Edit::Folder(FolderEdit::New("Evening".into(), Some(list.id))),
        Edit::SaveSmart {
            id: None,
            title: "Rule".into(),
            rules: Rules::default(),
        },
    ] {
        rig.send(Command::Edit(edit));
    }
    let music = tempfile::tempdir().unwrap();
    rig.send(Command::AddFolder(music.path().to_path_buf()));
    let file = music.path().join("library.json");
    let text = serde_json::json!({"sung": 1, "settings": told}).to_string();
    std::fs::write(&file, text).unwrap();
    rig.send(Command::Import(file));
    rig.until(|now| now.settings.glass == chosen.glass);
    rig.send(Command::Set(Setting::InterfaceSize(chosen.interface_size)));
    rig.send(Command::Set(Setting::Output(chosen.output.clone())));
    rig.send(Command::Set(Setting::Welcomed(true)));
    // Those two are nothing a file brings.
    let way = DeskChoice::Proxy(chosen.desk.proxy.clone());
    rig.send(Command::Set(Setting::Desk(way)));
    let picture = Staged::Picture(chosen.stage.picture.clone());
    rig.send(Command::Set(Setting::Stage(picture)));
    let before = rig.until(|now| {
        let own = &now.library;
        let there = own.smart.len() == 1 && own.stars.len() == 1 && own.folders.len() == 1;
        *now.settings == chosen && there && now.sources.files.folders.len() == 1
    });

    rig.send(Command::UsualSettings);
    let after = rig.until(|now| *now.settings != chosen);
    let mut usual = Settings {
        kept_songs: chosen.kept_songs,
        ..Settings::default()
    };
    usual.desk.proxy.clone_from(&chosen.desk.proxy);
    usual.sound.own = Arc::clone(&chosen.sound.own);
    assert_eq!(*after.settings, usual);
    assert_eq!(after.library, before.library);
    let folders = |now: &Snapshot| -> Vec<_> {
        let all = now.sources.files.folders.iter();
        all.map(|folder| folder.path.to_path_buf()).collect()
    };
    assert_eq!(folders(&after), [sung_files::plain_name(music.path())]);
    assert_eq!(after.sources.server, before.sources.server);

    // Those from before are among the earlier ones, and there is the way back in the notice.
    let kept = before.kept_settings.len();
    let now = rig.until(|now| now.kept_settings.len() == kept + 1);
    let mut told = now.notices.iter();
    let told =
        told.find(|notice| notice.kind == NoticeKind::Undoable && notice.text.contains("usual"));
    assert!(told.is_some(), "{:?}", now.notices);
    rig.send(Command::Undo);
    let now = rig.until(|now| *now.settings == chosen);
    assert_eq!(now.library, before.library);
    rig.send(Command::UsualSettings);
    rig.until(|now| *now.settings == usual);
    rig.send(Command::SettingsOf(now.kept_settings[0]));
    rig.until(|now| *now.settings == chosen);

    // With as many or fewer kept than usual there is room for as many as usual.
    for (kept, then) in [(0, 1024), (1024, 1024), (16_384, 16_384)] {
        let mut less = Settings::default();
        less.apply(Setting::KeptSongs(kept));
        assert_eq!(less.usual().kept_songs, then);
    }
}
