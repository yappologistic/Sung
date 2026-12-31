//! Real pictures of the window, drawn by the graphics card with the glass in them.

use std::collections::{BTreeSet, HashMap};
use std::process::Command as Program;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use rune::tooling::{HeadlessStepper, HeadlessStepperConfig, RgbaFrame};
use rune::{Color, ElementInfo, Key, KeyEvent, Mods, WheelEvent};
use sung_app::{App, Bell};
use sung_model::{
    Appearance, Command, Crop, Edit, LightUp, MovingChoice, Origin, Question, Setting, Source,
    Status, Track, TrackId,
};
use sung_state::{Engine, Parts, Paths, Tape};
use sung_theme::contrast;

use crate::fake::Fake;
use crate::rig::FRAME;
use crate::scenes::{SCENES, act, open};

/// A window that really is drawn, with a scene in it.
struct Drawn {
    stepper: HeadlessStepper<App>,
    engine: Fake,
}

impl Drawn {
    fn new(name: &str, dark: bool) -> Self {
        Self::at(name, dark, 1.0)
    }

    fn at(name: &str, dark: bool, scale: f32) -> Self {
        let scene = SCENES.iter().find(|scene| scene.name == name).unwrap();
        let (app, engine) = open(scene);
        let config = HeadlessStepperConfig::default()
            .size(1200.0, 800.0)
            .scale(scale)
            .dark(dark)
            .gpu_timestamps(false);
        let stepper = sung_app::window(app).headless_stepper(config).unwrap();
        let mut drawn = Self { stepper, engine };
        drawn.wait(0.5);
        for step in scene.steps {
            let seconds = act(drawn.stepper.runtime_mut(), *step).unwrap();
            drawn.wait(seconds);
        }
        drawn
    }

    fn wait(&mut self, seconds: f64) {
        let mut left = seconds;
        while left > 0.0 {
            self.stepper.step_by(FRAME).unwrap();
            left -= FRAME;
        }
    }

    /// Clicks a control where a person would, a share of its width from its left edge.
    fn click(&mut self, name: &str, share: f32) {
        let [x, y, w, h] = self.find(name).rect;
        let (x, y) = (x + w * share, y + h * 0.5);
        let runtime = self.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        self.wait(0.6);
    }

    /// Moves the pointer to a share of a control's width, pressing first if `down`.
    fn drag(&mut self, name: &str, share: f32, down: bool) {
        let [x, y, w, h] = self.find(name).rect;
        let (x, y) = (x + w * share, y + h * 0.5);
        let runtime = self.stepper.runtime_mut();
        runtime.pointer_move(x, y);
        if down {
            runtime.pointer_down(x, y);
        }
        self.wait(0.6);
    }

    fn find(&mut self, name: &str) -> ElementInfo {
        let mut all = self.stepper.runtime_mut().elements();
        all.retain(|element| !element.exiting && element.key.as_deref() == Some(name));
        all.pop().unwrap()
    }

    fn asked(&self) -> Vec<Command> {
        let mut asked = self.engine.asked().clone();
        self.engine.forget();
        asked.retain(|command| {
            !matches!(
                command,
                Command::Open(_)
                    | Command::Close(_)
                    | Command::Ask(Question::Storage | Question::Needs)
                    | Command::Unask(Question::Storage | Question::Needs)
            )
        });
        asked
    }

    fn picture(&mut self) -> RgbaFrame {
        self.stepper.read_rgba_buffer().unwrap()
    }
}

/// The picture of a scene once all its covers are there.
fn draw(name: &str, dark: bool) -> RgbaFrame {
    loaded(name, dark).picture()
}

fn loaded(name: &str, dark: bool) -> Drawn {
    let mut drawn = Drawn::new(name, dark);
    let mut quiet = 0;
    while quiet < 5 {
        std::thread::park_timeout(Duration::from_millis(30));
        drawn.wait(0.2);
        quiet = if drawn.engine.drawing() == 0 {
            quiet + 1
        } else {
            0
        };
    }
    drawn
}

fn pixel(picture: &RgbaFrame, x: usize, y: usize) -> [u8; 3] {
    let at = (y * usize::try_from(picture.width).unwrap() + x) * 4;
    [
        picture.bytes[at],
        picture.bytes[at + 1],
        picture.bytes[at + 2],
    ]
}

