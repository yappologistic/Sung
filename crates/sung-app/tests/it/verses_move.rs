//! Words that move while they are sung: lines that follow one another, a word that rises, and a
//! light behind the line.

use std::time::Duration;

use rune::WheelEvent;
use sung_model::{LightUp, Settings};

use crate::lyrics::at;
use crate::rig::{FRAME, NARROW, Rig, Screen, WIDE};
use crate::scenes::{SCENES, Scene};

type Set = fn(&mut Settings);
type Act = fn(&mut Rig);

/// The words, with these settings.
fn with(name: &str, screen: Screen, set: Set) -> Rig {
    let scene = SCENES.iter().find(|scene| scene.name == name).unwrap();
    Rig::scene(&Scene { set, ..*scene }, screen)
}

/// When a line of the words of the tests begins, and a little.
fn sung(line: u32) -> f64 {
    12.1 + 9.0 * f64::from(line)
}

/// Where the lines are drawn and how high each is, the first one first.
fn drawn(rig: &mut Rig) -> Vec<[f32; 2]> {
    let mut lines: Vec<(usize, [f32; 2])> = Vec::new();
    for el in rig.elements() {
        let Some(key) = el.key else { continue };
        let key = key.strip_prefix("page ").unwrap_or(&key);
        let line = key.strip_prefix("lyric ").and_then(|at| at.parse().ok());
        lines.extend(line.map(|line| (line, [el.rect[1], el.rect[3]])));
    }
    lines.sort_by_key(|(line, _)| *line);
    lines.into_iter().map(|(_, at)| at).collect()
}

fn tops(rig: &mut Rig) -> Vec<f32> {
    drawn(rig).iter().map(|line| line[0]).collect()
}

/// Goes to a line and says where all lines were drawn before and in each frame after that.
fn film(rig: &mut Rig, line: u32, frames: usize) -> Vec<Vec<f32>> {
    let mut film = vec![tops(rig)];
    at(rig, sung(line), 0.0);
    film.push(tops(rig));
    for _ in 1..frames {
        rig.wait(FRAME);
        film.push(tops(rig));
    }
    film
}

/// In which frame a line sets out.
fn leaves(film: &[Vec<f32>], line: usize) -> usize {
    let from = film[0][line];
    let mut frames = film.iter();
    frames
        .position(|now| (now[line] - from).abs() > 1.0)
        .unwrap_or(usize::MAX)
}

/// Whether all lines keep their distance in all frames.
fn as_one(film: &[Vec<f32>]) -> bool {
    film.iter().all(|now| {
        let mut both = now.iter().zip(&film[0]);
        let first = both.next().map_or(0.0, |(now, was)| now - was);
        both.all(|(now, was)| (now - was - first).abs() < 0.1)
    })
}

/// Lines are the more apart the later they set out, and never run into each other.
fn apart(rig: &mut Rig, film: &[Vec<f32>]) {
    let high: Vec<f32> = drawn(rig).iter().map(|line| line[1]).collect();
    for (frame, now) in film.iter().enumerate() {
        for (line, pair) in now.windows(2).enumerate() {
            let free = pair[1] - pair[0] - high[line];
            assert!(
                free > -4.0,
                "frame {frame}: {free} between {line} and the next"
            );
        }
    }
}

const PLACES: [(&str, Screen); 5] = [
    ("lyrics", WIDE),
    ("lyrics", NARROW),
    ("lyrics-by-word-full", WIDE),
    ("lyrics-poster", WIDE),
    ("lyrics-voices", WIDE),
];

