//! Lists that are longer than what comes first, matches in the library, and links.

use std::collections::HashSet;
use std::time::Duration;

use sung_model::{
    CollectionId, CollectionKind, Command, Edit, Loadable, More, PageBody, PageRequest, Playlist,
    SearchFilter, SearchResults, Snapshot,
};

use crate::rig::{Rig, album, queued, texts, track};

fn long() -> CollectionId {
    CollectionId {
        kind: CollectionKind::OnlinePlaylist,
        id: "PLlong".into(),
    }
}

fn playlist<'a>(now: &'a Snapshot, id: &CollectionId) -> Option<&'a Playlist> {
    match now.collection(id) {
        Some(Loadable::Ready(PageBody::Playlist(playlist))) => Some(playlist),
        _ => None,
    }
}

fn results<'a>(now: &'a Snapshot, request: &PageRequest) -> Option<&'a SearchResults> {
    match now.page(request) {
        Some(Loadable::Ready(PageBody::Search(results))) => Some(results),
        _ => None,
    }
}

fn wanted() -> Vec<String> {
    (0..250).map(|number| format!("tone-l{number}")).collect()
}

#[test]
fn a_long_playlist_plays_at_once_and_all_of_it() {
    let mut rig = Rig::new();
    rig.listener.set_speed(1);
    let request = PageRequest::Collection(long());
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| playlist(now, &long()).is_some());
    let first = playlist(&now, &long()).unwrap();
    assert_eq!((first.tracks.len(), first.more), (100, More::There));
    // A row of it, as it is on the screen.
    rig.send(Command::Play {
        tracks: first.tracks.to_vec(),
        start: 3,
        origin: sung_model::Origin::Collection,
    });
    // It does not wait for the rest, which is here before the sound on a busy machine.
    let now = rig.until_playing("tone-l3");
    assert!(matches!(queued(&now).len(), 100 | 250));
    let now = rig.until(|now| now.queue.items.len() > 100);
    assert_eq!(queued(&now), wanted());
    assert_eq!(now.queue.current, Some(3));
    // The page itself goes on when somebody gets to its end.
    assert_eq!(playlist(&now, &long()).unwrap().tracks.len(), 100);
    rig.send(Command::More(request));
    rig.until(|now| playlist(now, &long()).unwrap().more == More::Coming);
    let now = rig.until(|now| playlist(now, &long()).unwrap().more == More::End);
    let all = playlist(&now, &long()).unwrap().tracks.iter();
    let all: Vec<_> = all.map(|track| track.id.0.to_string()).collect();
    assert_eq!(all, wanted());
}

#[test]
fn a_long_playlist_is_shuffled_as_a_whole() {
    let mut rig = Rig::new();
    rig.send(Command::PlayCollection {
        id: long(),
        shuffle: true,
    });
    let now = rig.until(|now| now.queue.items.len() == 250);
    let order = queued(&now);
    let there: HashSet<_> = order.iter().copied().collect();
    assert_eq!(there.len(), 250);
    // Of the songs that came later some are among the first, and the other way round.
    let late = |id: &&str| id[6..].parse::<u32>().unwrap() >= 100;
    assert!(order[now.queue.current.unwrap() + 1..60].iter().any(late));
    assert!(!order[190..].iter().all(late));
    rig.send(Command::Shuffle(false));
    rig.until(|now| queued(now) == wanted());
}

#[test]
fn the_rest_of_a_playlist_does_not_come_into_another_queue() {
    let mut rig = Rig::new();
    rig.send(Command::PlayCollection {
        id: long(),
        shuffle: false,
    });
    rig.until(|now| now.queue.items.len() == 100);
    rig.play(&["long-1"]);
    rig.until_playing("long-1");
    // It would have come by now.
    rig.pass(Duration::from_millis(1_800));
    assert_eq!(queued(&rig.now()), ["long-1"]);
}

#[test]
fn a_search_goes_on_without_saying_anything_twice() {
    let mut rig = Rig::new();
    let request = PageRequest::Search {
        query: "many".into(),
        filter: SearchFilter::Songs,
    };
    rig.send(Command::Open(request.clone()));
    let now = rig.until(|now| results(now, &request).is_some());
    let first = results(&now, &request).unwrap();
    assert_eq!((first.tracks.len(), first.more), (40, More::There));
    let mut sizes = Vec::new();
    while results(&rig.now(), &request).unwrap().more == More::There {
        let before = results(&rig.now(), &request).unwrap().tracks.len();
        rig.send(Command::More(request.clone()));
        let now = rig.until(|now| {
            let found = results(now, &request).unwrap();
            found.more != More::Coming && found.tracks.len() > before
        });
        sizes.push(results(&now, &request).unwrap().tracks.len());
    }
    assert_eq!(sizes, [79, 89]);
}