/// Words that carry a time each light up one after another: at first only the beginning of the
/// line has the ink of what is sung.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a place in the window"
)]
fn a_line_lights_up_from_its_beginning() {
    let mut drawn = Drawn::new("lyrics-by-word", false);
    // The ninth line, "Say my name between the stations", begins at 84 s, a word every 600 ms.
    let mut dark = |seconds: f64| -> (u8, u8) {
        drawn.engine.change(|now| {
            let mut player = (*now.player).clone();
            player.status = Status::Paused;
            player.clock = sung_model::Clock {
                at: Duration::from_secs_f64(seconds),
                taken: Instant::now(),
                rate: 0.0,
            };
            now.player = player.into();
        });
        drawn.wait(1.5);
        let mut words = drawn.stepper.runtime_mut().elements();
        words.retain(|el| el.text.as_deref() == Some("Say my name between the stations"));
        let [x, y, w, h] = words.swap_remove(0).rect.map(|at| at.round() as usize);
        let picture = drawn.picture();
        // The darkest of the first line of letters, left and right: the ink itself.
        let ink = |from: usize| {
            let across =
                (x + from..x + from + w / 4).flat_map(|x| (y..y + h / 2).map(move |y| (x, y)));
            across.map(|(x, y)| pixel(&picture, x, y)[1]).min().unwrap()
        };
        (ink(0), ink(w / 2))
    };
    let (none, one, all) = (dark(78.0), dark(84.1), dark(88.5));
    assert!(
        one.0 + 30 < none.0,
        "the first word is lit: {none:?} {one:?}"
    );
    assert_eq!(one.1, none.1, "and the others are not yet");
    assert_eq!(all.0, one.0);
    assert!(all.1 + 30 < one.1, "all of them are in the end: {all:?}");
}

/// The light is within a word, and goes from row to row as somebody reads: in the last of three rows
/// it is over the first letters of "stations" while the last ones wait, and a word that is yet to
/// come has none of it. It goes back with the song as well.
#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a place in the window"
)]
fn light_goes_through_the_letters_of_a_word() {
    let mut drawn = Drawn::new("words-by-letter", true);
    // The brightest pixel of each eighth of a row: the ink itself.
    let mut light = |seconds: f64, row: usize| -> Vec<u8> {
        drawn.engine.change(|now| {
            let player = Arc::make_mut(&mut now.player);
            player.status = sung_model::Status::Paused;
            player.clock = sung_model::Clock {
                at: Duration::from_secs_f64(seconds),
                taken: Instant::now(),
                rate: 0.0,
            };
        });
        drawn.wait(1.5);
        let mut words = drawn.stepper.runtime_mut().elements();
        words.retain(|el| el.text.as_deref() == Some("Say my name between the stations"));
        let [x, y, _, h] = words.swap_remove(0).rect.map(|at| at.round() as usize);
        let picture = drawn.picture();
        let high = h / 3;
        let inks = (0..8).map(|part| {
            let across = x + part * 64..x + (part + 1) * 64;
            let all =
                across.flat_map(|x| (y + row * high..y + (row + 1) * high).map(move |y| (x, y)));
            all.map(|(x, y)| pixel(&picture, x, y)[1]).max().unwrap()
        });
        inks.collect()
    };
    // The line begins at 84 s and "stations", its sixth word, three seconds later.
    let (waits, half, done) = (light(86.5, 2), light(87.3, 2), light(92.0, 2));
    let quiet = waits[0];
    assert!(waits.iter().all(|ink| ink.abs_diff(quiet) < 3), "{waits:?}");
    assert!(half[0] > quiet + 40, "{half:?} {waits:?}");
    assert!(half[7] < quiet + 3, "{half:?} {waits:?}");
    assert!(half.is_sorted_by(|a, b| *a + 3 >= *b), "{half:?}");
    assert!(done.iter().all(|ink| *ink > quiet + 40), "{done:?}");
    assert_eq!(light(86.5, 2), waits, "a song that went back");
    let first = light(86.5, 0);
    assert!(first.iter().all(|ink| *ink > quiet + 40), "{first:?}");
}

/// How far apart the largest and the smallest channel are: 0 for a grey.
fn colour(pixel: [u8; 3]) -> u8 {
    pixel.iter().max().unwrap() - pixel.iter().min().unwrap()
}

#[test]
fn white_is_white_and_dark_is_neutral() {
    // In the heading's row, where nothing is written.
    let light = draw("home", false);
    assert_eq!(pixel(&light, 700, 30), [255, 255, 255]);
    let dark = pixel(&draw("home", true), 700, 30);
    assert!(dark[0] < 32 && colour(dark) == 0, "{dark:?}");
}

#[test]
fn covers_bring_the_colour() {
    let picture = draw("home", false);
    let coloured = (0..800)
        .step_by(4)
        .flat_map(|y| (0..1200).step_by(4).map(move |x| (x, y)))
        .filter(|(x, y)| colour(pixel(&picture, *x, *y)) > 60)
        .count();
    assert!(coloured > 5_000, "{coloured} of 60000 looked at");
}