#[test]
fn lines_follow_one_another_up_and_down() {
    for (scene, screen) in PLACES {
        let mut rig = with(scene, screen, |now| now.finds.looks.follow = true);
        let mut plain = with(scene, screen, |_| {});
        for rig in [&mut rig, &mut plain] {
            at(rig, sung(8), 0.0);
            rig.wait(1.5);
        }
        assert_eq!(
            tops(&mut rig),
            tops(&mut plain),
            "{scene}: at rest nothing differs"
        );
        for (line, sung, after) in [(9, 9, [10, 11, 13]), (8, 8, [7, 6, 4])] {
            let film = film(&mut rig, line, 60);
            assert!(!as_one(&film), "{scene}");
            let first = leaves(&film, sung);
            assert!(
                first <= 4,
                "{scene}: the sung line waits until frame {first}"
            );
            let mut last = first;
            for line in after {
                let next = leaves(&film, line);
                assert!(
                    next > last && next < last + 6,
                    "{scene}: {line} goes at {next}"
                );
                last = next;
            }
            apart(&mut rig, &film);
            // Nothing leaps, and least of all in the frame the list goes on in.
            let way = (film[60][sung] - film[0][sung]).abs();
            assert!(way > 30.0, "{scene}: {way}");
            for pair in film.windows(2) {
                for (was, now) in pair[0].iter().zip(&pair[1]) {
                    assert!((was - now).abs() < 0.25 * way, "{scene}: {was} to {now}");
                }
            }
            // The one that is sung is there in time, and all are at rest well within a second.
            assert!(
                (film[20][sung] - film[60][sung]).abs() < 0.1 * way,
                "{scene}"
            );
            for (now, end) in film[45].iter().zip(&film[60]) {
                assert!((now - end).abs() < 1.0, "{scene}: {now}, not {end}");
            }
            at(&mut plain, self::sung(line), 0.0);
            plain.wait(1.5);
            rig.wait(0.5);
            assert_eq!(
                tops(&mut rig),
                tops(&mut plain),
                "{scene}: it ends elsewhere"
            );
            assert_eq!(rig.runtime().next_wake(), plain.runtime().next_wake());
        }
    }
}

#[test]
fn lines_that_come_faster_than_others_settle_never_meet() {
    let mut rig = with("lyrics", WIDE, |now| now.finds.looks.follow = true);
    at(&mut rig, sung(3), 0.0);
    rig.wait(1.5);
    for frames in [1, 3, 7, 12] {
        for line in (4..14).chain((4..14).rev()) {
            let film = film(&mut rig, line, frames);
            apart(&mut rig, &film);
        }
        rig.wait(1.0);
        assert!(as_one(&[tops(&mut rig), {
            rig.wait(FRAME);
            tops(&mut rig)
        }]));
    }
}

#[test]
fn without_it_and_far_away_and_at_rest_the_list_is_one_piece() {
    let ways: [(&str, Act); 4] = [
        ("off", |rig| {
            choose(rig, |now| now.finds.looks.follow = false);
        }),
        ("less movement", |rig| {
            choose(rig, |now| now.reduce_motion = true);
        }),
        ("on battery", |rig| {
            choose(rig, |now| now.desk.save_power = true);
            rig.engine.unplug(true);
        }),
        ("far away", |_| {}),
    ];
    for (name, set) in ways {
        let mut rig = with("lyrics", WIDE, |now| now.finds.looks.follow = true);
        at(&mut rig, sung(8), 0.0);
        rig.wait(1.5);
        set(&mut rig);
        rig.wait(0.5);
        let to = if name == "far away" { 14 } else { 9 };
        let film = film(&mut rig, to, 40);
        assert!(as_one(&film), "{name}");
        assert!((film[40][8] - film[0][8]).abs() > 30.0, "{name}");
    }
}

/// Changes the settings while the window is open.
fn choose(rig: &mut Rig, set: Set) {
    rig.engine.change(|now| {
        let mut settings = (*now.settings).clone();
        set(&mut settings);
        now.settings = settings.into();
    });
    rig.wait(FRAME);
}

#[test]
fn a_hand_that_scrolls_has_the_list_as_it_always_was() {
    let mut rig = with("lyrics", WIDE, |now| now.finds.looks.follow = true);
    at(&mut rig, sung(8), 0.0);
    rig.wait(1.5);
    let [x, y, ..] = rig.find("lyric 8").rect;
    let mut film = vec![tops(&mut rig)];
    rig.runtime().pointer_move(x + 20.0, y + 10.0);
    let mut event = WheelEvent::default();
    (event.x, event.y, event.dy) = (x + 20.0, y + 10.0, 60.0);
    rig.runtime().wheel_event(event);
    for _ in 0..30 {
        rig.wait(FRAME);
        film.push(tops(&mut rig));
    }
    assert!(as_one(&film));
    assert!((film[30][8] - film[0][8]).abs() > 20.0, "it was scrolled");
    // The next line comes while they are read.
    let film = self::film(&mut rig, 9, 30);
    assert!(
        film.iter().all(|now| *now == film[0]),
        "it stays where it was put"
    );
}

