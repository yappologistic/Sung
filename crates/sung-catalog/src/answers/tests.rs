//! Whatever the site says, there is an answer or an error, and never a row that is not in what it
//! said.

use std::collections::HashSet;
use std::fs;

use sung_model::{Art, Collection, CollectionKind, Track};
use sung_testkit::Dice;

use serde_json::json;

use super::*;

/// The real answers in `tests/answers`, by name.
fn real() -> Vec<(String, Value)> {
    let place = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/answers");
    let mut answers = Vec::new();
    for file in fs::read_dir(place).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_some_and(|end| end == "json") {
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            answers.push((name, crate::lean::read(&fs::read(path).unwrap()).unwrap()));
        }
    }
    answers.sort_by(|one, other| one.0.cmp(&other.0));
    assert!(answers.len() > 15);
    answers
}

/// Every value in an answer, by its address.
fn places(value: &Value, place: &mut String, all: &mut Vec<String>) {
    all.push(place.clone());
    let length = place.len();
    let mut inside = |name: &str, value: &Value| {
        place.push('/');
        place.push_str(&name.replace('~', "~0").replace('/', "~1"));
        places(value, place, all);
        place.truncate(length);
    };
    match value {
        Value::Array(list) => {
            for (at, value) in list.iter().enumerate() {
                inside(&at.to_string(), value);
            }
        }
        Value::Object(fields) => {
            for (name, value) in fields {
                inside(name, value);
            }
        }
        _ => {}
    }
}

/// Something of another kind, or almost the same.
fn odd(dice: &mut Dice, was: &Value) -> Value {
    match dice.below(13) {
        0 => Value::Null,
        1 => Value::Bool(true),
        2 => json!(-1),
        3 => json!(1e300),
        4 => json!(""),
        5 => json!("\u{2022}"),
        6 => json!("99999999999999999999:99999999999999999999:99"),
        7 => json!([]),
        8 => json!({}),
        9 => json!([was]),
        10 => json!({"runs": [{"text": was}]}),
        11 => json!("/somebody/a.png"),
        _ => json!("MPRE\u{1f3b5}"),
    }
}

fn spoil(dice: &mut Dice, answer: &mut Value) {
    for _ in 0..=dice.below(4) {
        let mut all = Vec::new();
        places(answer, &mut String::new(), &mut all);
        let place = &all[dice.below(all.len())];
        let (parent, name) = place.rsplit_once('/').unwrap_or_default();
        let is_gone = dice.below(3) == 0;
        match answer.pointer_mut(parent) {
            Some(Value::Object(fields)) if is_gone => {
                fields.remove(name);
            }
            Some(Value::Array(list)) if is_gone => {
                if let Ok(at) = name.parse::<usize>()
                    && at < list.len()
                {
                    list.remove(at);
                }
            }
            _ => {
                if let Some(value) = answer.pointer_mut(place) {
                    *value = odd(dice, value);
                }
            }
        }
    }
}

/// Every text in an answer.
fn texts<'a>(value: &'a Value, all: &mut HashSet<&'a str>) {
    match value {
        Value::String(text) => {
            all.insert(text);
        }
        Value::Array(list) => list.iter().for_each(|value| texts(value, all)),
        Value::Object(fields) => fields.values().for_each(|value| texts(value, all)),
        _ => {}
    }
}

/// Rows whose ids and titles the site did say, each of the kind its id is of.
struct Said<'a>(HashSet<&'a str>);

impl Said<'_> {
    /// A picture is one that the site named, and never a file on this computer.
    fn has_art(&self, art: Option<&Art>) {
        let is_theirs = |art: &Art| art.0.starts_with("http") && self.0.contains(&*art.0);
        assert!(art.is_none_or(is_theirs), "{art:?}");
    }

    fn has_songs(&self, songs: &[Arc<Track>]) {
        for song in songs {
            assert!(self.0.contains(&*song.id.0) && self.0.contains(&*song.title));
            for artist in &song.artists {
                assert!(self.0.contains(&*artist.name), "{artist:?}");
                assert!(artist.id.as_ref().is_none_or(|id| self.0.contains(&**id)));
            }
            self.has_art(song.art.as_ref());
        }
    }

    fn has_groups(&self, groups: &[Collection]) {
        for group in groups {
            let id = &*group.id.id;
            assert!(!id.is_empty() && self.0.contains(&*group.title));
            self.has_art(group.art.as_ref());
            match group.id.kind {
                CollectionKind::Album => assert!(id.starts_with("MPRE") && self.0.contains(id)),
                CollectionKind::Artist => assert!(self.0.contains(id)),
                _ => assert!(self.0.contains(id) || self.0.contains(&*format!("VL{id}"))),
            }
        }
    }

    fn has_step(&self, step: Result<Step, Trouble>) {
        if let Ok(step) = step {
            self.has_songs(&step.songs);
            self.has_groups(&step.groups);
            assert!(step.songs.len().max(step.groups.len()) <= step.rows);
        }
    }
}