#[test]
fn an_artist_has_a_photo_behind_the_name() {
    let picture = draw("artist", true);
    let coloured = (100..1190)
        .step_by(10)
        .filter(|x| colour(pixel(&picture, *x, 60)) > 25)
        .count();
    assert!(coloured > 90, "{coloured} of 109 looked at");
}

#[test]
fn glass_shows_what_is_under_it() {
    // Previous stands on the dark cover, so its glass is not the plain grey of its tone.
    let glass = draw("playing", true);
    let solid = draw("home-solid", true);
    let bar = pixel(&solid, 640, 730);
    assert!(
        colour(bar) <= 2,
        "with less transparency the bar is plain: {bar:?}"
    );
    let over = (0..800)
        .step_by(2)
        .flat_map(|y| (0..600).step_by(2).map(move |x| (x, y)))
        .any(|(x, y)| colour(pixel(&glass, x, y)) > 60);
    assert!(over);
}

/// The glass decides when the panel is out, so this needs a window that is drawn.
#[test]
fn the_volume_grows_out_of_the_bar_and_goes_back() {
    let mut drawn = Drawn::new("home", false);
    assert!(drawn.find("volume panel").inert);
    drawn.click("bar volume", 0.5);
    drawn.asked();
    drawn.click("bar mute", 0.5);
    assert_eq!(drawn.asked(), [Command::Mute(true)]);
    drawn.click("bar volume level", 0.25);
    let asked = drawn.asked();
    let Some(Command::Volume(volume)) = asked.last() else {
        panic!("{asked:?}");
    };
    assert!((volume - 0.25).abs() < 0.02, "{volume}");
    drawn.click("bar volume", 0.5);
    assert!(drawn.find("volume panel").inert);
}

/// Gives Rune's shared pool of threads all it may need, for good. It has as many as there was work
/// for at once, five to eight here, and lets them go after ten seconds, so the number of threads
/// would say how busy the machine is and not whether one was left behind.
fn fill_the_pool() {
    const WORKERS: usize = 16;
    rune::task::set_keep_threads(WORKERS);
    let met = Arc::new(Barrier::new(WORKERS + 1));
    for _ in 0..WORKERS {
        let met = Arc::clone(&met);
        let waits = move || {
            met.wait();
        };
        rune::task::spawn("fill the pool", waits).unwrap();
    }
    met.wait();
}

/// Over 5,000 covers go by, in five passes over the same part of a long list: one to warm up and
/// twice two to compare. It has to be drawn for this, because a picture is only let go once the
/// graphics card has had it.
#[test]
fn soak_covers_scrolled_past() {
    const STEPS: usize = 100;
    fill_the_pool();
    let mut drawn = Drawn::new("songs-many", false);
    sung_testkit::assert_no_leak(2 * STEPS, 3 * 1024, |step| {
        let back = (step / STEPS).is_multiple_of(2);
        let way = if back { -1.0 } else { 1.0 };
        // Twelve rows, which is all that is in sight.
        drawn.stepper.runtime_mut().wheel(600.0, 400.0, way * 672.0);
        // Every frame takes a processor long, and it is the covers that count.
        drawn.stepper.step_by(0.1).unwrap();
        std::thread::park_timeout(Duration::from_millis(8));
        drawn.stepper.step_by(0.05).unwrap();
        if step % 4 == 0 {
            // Without a window nothing else collects what the card has finished with.
            drawn.picture();
        }
    });
}

/// How far two pictures are apart in a part of them, in steps of 255.
fn apart(one: &RgbaFrame, other: &RgbaFrame, rect: [f32; 4]) -> u32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "whole points inside the picture"
    )]
    let [left, top, width, height] = rect.map(|v| v as usize);
    let points = (top..top + height).flat_map(|y| (left..left + width).map(move |x| (x, y)));
    let all = points.map(|(x, y)| {
        let pairs = pixel(one, x, y).into_iter().zip(pixel(other, x, y));
        pairs.map(|(a, b)| u32::from(a.abs_diff(b))).max()
    });
    all.flatten().max().unwrap_or(0)
}

#[test]
fn glass_follows_the_slider_before_it_is_let_go() {
    let mut drawn = Drawn::new("settings", false);
    drawn.wait(0.5);
    let sample = drawn.find("sample glass").rect;
    let bar = drawn.find("player").rect;
    let middle = drawn.picture();
    drawn.drag("set Liquid glass", 0.5, true);
    drawn.drag("set Liquid glass", 0.0, false);
    let none = drawn.picture();
    assert!(apart(&middle, &none, sample) > 20, "the sample");
    assert!(apart(&middle, &none, bar) > 2, "and the bar");
    drawn.drag("set Liquid glass", 1.0, false);
    let full = drawn.picture();
    assert!(apart(&middle, &full, sample) > 20);
    // A drag is one choice, so the settings are written once.
    assert_eq!(drawn.asked(), []);
    let [x, y, w, h] = drawn.find("set Liquid glass").rect;
    drawn.stepper.runtime_mut().pointer_up(x + w, y + h * 0.5);
    drawn.wait(0.6);
    assert_eq!(drawn.asked(), [Command::Set(Setting::Glass(100))]);
    assert!(apart(&full, &drawn.picture(), sample) < 3);
}