#[test]
fn ones_own_music_is_found_while_typing_and_the_list_stays_right() {
    let mut rig = Rig::new();
    let own = |words: &str| PageRequest::Own {
        query: words.into(),
    };
    rig.send(Command::Edit(Edit::Like(track("night-1"), true)));
    rig.send(Command::Edit(Edit::CreatePlaylist {
        title: "All Night".into(),
        tracks: vec![track("day-1")],
    }));
    rig.until(|now| now.library.playlists.len() == 1);
    rig.send(Command::Open(own("NIGHT")));
    let now = rig.until(|now| now.page(&own("NIGHT")).is_some());
    // It never was on its way, and nobody was asked.
    let found = results(&now, &own("NIGHT")).unwrap();
    assert_eq!((found.tracks.len(), found.playlists.len()), (1, 1));
    assert_eq!(&*found.tracks[0].id.0, "night-1");
    rig.send(Command::Edit(Edit::Like(track("night-2"), true)));
    rig.until(|now| results(now, &own("NIGHT")).unwrap().tracks.len() == 2);
    rig.send(Command::Close(own("NIGHT")));
    rig.until(|now| now.pages.is_empty());
}

#[test]
fn a_playlist_that_fills_itself_follows_what_is_liked() {
    let mut rig = Rig::new();
    let rules = sung_model::Rules {
        title: "tone".into(),
        ..sung_model::Rules::default()
    };
    rig.send(Command::Edit(Edit::SaveSmart {
        id: None,
        title: "Tones".into(),
        rules: rules.clone(),
    }));
    let now = rig.until(|now| now.library.smart.len() == 1);
    let id = now.library.smart[0].id.clone();
    rig.send(Command::Open(PageRequest::Collection(id.clone())));
    rig.until(|now| playlist(now, &id).is_some_and(|list| list.tracks.is_empty()));
    rig.send(Command::Edit(Edit::Like(track("tone-1"), true)));
    rig.send(Command::Edit(Edit::Like(track("other"), true)));
    rig.until(|now| playlist(now, &id).is_some_and(|list| list.tracks.len() == 1));
    // Its rules are taken back as any other change is.
    rig.send(Command::Edit(Edit::SaveSmart {
        id: Some(id.clone()),
        title: "Others".into(),
        rules: sung_model::Rules {
            title: "oth".into(),
            ..rules
        },
    }));
    let title = |now: &Snapshot| now.library.smart[0].title.to_string();
    rig.until(|now| {
        title(now) == "Others" && &*playlist(now, &id).unwrap().tracks[0].id.0 == "other"
    });
    rig.send(Command::Undo);
    rig.until(|now| {
        title(now) == "Tones" && &*playlist(now, &id).unwrap().tracks[0].id.0 == "tone-1"
    });
}

#[test]
fn a_link_plays_between_the_songs_of_the_queue() {
    let mut rig = Rig::new();
    rig.play(&["long-1", "long-2"]);
    rig.until_playing("long-1");
    rig.send(Command::PlayLink("long-9".into()));
    let now = rig.until_playing("long-9");
    assert_eq!(queued(&now), ["long-1", "long-9", "long-2"]);
    rig.send(Command::PlayLink("gone-1".into()));
    let now = rig.until(|now| !now.notices.is_empty());
    assert_eq!(texts(&now), ["Could not play it: it is not available"]);
    assert_eq!(queued(&now).len(), 3);
    // A pasted address is no search to remember, words are.
    for query in ["https://youtu.be/dQw4w9WgXcQ", "tone-1"] {
        let request = PageRequest::Search {
            query: query.into(),
            filter: SearchFilter::Songs,
        };
        rig.send(Command::Open(request.clone()));
        rig.until(|now| results(now, &request).is_some());
        rig.send(Command::PlayNext(vec![track("tone-1")]));
        rig.send(Command::Close(request));
    }
    let now = rig.until(|now| !now.library.searches.is_empty());
    assert_eq!(&*now.library.searches, ["tone-1".into()]);
}

#[test]
fn an_album_tells_the_year_and_the_place_of_its_songs() {
    let mut rig = Rig::new();
    let question = sung_model::Question::Details(track("x-2").id.clone());
    rig.send(Command::PlayCollection {
        id: album("MPREb_x"),
        shuffle: false,
    });
    rig.until_playing("x-0");
    let now = rig.now();
    rig.send(Command::Edit(Edit::Like(
        now.queue.items[2].track.clone(),
        true,
    )));
    rig.send(Command::Ask(question.clone()));
    let now = rig.until(|now| {
        matches!(now.fact(&question), Some(Loadable::Ready(sung_model::Fact::Details(about)))
            if about.tags.year.is_some())
    });
    let Some(Loadable::Ready(sung_model::Fact::Details(about))) = now.fact(&question) else {
        panic!("no details");
    };
    assert_eq!((about.tags.year, about.tags.number), (Some(2001), Some(3)));
    assert_eq!(&*about.track.title, "X-2");
}