/// The same for the pages of what there is for everybody.
fn read_as_explored(answer: &Value, said: &Said<'_>) {
    use crate::explore::{chart_songs, charts_page, front, shelves, videos};
    if let Ok(front) = front(answer) {
        assert!(!front.is_empty());
        said.has_groups(&front.albums);
        said.has_songs(&front.videos);
        for mood in &*front.moods {
            assert!(said.0.contains(&*mood.id) && mood.colour <= 0xff_ffff);
        }
    }
    if let Ok(charts) = charts_page(answer) {
        said.has_groups(&charts.lists);
        for artist in &*charts.artists {
            said.has_groups(std::slice::from_ref(&artist.artist));
        }
    }
    if let Ok(songs) = chart_songs(answer) {
        for (song, _) in songs {
            said.has_songs(&[song]);
        }
    }
    if let Ok(shelves) = shelves(answer) {
        for shelf in &*shelves {
            assert!(!shelf.items.is_empty());
            said.has_groups(&shelf.items);
        }
    }
    if let Ok(videos) = videos(answer) {
        said.has_songs(&videos);
    }
}

/// Has everything here read an answer, whatever it is an answer to.
fn read_as_all(answer: &Value) {
    let mut said = HashSet::new();
    texts(answer, &mut said);
    let said = Said(said);
    for kind in [
        Kind::Songs,
        Kind::Albums,
        Kind::Artists,
        Kind::Playlists,
        Kind::Videos,
    ] {
        said.has_step(step(kind, answer));
        said.has_step(next_step(kind, answer));
    }
    if let Ok(Some(best)) = best(answer) {
        said.has_groups(&[best]);
    }
    if let Some(best) = hint(answer).best {
        said.has_groups(&[best]);
    }
    if let Ok((shelves, _)) = home(answer) {
        for shelf in shelves {
            assert!(!shelf.items.is_empty());
            said.has_groups(&shelf.items);
        }
    }
    if let Ok(album) = album("MPREasked", answer) {
        said.has_songs(&album.tracks);
        assert_eq!(&*album.summary.id.id, "MPREasked");
    }
    if let Ok(listed) = playlist(answer) {
        said.has_songs(&listed.songs.tracks);
        assert!(!listed.title.is_empty());
    }
    if let Ok(songs) = more_songs(answer) {
        said.has_songs(&songs.tracks);
    }
    if let Ok((artist, _)) = artist("UCasked", answer) {
        said.has_songs(&artist.popular);
        for shelf in &*artist.shelves {
            said.has_groups(&shelf.items);
        }
    }
    if let Ok(watch) = watch(answer) {
        said.has_songs(&watch.songs);
    }
    read_as_explored(answer, &said);
    if let Some(lines) = lyrics(answer) {
        // Either every line has times or none has.
        let timed = lines
            .iter()
            .filter(|line| line.start.is_some() && line.end.is_some());
        assert!([0, lines.len()].contains(&timed.count()));
    }
}

#[test]
fn an_answer_to_something_else_is_no_row() {
    let answers = real();
    for (_, answer) in &answers {
        read_as_all(answer);
    }
}

#[test]
fn spoilt_answers_are_an_answer_or_an_error() {
    let answers = real();
    let mut dice = Dice(0x2b99_2ddf_a232_49d6);
    let mut understood = 0;
    for round in 0..4000 {
        let (name, answer) = &answers[round % answers.len()];
        let mut answer = answer.clone();
        spoil(&mut dice, &mut answer);
        read_as_all(&answer);
        understood += usize::from(name == "songs" && step(Kind::Songs, &answer).is_ok());
    }
    // Most are read all the same, so what is checked here is not only errors.
    assert!(understood > 50, "{understood}");
}

#[test]
fn any_bytes_are_json_or_an_error() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let pieces = [
        "{",
        "}",
        "[",
        "]",
        ":",
        ",",
        "\"contents\"",
        "\"runs\"",
        "\"menu\"",
        "1e999",
        "-",
        "null",
        "\"\\ud800\"",
        "\u{0}",
        "\"",
        " ",
    ];
    for _ in 0..20_000 {
        let length = dice.below(12);
        let text: String = (0..length)
            .map(|_| pieces[dice.below(pieces.len())])
            .collect();
        if let Ok(answer) = crate::lean::read(text.as_bytes()) {
            read_as_all(&answer);
        }
    }
    let deep = "[".repeat(100_000);
    assert!(crate::lean::read(deep.as_bytes()).is_err());
}

#[test]
fn rows_of_a_new_shape_are_no_empty_page() {
    let answers = real();
    let (_, songs) = answers.iter().find(|(name, _)| name == "songs").unwrap();
    let text = songs.to_string();
    assert_eq!(step(Kind::Songs, songs).unwrap().songs.len(), 4);
    // The rows have another name, or what plays them is elsewhere.
    for known in [
        "musicResponsiveListItemRenderer",
        "musicItemThumbnailOverlayRenderer",
    ] {
        let new = serde_json::from_str(&text.replace(known, "newRenderer")).unwrap();
        assert!(
            matches!(step(Kind::Songs, &new), Err(Trouble::Shape)),
            "{known}"
        );
    }
    // No results is something else.
    let (_, none) = answers.iter().find(|(name, _)| name == "none").unwrap();
    assert_eq!(step(Kind::Songs, none).unwrap(), Step::default());
}

/// The site shows some visitors another page under its search field.
#[test]
fn what_is_being_typed_is_known_in_both_forms() {
    let answers = real();
    for form in ["suggest", "suggest_new"] {
        let (_, answer) = answers.iter().find(|(name, _)| name == form).unwrap();
        let hint = hint(answer);
        assert!(hint.words.len() > 2, "{form}: {hint:?}");
        let best = hint.best.unwrap();
        assert_eq!(best.id.kind, CollectionKind::Artist, "{form}");
    }
}