/// The contrast of the words of a line with what is behind them, as they are drawn: between the
/// colour most of the line has and the one farthest from it.
fn legible(picture: &RgbaFrame, [x, y, w, h]: [f32; 4], scale: f32) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a place within the picture"
    )]
    let [left, top, right, foot] = [x, y, x + w, y + h].map(|v| (v * scale).max(0.0) as usize);
    let mut seen: HashMap<[u8; 3], usize> = HashMap::new();
    for y in top..foot {
        for x in left..right {
            *seen.entry(pixel(picture, x, y)).or_default() += 1;
        }
    }
    let colour = |[r, g, b]: [u8; 3]| Color::srgb_u8(r, g, b);
    let most = seen.iter().max_by_key(|(_, times)| **times);
    let ground = colour(*most.unwrap().0);
    let far = |found: f32, pixel: &[u8; 3]| found.max(contrast::ratio(ground, colour(*pixel)));
    seen.keys().fold(1.0, far)
}

/// Whether no glass that floats lies over some words, and nothing cuts them.
fn is_open(all: &[ElementInfo], words: &ElementInfo) -> bool {
    let [x, y, w, h] = words.rect;
    let floats = ["tops", "player", "menu glass"];
    words.visible.map(f32::to_bits) == words.rect.map(f32::to_bits)
        && all.iter().filter(|over| over.opacity > 0.0).all(|over| {
            let key = over.key.as_deref().unwrap_or_default();
            let [left, top, wide, high] = over.rect;
            let apart = x >= left + wide || x + w <= left || y >= top + high || y + h <= top;
            !floats.contains(&key) || apart || words.path.starts_with(&over.path)
        })
}

/// Words are measured where they stand, on glass over whatever is under it (WCAG 1.4.3: 4.5 to 1,
/// and 7 to 1 as in 1.4.6 for who asks for more contrast), with the glass at its ends and at its
/// middle.
fn read_everywhere(scene: &str) {
    const SCALE: f32 = 2.0;
    let mut faults = Vec::new();
    let mut drawn = Drawn::at(scene, false, SCALE);
    for theme in [Appearance::Light, Appearance::Dark] {
        for (glass, high) in [(0, false), (50, false), (100, false), (100, true)] {
            drawn.engine.change(|now| {
                let mut settings = (*now.settings).clone();
                (settings.glass, settings.high_contrast) = (glass, high);
                settings.appearance = theme;
                now.settings = settings.into();
            });
            // It moves for a moment. Every frame of that would take a minute at this size.
            for _ in 0..10 {
                drawn.stepper.step_by(0.1).unwrap();
            }
            let picture = drawn.picture();
            let look = format!("{scene}, {theme:?}, glass {glass}, high {high}");
            let enough = if high { 7.0 } else { contrast::TEXT };
            let mut measured = 0;
            let all = drawn.stepper.runtime_mut().elements();
            for words in &all {
                let told = words.text.as_deref().unwrap_or_default();
                let counts = !told.trim().is_empty() && !words.disabled && words.opacity > 0.99;
                if !counts || !is_open(&all, words) {
                    continue;
                }
                let ratio = legible(&picture, words.rect, SCALE);
                measured += 1;
                if ratio < enough {
                    faults.push(format!("{look}: {ratio:.2} for {told:?} at {}", words.path));
                }
            }
            assert!(
                measured > 10,
                "{look}: only {measured} lines are in the open"
            );
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn words_of_home_can_be_read_at_every_strength_of_the_glass() {
    read_everywhere("home");
}

#[test]
fn words_of_settings_can_be_read_at_every_strength_of_the_glass() {
    read_everywhere("settings");
}

#[test]
fn words_of_a_menu_can_be_read_at_every_strength_of_the_glass() {
    read_everywhere("song-menu-playing");
}

/// They stand on the colours of its cover.
#[test]
fn words_of_an_album_can_be_read_at_every_strength_of_the_glass() {
    read_everywhere("album");
}

/// The colours of a cover are behind the head of its page and end before the songs do. Who asks
/// for more contrast gets the plain page.
#[test]
fn the_head_of_an_album_has_the_colours_of_its_cover() {
    for dark in [false, true] {
        let mut drawn = Drawn::new("album", dark);
        let [x, y, wide, _] = drawn.find("main").rect;
        let colour = |picture: &RgbaFrame, along: f32, down: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a place within the picture"
            )]
            let (x, y) = ((x + wide * along) as usize, (y + down) as usize);
            pixel(picture, x, y)
        };
        let page = colour(&drawn.picture(), 0.6, 560.0);
        let coloured = |picture: &RgbaFrame| {
            [0.2, 0.4, 0.6].into_iter().any(|along| {
                let there = colour(picture, along, 12.0).into_iter();
                there.zip(page).any(|(a, b)| a.abs_diff(b) > 10)
            })
        };
        assert!(coloured(&drawn.picture()), "dark {dark}");
        let grey = page.iter().all(|part| *part == page[0]);
        assert!(grey, "among the songs {page:?}");
        drawn.engine.change(|now| {
            let mut settings = (*now.settings).clone();
            settings.high_contrast = true;
            now.settings = settings.into();
        });
        drawn.wait(1.0);
        assert!(!coloured(&drawn.picture()), "dark {dark}, high contrast");
    }
}