/// Goes to so many seconds after the beginning of a line and lets everything come to rest.
fn into(rig: &mut Rig, line: u32, seconds: f64) {
    at(rig, sung(line) - 0.1 + seconds, 0.0);
    rig.wait(1.0);
}

/// The words of a line and where each is drawn in it.
fn words(rig: &mut Rig, line: usize) -> Vec<(String, [f32; 4])> {
    let names = [format!("lyric {line}"), format!("page lyric {line}")];
    let is_it = |name: &str| names.iter().any(|it| it == name);
    let all = rig.elements();
    let top = all.iter().find(|el| el.key.as_deref().is_some_and(is_it));
    let top = top.unwrap().rect[1];
    let words = all.into_iter().filter(|el| el.path.split('/').any(is_it));
    let words = words.filter_map(|el| {
        let [x, y, wide, high] = el.rect;
        Some((el.text?, [x, y - top, wide, high]))
    });
    words.collect()
}

#[test]
fn the_sung_word_lifts_and_settles_and_nothing_else_moves() {
    let ways: [(&str, Screen, Set); 6] = [
        ("lyrics-by-word", WIDE, |_| {}),
        ("lyrics-by-word", NARROW, |now| {
            now.finds.looks.centred = true;
        }),
        ("lyrics-by-word-full", WIDE, |now| {
            now.finds.looks.follow = true;
        }),
        ("lyrics-by-word-full", WIDE, |now| now.lyrics_poster = true),
        ("lyrics-voices", WIDE, |now| now.finds.looks.voices = true),
        ("lyrics-voices", WIDE, |now| {
            now.finds.looks.voices = true;
            now.lyrics_poster = true;
        }),
    ];
    for (scene, screen, set) in ways {
        let mut rig = with(scene, screen, |_| {});
        choose(&mut rig, set);
        choose(&mut rig, |now| now.finds.looks.rise = true);
        into(&mut rig, 5, 8.0);
        let before = words(&mut rig, 6);
        let high = drawn(&mut rig)[6][1];
        // "Every window keeps a little of the sea", a word each 600 ms, or with a second voice
        // after the second one.
        let said = if scene == "lyrics-voices" {
            ["Every", "window", "(window,", "window)", "keeps"]
        } else {
            ["Every", "window", "keeps", "a", "little"]
        };
        for (at, word) in (0_u8..).zip(said) {
            into(&mut rig, 6, 0.6 * f64::from(at) + 0.3);
            let mut up = Vec::new();
            for ((text, was), (_, now)) in before.iter().zip(words(&mut rig, 6)) {
                assert_eq!(
                    [was[0], was[2], was[3]],
                    [now[0], now[2], now[3]],
                    "{scene}"
                );
                let lift = was[1] - now[1];
                assert!(
                    [0.0, 2.0].contains(&lift),
                    "{scene}: {text} is up by {lift}"
                );
                if lift > 0.0 {
                    up.push(text.clone());
                }
            }
            assert_eq!(up, [word], "{scene}");
            assert!((drawn(&mut rig)[6][1] - high).abs() < 0.01, "{scene}");
        }
        // It is over a second before the next line begins, and that has words of its own.
        for (line, after) in [(6, 8.5), (7, 0.3), (8, 0.3)] {
            into(&mut rig, line, after);
            assert_eq!(
                words(&mut rig, 6),
                before,
                "{scene}: {after} in line {line}"
            );
        }
    }
}

/// Counts the frames in which something moved and the views that were built.
fn stirs(rig: &mut Rig, seconds: f64) -> (usize, u64) {
    let runtime = rig.runtime();
    let before = runtime.present_view_commits();
    let mut moving = 0;
    let mut left = seconds;
    while left > 0.0 {
        moving += usize::from(runtime.frame(FRAME));
        left -= FRAME;
    }
    (moving, runtime.present_view_commits() - before)
}