/// The part of the picture that was asked for.
fn cut(mut drawn: Drawn) -> Crop {
    drawn.click("save cover", 0.5);
    let asked = drawn.asked();
    let found = asked.iter().find_map(|asked| match asked {
        Command::Edit(Edit::SetCover { file, crop, .. }) => {
            assert_eq!(file.to_str(), Some("/pictures/cover:3"));
            Some(*crop)
        }
        _ => None,
    });
    found.unwrap_or_else(|| panic!("{asked:?}"))
}

/// What is seen in the frame is what is asked for: a drag pulls the picture along, and the wheel,
/// the slider and the arrows do what they do.
#[test]
fn a_cover_is_the_part_that_is_seen() {
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    // As it opens, all of a square picture is seen.
    let whole = cut(loaded("cropping", false));
    assert_eq!((whole.x, whole.y, whole.zoom), (0.5, 0.5, 1.0));

    let mut drawn = loaded("cropping", false);
    let [x, y, side, _] = drawn.find("crop").rect;
    let (x, y) = (x + side * 0.5, y + side * 0.5);
    for _ in 0..10 {
        let mut event = WheelEvent::new(0.0, 48.0).at(x, y);
        event.ticks = Some(1.0);
        drawn.stepper.runtime_mut().wheel_event(event);
        drawn.wait(FRAME);
    }
    // Twice as close, a drag by a quarter of the frame is an eighth of the picture.
    drawn.drag("crop", 0.5, true);
    drawn.drag("crop", 0.6, false);
    drawn.drag("crop", 0.75, false);
    drawn.stepper.runtime_mut().pointer_up(x + side * 0.25, y);
    drawn.wait(0.2);
    let crop = cut(drawn);
    assert!(near(crop.zoom, 2.0), "{crop:?}");
    assert!(near(crop.x, 0.375) && near(crop.y, 0.5), "{crop:?}");

    let mut drawn = loaded("cropping", false);
    drawn.click("crop zoom", 0.5);
    drawn.click("crop", 0.5);
    let down = KeyEvent {
        key: Key::Down,
        mods: Mods::default(),
    };
    drawn.stepper.runtime_mut().key(down);
    drawn.wait(0.2);
    let crop = cut(drawn);
    assert!(
        (crop.zoom - 2.0).abs() < 0.06 && near(crop.x, 0.5),
        "{crop:?}"
    );
    assert!(near(crop.y, 0.55), "{crop:?}");
}