#[test]
fn a_word_lifts_without_a_view_and_costs_nothing_unless_chosen() {
    let ways: [(&str, bool, Set); 4] = [
        ("off", false, |_| {}),
        ("on", true, |now| now.finds.looks.rise = true),
        ("less movement", false, |now| {
            now.finds.looks.rise = true;
            now.reduce_motion = true;
        }),
        ("a line without times", false, |now| {
            now.finds.looks.rise = true;
        }),
    ];
    // The slider goes on as well when a song is put elsewhere.
    let mut usual = 0;
    for (name, lifts, set) in ways {
        let scene = if name == "a line without times" {
            "lyrics"
        } else {
            "lyrics-by-word"
        };
        let mut rig = with(scene, WIDE, |_| {});
        choose(&mut rig, |now| now.finds.looks.light_up = LightUp::Lines);
        choose(&mut rig, set);
        into(&mut rig, 6, 0.3);
        rig.wait(3.0);
        assert_eq!(stirs(&mut rig, 1.0), (0, 0), "{name}: paused");
        let before = words(&mut rig, 6);
        // The next word.
        at(&mut rig, sung(6) + 0.8, 0.0);
        let (moving, built) = stirs(&mut rig, 1.0);
        assert_eq!(built, 0, "{name}");
        if name == "off" {
            usual = moving;
        }
        // Up by two pixels, and the word before comes down by them in the same two frames.
        let asked = if lifts { 1..=usual + 2 } else { 0..=usual };
        assert!(asked.contains(&moving), "{name}: {moving} frames");
        assert_eq!(words(&mut rig, 6) != before, lifts, "{name}");
    }
}

/// Where there is a light, by line, and whether it lies behind all words of that line.
fn lights(rig: &mut Rig) -> Vec<(usize, bool)> {
    let all = rig.elements();
    let line = |path: &str| {
        let mut parts = path.split('/').rev();
        parts.find_map(|part| {
            let part = part.strip_prefix("page ").unwrap_or(part);
            part.strip_prefix("lyric ")?.parse::<usize>().ok()
        })
    };
    let lights = all.iter().filter(|el| el.key.as_deref() == Some("light"));
    let lights = lights.filter_map(|light| {
        let at = line(&light.path)?;
        let [x, y, wide, high] = light.rect;
        let mut words = all
            .iter()
            .filter(|el| el.text.is_some() && line(&el.path) == Some(at));
        let behind = words.all(|word| {
            let [left, top, across, tall] = word.rect;
            // It begins a little under their upper edge, and a word may be up by two points.
            left >= x - 0.1
                && left + across <= x + wide + 0.1
                && top >= y - 10.1
                && top + tall <= y + high + 0.1
        });
        Some((at, behind))
    });
    lights.collect()
}

#[test]
fn the_light_goes_from_line_to_line_and_lies_behind_the_words() {
    for (scene, screen) in [
        ("lyrics", WIDE),
        ("lyrics-by-word-full", NARROW),
        ("lyrics-poster", WIDE),
        ("lyrics-voices-looks", WIDE),
        ("lyrics-letters", WIDE),
    ] {
        let mut rig = with(scene, screen, |_| {});
        into(&mut rig, 6, 0.3);
        assert_eq!(lights(&mut rig), [], "{scene}: it is off at first");
        choose(&mut rig, |now| {
            let looks = &mut now.finds.looks;
            (looks.light, looks.rise, looks.follow) = (true, true, true);
        });
        into(&mut rig, 6, 0.3);
        assert_eq!(lights(&mut rig), [(6, true)], "{scene}");
        into(&mut rig, 7, 0.3);
        assert_eq!(
            lights(&mut rig),
            [(6, true), (7, true)],
            "{scene}: one goes out"
        );
        into(&mut rig, 8, 0.3);
        assert_eq!(lights(&mut rig), [(7, true), (8, true)], "{scene}");
        // Dots have none, and these words of others have no dots.
        if scene != "lyrics-letters" {
            into(&mut rig, 9, 0.3);
            into(&mut rig, 10, 0.3);
            assert_eq!(lights(&mut rig), [(9, true)], "{scene}");
        }
        for none in [
            (|now| now.high_contrast = true) as fn(&mut Settings),
            |now| (now.high_contrast, now.reduce_motion) = (false, true),
        ] {
            choose(&mut rig, none);
            into(&mut rig, 9, 0.3);
            assert_eq!(lights(&mut rig), [], "{scene}");
        }
    }
}