/// The engine itself with a song and a film out of real files, and the window that draws them.
#[test]
fn a_real_film_moves_the_cover() {
    let home = tempfile::tempdir().unwrap();
    let make = |args: &[&str], name: &str| {
        let file = home.path().join(name);
        let made = Program::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i"])
            .args(args)
            .arg(&file)
            .status();
        assert!(made.unwrap().success());
        file
    };
    let song = make(&["sine=440:r=48000:d=240"], "tone.wav");
    // Its colour goes round once in two seconds, and what a square leaves out of it is white.
    let film = make(
        &[
            "color=red:s=320x180:r=10:d=2,hue=H=PI*t,drawbox=0:0:40:180:white:fill,\
             drawbox=280:0:40:180:white:fill",
            "-pix_fmt",
            "yuv420p",
        ],
        "film.mp4",
    );
    let track = Arc::new(Track {
        id: TrackId("local_tone".into()),
        source: Source::Local,
        remote: song.to_str().unwrap().into(),
        title: "Tone".into(),
        artists: Vec::new(),
        album: None,
        duration: Some(Duration::from_secs(240)),
        art: None,
        explicit: false,
    });
    let tape = Tape::default();
    let parts = Parts {
        python: "/no/python".into(),
        site: None,
        pictures: None,
        ..Parts::installed().with_output(tape.clone())
    };
    let engine = Engine::start_with(Paths::under(home.path()), parts, |_| {}).unwrap();
    engine.send(Command::Set(Setting::Welcomed(true)));
    engine.send(Command::MoveCover(
        Arc::clone(&track),
        MovingChoice::File(film),
    ));
    engine.send(Command::Play {
        tracks: vec![track],
        start: 0,
        origin: Origin::Manual,
    });
    let config = HeadlessStepperConfig::default()
        .size(1200.0, 800.0)
        .gpu_timestamps(false);
    let app = App::new(Box::new(engine.clone()), Bell::default());
    let mut window = sung_app::window(app).headless_stepper(config).unwrap();
    let pass = |window: &mut HeadlessStepper<App>| {
        // The ring shows what is heard at the moment it is drawn, and a slow machine draws it when
        // less would be over.
        tape.pull(9_600);
        std::thread::park_timeout(Duration::from_millis(16));
        window.step_by(FRAME).unwrap();
    };
    let place = |window: &HeadlessStepper<App>| {
        let all = window.runtime().elements();
        let film = all
            .iter()
            .find(|el| el.key.as_deref() == Some("moving cover"));
        film.filter(|el| el.opacity > 0.99).map(|el| el.rect)
    };
    for _ in 0..30 {
        pass(&mut window);
    }
    window.runtime_mut().key(KeyEvent {
        key: Key::Function(11),
        mods: Mods::default(),
    });
    let begin = Instant::now();
    while place(&window).is_none() {
        assert!(
            begin.elapsed() < Duration::from_secs(20),
            "{:?}",
            engine.snapshot().player.moving
        );
        pass(&mut window);
    }
    for _ in 0..60 {
        pass(&mut window);
    }
    let [x, y, wide, high] = place(&window).unwrap();
    let mut seen = BTreeSet::new();
    for _ in 0..12 {
        for _ in 0..10 {
            pass(&mut window);
        }
        let picture = window.read_rgba_buffer().unwrap();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a place in the window"
        )]
        let at = |across: f32| {
            let (x, y) = (x + wide * across, y + high * 0.5);
            pixel(&picture, x as usize, y as usize)
        };
        let middle = at(0.5);
        assert!(colour(middle) > 60, "{middle:?}");
        for edge in [at(0.03), at(0.97)] {
            assert!(colour(edge) > 60, "stretched or not whole: {edge:?}");
        }
        seen.insert(middle.map(|channel| channel / 32));
    }
    assert!(seen.len() >= 5, "{seen:?}");

    // The ring around it is made of the same sound: a tone lifts its bars, and they sink with it.
    engine.send(Command::Set(Setting::Visualiser(true)));
    let inked = |window: &mut HeadlessStepper<App>, passes: usize| {
        for _ in 0..passes {
            pass(window);
        }
        let [x, y, wide, high] = place(window).unwrap();
        let picture = window.read_rgba_buffer().unwrap();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a place in the window"
        )]
        let [left, top, right, bottom] = [x, y, x + wide, y + high * 0.5].map(|at| at as usize);
        let ground = pixel(&picture, left - 58, top - 58);
        // The film is of one full colour, which is never apart from the ground in every channel.
        let apart = |(x, y): &(usize, usize)| {
            let here = pixel(&picture, *x, *y);
            here.iter().zip(ground).all(|(a, b)| a.abs_diff(b) > 90)
        };
        let above = (top - 58..bottom).flat_map(|y| (left - 58..right + 58).map(move |x| (x, y)));
        above.filter(apart).count()
    };
    let loud = inked(&mut window, 120);
    engine.send(Command::Pause);
    let quiet = inked(&mut window, 120);
    assert!(
        loud > quiet + 100,
        "{loud} points of ink while it sounds, {quiet} after"
    );
}

/// What a cover's colours are stretched over shows no edges: in the dark a byte has few values for
/// them, and without noise whole patches of the window would stand beside each other.
#[test]
fn the_colours_behind_a_page_have_no_steps() {
    // The lowest row of the page and the first of an album's, where nothing else is.
    for (name, y, across) in [("resting", 790, 0..1200), ("album", 2, 500..1000)] {
        for dark in [true, false] {
            let picture = draw(name, dark);
            let row: Vec<_> = across.clone().map(|x| pixel(&picture, x, y)).collect();
            // One patch right beside another: between them there have to be grains of both.
            let runs: Vec<_> = row.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
            let edge = runs.windows(2).find(|two| two[0].min(two[1]) > 12);
            assert_eq!(edge, None, "{name}, {dark}");
            let near = row.windows(2).all(|two| {
                let [a, b] = [two[0], two[1]];
                (0..3).all(|channel| a[channel].abs_diff(b[channel]) <= 2)
            });
            assert!(near, "{name}, {dark}: the noise can be seen");
        }
    }
}

/// Who did not choose that the wave follows the sound has the wave there always was, in silence too.
#[test]
fn the_wave_is_what_it_was_until_it_follows_the_sound() {
    let mut drawn = loaded("playing", false);
    let high = |drawn: &mut Drawn| {
        let [x, y, w, h] = drawn.find("page seek").rect;
        let picture = drawn.picture();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a place in the window"
        )]
        let [left, top, right, bottom] = [x, y, x + w * 0.25, y + h].map(|at| at as usize);
        let inked = |y: &usize| (left..right).any(|x| pixel(&picture, x, *y)[0] < 90);
        (top..bottom).filter(inked).count()
    };
    drawn.engine.sounds([0.0; sung_model::BANDS]);
    let usual = high(&mut drawn);
    drawn.engine.change(|now| {
        Arc::make_mut(&mut now.settings).stage.lively_wave = true;
    });
    drawn.wait(1.0);
    let quiet = high(&mut drawn);
    assert!(usual > quiet + 2, "{usual} high, {quiet} in silence");
}

/// On the stage of words they are lit one after the other for who chose that, and all at once for
/// everybody else.
#[test]
fn the_words_of_the_stage_light_up_in_turn() {
    let mut drawn = loaded("words-by-word", true);
    // "Say my name between the stations" begins at 84 s, a word every 600 ms.
    let mut bright = |seconds: u64, how: LightUp| {
        drawn.engine.change(|now| {
            Arc::make_mut(&mut now.settings).finds.looks.light_up = how;
            let player = Arc::make_mut(&mut now.player);
            player.clock.at = Duration::from_millis(seconds);
            player.clock.rate = 0.0;
            player.status = Status::Paused;
        });
        drawn.wait(2.0);
        let [x, y, w, h] = drawn.find("stage line 8").rect;
        let picture = drawn.picture();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a place in the window"
        )]
        let [left, top, right, bottom] = [x, y, x + w, y + h].map(|at| at as usize);
        let lit = |y: usize| {
            let row = left..right;
            row.filter(|x| pixel(&picture, *x, y)[0] > 220).count()
        };
        (top..bottom).map(lit).sum::<usize>()
    };
    let [one, four, all] = [84_100, 86_000, 87_500].map(|at| bright(at, LightUp::Words));
    let whole = bright(84_100, LightUp::Lines);
    assert!(
        one > 0 && four > one * 2 && all > four,
        "{one}, {four}, {all}"
    );
    assert!(whole.abs_diff(all) < all / 50, "{whole} instead of {all}");
}

/// A page of the scene `name` whose song is paused, so that nothing of it moves by itself.
fn paused(name: &str) -> Drawn {
    let mut drawn = loaded(name, true);
    drawn.engine.change(|now| {
        let player = Arc::make_mut(&mut now.player);
        player.status = Status::Paused;
        player.clock.rate = 0.0;
    });
    drawn.wait(3.0);
    drawn
}

/// The land and the row of records follow where the cover is to stand. The next stage has no such
/// place, and they leave from the one they had.
#[test]
fn a_stage_that_leaves_stays_where_it_was() {
    for name in ["horizon", "records"] {
        let mut drawn = paused(name);
        let before = drawn.picture();
        drawn.engine.change(|now| {
            let settings = Arc::make_mut(&mut now.settings);
            settings.stage.scene = sung_model::Scene::Words;
        });
        drawn.wait(FRAME);
        let leaving = drawn.picture();
        drawn.wait(1.0);
        let gone = drawn.picture();
        // It fades, so one picture is a small part of the way. A setting that let go of its place
        // would be there at once: the disc beside the cover, and the land at the edge.
        for rect in [[820.0, 250.0, 60.0, 150.0], [0.0, 100.0, 100.0, 500.0]] {
            let [step, all] = [&leaving, &gone].map(|one| apart(&before, one, rect));
            assert!(step * 3 < all, "{name}: {step} of {all} in one picture");
        }
    }
}