#[test]
fn no_line_stands_elsewhere_because_of_the_light() {
    for (scene, screen, set) in [
        ("lyrics", WIDE, (|_| {}) as Set),
        ("lyrics-by-word-full", NARROW, |now| {
            now.finds.looks.centred = true;
        }),
        ("lyrics-poster", WIDE, |now| now.finds.looks.times = true),
        ("lyrics-voices", WIDE, |now| now.finds.looks.centred = true),
    ] {
        let mut rig = with(scene, screen, |_| {});
        choose(&mut rig, set);
        into(&mut rig, 6, 0.3);
        let (plain, still) = (drawn(&mut rig), words(&mut rig, 6));
        choose(&mut rig, |now| now.finds.looks.light = true);
        into(&mut rig, 6, 0.3);
        assert_eq!(drawn(&mut rig), plain, "{scene}");
        let lit = words(&mut rig, 6);
        for ((text, was), (_, now)) in still.iter().zip(&lit) {
            // Text in the middle or at the left of as much room, or of as much as it needs.
            let middle = |rect: &[f32; 4]| rect[0] + rect[2] * 0.5;
            let centred = scene == "lyrics-by-word-full" || scene == "lyrics-voices";
            let aside = if centred {
                middle(was) - middle(now)
            } else {
                was[0] - now[0]
            };
            assert!(aside.abs() < 0.6, "{scene}: {text} from {was:?} to {now:?}");
            assert!((was[1] - now[1]).abs() < 0.1 && (was[3] - now[3]).abs() < 0.1);
        }
    }
}

#[test]
fn it_listens_only_while_a_long_word_is_sung() {
    let ways: [(&str, bool, Act); 6] = [
        ("a word", true, |_| {}),
        ("off", false, |rig| {
            choose(rig, |now| now.finds.looks.light = false);
        }),
        ("on battery", false, |rig| {
            choose(rig, |now| now.desk.save_power = true);
            rig.engine.unplug(true);
        }),
        ("out of sight", false, |rig| {
            rig.runtime().set_live_visible(false);
        }),
        ("paused", false, |rig| at(rig, sung(6) + 0.2, 0.0)),
        ("a line without times", false, |_| {}),
    ];
    for (name, listens, set) in ways {
        let scene = if name == "a line without times" {
            "lyrics"
        } else {
            "lyrics-by-word"
        };
        let mut rig = with(scene, WIDE, |_| {});
        choose(&mut rig, |now| now.finds.looks.light = true);
        // The words of the tests are 600 ms apart, and next to no time passes in a test.
        at(&mut rig, sung(6), 1.0);
        rig.wait(1.0);
        set(&mut rig);
        rig.wait(0.5);
        let before = rig.engine.heard();
        rig.wait(1.0);
        let often = rig.engine.heard() - before;
        let (moving, _) = stirs(&mut rig, 1.0);
        assert!(moving <= often, "{name}: {moving} frames");
        assert_eq!(often, if listens { often.clamp(4, 6) } else { 0 }, "{name}");
        if name == "paused" {
            assert_eq!(stirs(&mut rig, 1.0), (0, 0));
        }
    }
}

#[test]
fn after_reading_elsewhere_the_list_comes_back_as_one() {
    let mut rig = with("lyrics", WIDE, |now| now.finds.looks.follow = true);
    into(&mut rig, 8, 0.3);
    let [x, y, ..] = rig.find("lyric 8").rect;
    let mut event = WheelEvent::default();
    (event.x, event.y, event.dy) = (x + 20.0, y + 10.0, 120.0);
    rig.runtime().pointer_move(event.x, event.y);
    rig.runtime().wheel_event(event);
    rig.wait(1.0);
    // It counts by the clock of the computer how long somebody reads.
    std::thread::park_timeout(Duration::from_millis(4_100));
    let way = film(&mut rig, 9, 40);
    assert!(as_one(&way));
    assert!((way[40][8] - way[0][8]).abs() > 30.0);
    // And from there on they follow one another again.
    assert!(!as_one(&film(&mut rig, 10, 40)));
}