/// Another song has other colours, and all of the sky has them.
#[test]
fn the_sky_goes_gently_to_the_colours_of_another_song() {
    let mut drawn = paused("horizon");
    let sky = [40.0, 250.0, 60.0, 60.0];
    let first = drawn.picture();
    let mut before = drawn.picture();
    drawn.engine.change(|now| {
        let player = Arc::make_mut(&mut now.player);
        player.track = Some(sung_testkit::track(7));
    });
    let mut steps = Vec::new();
    for _ in 0..60 {
        std::thread::park_timeout(Duration::from_millis(10));
        drawn.wait(FRAME);
        let now = drawn.picture();
        steps.push(apart(&before, &now, sky));
        before = now;
    }
    let far = apart(&first, &before, sky);
    let most = steps.iter().copied().max().unwrap();
    assert!(far > 20, "the colours are only {far} apart");
    assert!(most * 2 < far, "{most} of {far} in one picture");
}

/// It gives way to a turning shape while the next song is fetched.
#[test]
fn the_sign_on_play_has_its_ink_again_after_a_wait() {
    let mut drawn = paused("playing");
    let [x, y, w, h] = drawn.find("page play").rect;
    let sign = [x + w * 0.35, y + h * 0.35, w * 0.3, h * 0.3];
    let before = drawn.picture();
    for status in [Status::Loading, Status::Paused] {
        drawn.engine.change(|now| {
            Arc::make_mut(&mut now.player).status = status.clone();
        });
        drawn.wait(1.0);
    }
    let far = apart(&before, &drawn.picture(), sign);
    assert!(far < 10, "{far} apart");
}

/// The sign on play goes over into the other one, on the bar and on the page: for a moment both are
/// there, and then only the one that is meant, as it would look if it had always been there.
#[test]
fn play_goes_over_into_pause() {
    for (name, key) in [("home", "bar play"), ("playing", "page play")] {
        for dark in [false, true] {
            let mut drawn = loaded(name, dark);
            let [x, y, w, h] = drawn.find(key).rect;
            let half = 0.25 * w.min(h);
            let sign = [
                x + 0.5 * w - half,
                y + 0.5 * h - half,
                2.0 * half,
                2.0 * half,
            ];
            let turn = |drawn: &mut Drawn, status: Status| {
                drawn
                    .engine
                    .change(|now| Arc::make_mut(&mut now.player).status = status);
            };
            let playing = drawn.picture();
            turn(&mut drawn, Status::Paused);
            drawn.wait(3.0 * FRAME);
            let between = drawn.picture();
            let going = drawn.stepper.runtime_mut().elements();
            let signs = |all: &[ElementInfo]| {
                let is_sign = |e: &&ElementInfo| {
                    let inside = e.rect[0] >= x && e.rect[0] < x + w && e.rect[1] >= y;
                    inside
                        && e.key.as_deref().is_some_and(|key| {
                            ["play", "pause"].iter().any(|name| key.starts_with(name))
                        })
                };
                all.iter().filter(is_sign).count()
            };
            drawn.wait(1.0);
            let paused = drawn.picture();
            assert!(apart(&playing, &between, sign) > 100, "{key}");
            assert!(apart(&between, &paused, sign) > 100, "{key}");
            assert_eq!(signs(&going), 2, "{key}");
            assert_eq!(signs(&drawn.stepper.runtime_mut().elements()), 1, "{key}");
        }
    }
}

/// Whatever the cover is and wherever the currents have carried its colours, words can be read on
/// them: no pixel is outside of the band that has the contrast for the quieter of the two inks.
#[test]
fn words_can_be_read_on_the_colours_that_flow() {
    for dark in [false, true] {
        let t = sung_theme::Theme::neutral(dark, false);
        let ink = contrast::luminance(t.on_surface_variant);
        let mut drawn = loaded("flow", dark);
        let mut worst = f32::INFINITY;
        for song in 0..8 {
            drawn.engine.change(|now| {
                let player = Arc::make_mut(&mut now.player);
                player.track = Some(sung_testkit::track(song));
                Arc::make_mut(&mut now.settings).stage.strength = 100;
            });
            // Few pictures and long steps: each one is drawn by the processor in a test.
            for _ in 0..6 {
                std::thread::park_timeout(Duration::from_millis(20));
                drawn.stepper.step_by(0.3).unwrap();
            }
            let picture = drawn.picture();
            // A side of the page where nothing but the colours is.
            for at in 0..3_000 {
                let [r, g, b] = pixel(&picture, 20 + at % 60, 100 + at / 60 * 9);
                let ground = Color::srgb(u32::from_be_bytes([0, r, g, b]));
                let ground = contrast::luminance(ground);
                let (high, low) = (ink.max(ground), ink.min(ground));
                worst = worst.min((high + 0.05) / (low + 0.05));
            }
        }
        println!("{worst:.2}:1 at worst, dark {dark}");
        // A byte has a step, and the grain is one.
        assert!(worst >= contrast::TEXT - 0.1, "{worst:.2}, dark {dark}");
    }
}