#[test]
fn the_words_of_the_next_song_rise_as_well() {
    let mut rig = with("lyrics-by-word", WIDE, |_| {});
    choose(&mut rig, |now| now.finds.looks.rise = true);
    let up = |rig: &mut Rig| {
        let (now, before) = (words(rig, 6), {
            into(rig, 5, 8.0);
            words(rig, 6)
        });
        let both = now.into_iter().zip(before);
        let up = both.filter(|((_, now), (_, before))| now[1] < before[1]);
        up.map(|((text, _), _)| text).collect::<Vec<_>>()
    };
    into(&mut rig, 6, 0.3);
    assert_eq!(up(&mut rig), ["Every"]);
    into(&mut rig, 6, 0.3);
    // Longer words in the same place, with the same line and the same beat.
    crate::lyrics::words(&rig, |lyrics| {
        let mut lines = lyrics.lines.to_vec();
        let words = "Another evening with the radio on and the window open to the sea and more";
        let ends = words.match_indices(' ').map(|(at, _)| at + 1);
        let ends = ends.chain([words.len()]);
        let from = lines[6].start.unwrap();
        lines[6].beats = (0_u32..)
            .zip(ends)
            .map(|(n, end)| sung_model::Beat {
                start: from + Duration::from_millis(500) * n,
                stop: None,
                end,
            })
            .collect();
        lines[6].text = words.into();
        lyrics.lines = lines.into();
    });
    into(&mut rig, 6, 7.1);
    assert_eq!(up(&mut rig), ["more"]);
}

/// A word and the handle of the song in two pictures each would cost twice what they do in one.
#[test]
fn the_handle_of_the_song_goes_along_with_words_that_move() {
    let ways: [(&str, bool, Set); 4] = [
        ("off", false, |_| {}),
        ("lit", true, |now| now.finds.looks.light_up = LightUp::Words),
        ("rising", true, |now| now.finds.looks.rise = true),
        ("all on battery", false, |now| {
            now.finds.looks.rise = true;
            now.finds.looks.light = true;
            now.desk.save_power = true;
        }),
    ];
    for (name, along, set) in ways {
        let mut rig = with("lyrics-by-word", WIDE, |now| {
            now.finds.looks.light_up = LightUp::Lines;
        });
        rig.engine.change(|now| {
            let mut player = (*now.player).clone();
            player.track = player.track.map(|track| {
                let mut track = (*track).clone();
                track.duration = Some(Duration::from_secs(200));
                track.into()
            });
            now.player = player.into();
        });
        choose(&mut rig, set);
        rig.engine.unplug(name == "all on battery");
        into(&mut rig, 6, 0.1);
        // A song goes on by the clock of the computer, so the longest of a few waits counts.
        let mut longest = Duration::ZERO;
        for _ in 0..5 {
            at(&mut rig, sung(6) + 0.2, 1.0);
            rig.wait(0.1);
            at(&mut rig, sung(6) + 0.2, 1.0);
            let wake = rig.runtime().next_wake();
            longest = longest.max(wake.unwrap_or_default());
        }
        // By itself the handle moves five times a second in a song this long.
        let own = longest.as_secs_f64();
        assert_eq!(own > 0.25, along, "{name}: {own}");
        assert!(own <= 0.45, "{name}: the next word is due after {own}");
    }
}

/// Every word that stands for itself is looked at in every frame, seen or not.
#[test]
fn lines_out_of_sight_stay_in_one_piece() {
    let mut rig = with("lyrics-by-word", Screen::new(1200.0, 480.0), |now| {
        now.finds.looks.rise = true;
    });
    choose(&mut rig, |now| now.lyrics_size = 20);
    into(&mut rig, 0, 0.3);
    let lines = drawn(&mut rig);
    for (line, [top, high]) in lines.iter().enumerate() {
        // Nothing is sung in the fifth line, which has dots and no words.
        let is_seen = *top < 480.0 && top + high > 0.0 && line != 4;
        let whole = words(&mut rig, line);
        let whole = whole.iter().any(|(text, _)| text.contains(' '));
        assert!(!is_seen || !whole, "line {line} is seen");
        assert!(line + 1 < lines.len() || whole, "line {line} is far away");
    }
}
