//! How covers are asked for and how many are kept.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use rune::compose::CpuFrame;
use rune::render::cpu_boot::CpuPainter;
use rune::tooling::{HeadlessStepper, HeadlessStepperConfig};
use rune::{AppSpec, Cx, El, el};
use sung_theme::Theme;
use sung_ui::{Cover, Covers, Picture};

/// A 24-bit bitmap of one grey pixel.
fn pixel() -> Arc<[u8]> {
    let mut file =
        b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
    file.resize(54, 0);
    file.extend([128, 128, 128, 0]);
    file.into()
}

fn covers(asked: &Arc<AtomicUsize>, works: bool) -> Covers {
    let asked = Arc::clone(asked);
    let fetch = move |_: &str, _, _| {
        asked.fetch_add(1, Ordering::SeqCst);
        if works {
            Ok(pixel())
        } else {
            Err("no".to_owned())
        }
    };
    Covers::new(Arc::new(|| {}), Arc::new(fetch))
}

#[test]
fn a_cover_is_fetched_once_for_places_of_about_one_size() {
    let asked = Arc::default();
    let covers = covers(&asked, true);
    let first = covers.get("a", 40.0, 1.0);
    assert!(first.wait().is_ok());
    assert_eq!(covers.get("a", 48.0, 1.0).id(), first.id());
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    // A much larger place gets a larger picture.
    assert_ne!(covers.get("a", 480.0, 1.0).id(), first.id());
}

#[test]
fn no_more_than_96_are_kept() {
    let covers = covers(&Arc::default(), true);
    for n in 0..500 {
        covers.get(&n.to_string(), 48.0, 1.0);
        assert!(covers.kept() <= 96);
    }
    assert_eq!(covers.kept(), 96);
}

/// What is asked for ahead of a page is there when the page is, the beginning of it first, and is
/// fetched once.
#[test]
fn covers_asked_for_ahead_come_in_the_order_of_the_page() {
    let ((tell, told), gate) = (channel(), Arc::new(Barrier::new(5)));
    let first = Arc::clone(&gate);
    let fetch = move |address: &str, _, _| {
        if address.starts_with("busy") {
            first.wait();
            first.wait();
        } else {
            tell.send(address.to_owned()).unwrap();
        }
        Ok(pixel())
    };
    let covers = Covers::new(Arc::new(|| {}), Arc::new(fetch));
    // All that load have something to do, or the first to be asked for would be the first to come.
    let busy = ["busy 1", "busy 2", "busy 3", "busy 4"].map(|name| covers.get(name, 48.0, 1.0));
    gate.wait();
    let names: Vec<String> = (0..60).map(|n| format!("{n}")).collect();
    covers.ahead(names.iter().map(String::as_str), 200.0, 1.0);
    // Nobody has to build anything again for them.
    assert_eq!(covers.kept(), 52);
    gate.wait();
    for image in busy {
        assert!(image.wait().is_ok());
    }
    covers.arrived(Instant::now());
    for name in &names[..48] {
        assert!(covers.get(name, 200.0, 1.0).wait().is_ok());
    }
    assert!(covers.get(&names[0], 200.0, 1.0).is_here());
    let order: Vec<String> = told.try_iter().collect();
    assert_eq!(order.len(), 48, "each once, and no more than that");
    // Four load side by side, and every eighth is the one that waited longest.
    let early = order[..16]
        .iter()
        .filter(|name| name.parse::<u32>().unwrap() < 20);
    assert!(early.count() >= 13, "{order:?}");
}

/// What is fetched for another day: the last list first, once each, no more than are kept, and
/// nothing more once the covers are gone or three have failed.
#[test]
fn covers_for_another_day_are_fetched_and_not_kept() {
    const SOON: Duration = Duration::from_secs(20);
    let list = |name: &str, count: usize| -> Vec<Arc<str>> {
        (0..count).map(|n| format!("{name} {n}").into()).collect()
    };
    let ((tell, told), gate) = (channel(), Arc::new(Barrier::new(2)));
    let held = Arc::clone(&gate);
    let fetch = move |address: &str, pixels: u32, _| {
        if address == "held 0" {
            held.wait();
            held.wait();
        }
        tell.send((address.to_owned(), pixels)).unwrap();
        if address.starts_with("bad") {
            return Err("no".to_owned());
        }
        Ok(pixel())
    };
    let covers = Covers::new(Arc::new(|| {}), Arc::new(fetch));
    covers.fetch([(list("large", 200), 160.0), (list("small", 2), 40.0)], 1.5);
    let next = || told.recv_timeout(SOON).unwrap();
    let all: Vec<_> = (0..96).map(|_| next()).collect();
    let first: Vec<_> = all[..3]
        .iter()
        .map(|(name, size)| (&**name, *size))
        .collect();
    assert_eq!(first, [("small 0", 72), ("small 1", 72), ("large 0", 300)]);
    assert_eq!(covers.kept(), 0);
    covers.fetch([(list("bad", 50), 40.0)], 1.0);
    for at in 0..3 {
        assert_eq!(next().0, format!("bad {at}"));
    }
    let more = told.recv_timeout(Duration::from_millis(50));
    assert!(more.is_err(), "there may be no network");
    covers.fetch([(list("held", 50), 40.0)], 1.0);
    gate.wait();
    drop(covers);
    gate.wait();
    // The one it was at is brought to its end.
    assert_eq!(next().0, "held 0");
    assert_eq!(told.recv_timeout(SOON), Err(RecvTimeoutError::Disconnected));
}

/// A large one is up to 5 MiB, and every song that is played asks for one.
#[test]
fn no_more_than_4_large_ones_are_kept() {
    let covers = covers(&Arc::default(), true);
    for n in 0..20 {
        covers.get(&format!("small {n}"), 48.0, 1.0);
    }
    for n in 0..20 {
        covers.get(&format!("large {n}"), 480.0, 1.0);
    }
    assert_eq!(covers.kept(), 24);
}

/// A page with many large covers is built again for the one of the song. If its own took the place
/// of that one, it would be loaded and the page built for as long as the page is open.
#[test]
fn covers_that_show_themselves_leave_the_one_of_the_song_alone() {
    let loaded = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&loaded);
    let fetch = move |address: &str, _, _| {
        count.fetch_add(usize::from(address == "song"), Ordering::SeqCst);
        Ok(pixel())
    };
    let covers = Covers::new(Arc::new(|| {}), Arc::new(fetch));
    for _ in 0..3 {
        assert!(covers.get("song", 480.0, 1.0).wait().is_ok());
        // The page shows the cover of the song as well.
        covers.quiet("song", 480.0, 1.0);
        for n in 0..20 {
            covers.quiet(&format!("page {n}"), 320.0, 1.0);
        }
        assert_eq!(covers.kept(), 9, "eight of the page at most");
    }
    assert_eq!(loaded.load(Ordering::SeqCst), 1);
}

/// Twice the size on a screen of twice the scale is four times the pixels, and no more memory.
#[test]
fn what_is_kept_is_bounded_in_bytes_too() {
    for (scale, listed, large) in [(1_u8, 96, 4), (2, 96, 4), (4, 32, 4)] {
        let covers = covers(&Arc::default(), true);
        for n in 0..200 {
            covers.get(&format!("listed {n}"), 200.0, f32::from(scale));
        }
        assert_eq!(covers.kept(), listed, "at {scale}");
        for n in 0..20 {
            covers.get(&format!("large {n}"), 480.0, f32::from(scale));
        }
        let bytes = |points: usize| (points * usize::from(scale)).pow(2) * 4;
        let small = covers.kept() - large;
        let held = bytes(480) * large + bytes(200) * small;
        assert!(held <= 80 * 1024 * 1024, "at {scale}: {small} and {large}");
        // The newest is there still.
        assert!(covers.kept() >= large);
    }
}

/// The window paints its first frames without a graphics card, and the covers in them are there.
#[test]
fn a_cover_is_here_without_a_graphics_card() {
    let covers = covers(&Arc::default(), true);
    let image = covers.get("a", 200.0, 1.0);
    assert!(image.wait().is_ok());
    assert!(covers.arrived(Instant::now()));
    assert!(covers.get("a", 200.0, 1.0).is_here());
    // Nor does any after it wait for a card that is not there.
    let next = covers.get("b", 200.0, 1.0);
    assert!(next.wait().is_ok());
    covers.arrived(Instant::now());
    assert!(covers.get("b", 200.0, 1.0).is_here());
}

/// Stripes 2 pixels wide, `side` pixels square: gone in a picture that was scaled up.
fn stripes(side: u32) -> Arc<[u8]> {
    let mut file = b"BM".to_vec();
    let row = (side * 3).next_multiple_of(4);
    for word in [54 + row * side, 0, 54, 40, side, side, 0x0018_0001] {
        file.extend(word.to_le_bytes());
    }
    file.resize(54, 0);
    for _ in 0..side {
        let begin = file.len();
        for x in 0..side {
            file.extend([if x / 2 % 2 == 0 { 40 } else { 220 }; 3]);
        }
        file.resize(begin + row as usize, 0);
    }
    file.into()
}

/// One larger than 512 pixels waits for its texture, which never comes where a program draws the
/// window. It is drawn all the same, and stays.
#[test]
fn a_large_cover_does_not_wait_for_ever_for_a_card() {
    let covers = Covers::new(
        Arc::new(|| {}),
        Arc::new(|_: &str, pixels, _| Ok(stripes(pixels))),
    );
    let now = Instant::now();
    assert_eq!(covers.due(now), None);
    let image = covers.get("a", 480.0, SCALE);
    assert!(image.wait().is_ok());
    assert!(!covers.arrived(now), "it may still get there");
    let wait = covers.due(now).unwrap();
    assert!(
        !wait.is_zero() && wait <= Duration::from_secs(1),
        "{wait:?}"
    );
    let later = now + wait;
    assert!(covers.arrived(later));
    assert_eq!(covers.due(later), None);
    for _ in 0..3 {
        assert!(covers.get("a", 480.0, SCALE).is_here());
        assert!(!covers.arrived(later));
    }
    // The next song's does not wait as well.
    let next = covers.get("b", 480.0, SCALE);
    assert!(next.wait().is_ok());
    covers.arrived(later);
    assert!(covers.get("b", 480.0, SCALE).is_here());
}

/// A window that is empty until `side` is set, and then has one cover so large in it.
struct Window {
    covers: Rc<Covers>,
    side: Option<f32>,
    /// Whether it shows the cover of the song that is on.
    song: bool,
}

fn build(window: &Window, _: &mut Cx<Window>) -> El {
    let page = el().w_full().h_full().fill(rune::Color::WHITE);
    let Some(side) = window.side else {
        return page;
    };
    let image = if window.song {
        window.covers.song("song", side, SCALE)
    } else {
        window.covers.get("a", side, SCALE)
    };
    page.child(Cover::new(&Theme::neutral(false, false), Some(image), side).build())
}

const SCALE: f32 = 2.0;
const WINDOW: (f32, f32) = (500.0, 500.0);

/// The same frame, painted without the card.
fn without_card(stepper: &mut HeadlessStepper<Window>, side: u32) -> Option<Vec<u8>> {
    let mut pixels = vec![0_u8; (side * side * 4) as usize];
    let mut painter = CpuPainter::new(1);
    let runtime = stepper.runtime_mut();
    let size = (side, side);
    let row = side as usize * 4;
    CpuFrame::new(
        &mut painter,
        &mut pixels,
        size,
        row,
        false,
        false,
        0.0,
        0.0,
        runtime,
    )
    .draw_ui()
    .ok()?;
    Some(pixels)
}

/// The cover at `address` once it is here.
fn comes(
    covers: &Covers,
    stepper: &mut HeadlessStepper<Window>,
    address: &str,
    side: f32,
) -> Picture {
    let begin = Instant::now();
    loop {
        let picture = covers.get(address, side, SCALE);
        if picture.is_here() {
            return picture;
        }
        assert!(begin.elapsed() < Duration::from_secs(10), "it never comes");
        // Always the same moment: this machine may be slow, and the card is there.
        covers.arrived(begin);
        assert!(stepper.step_frame().is_ok());
        std::thread::park_timeout(Duration::from_millis(2));
    }
}

/// The kinds of pictures that shops, music servers and folders have, each red as a whole. Those
/// that move turn blue after that, and a cover is their first frame.
const KINDS: [(&str, &[u8]); 6] = [
    ("jpeg", include_bytes!("pictures/still.jpg")),
    ("png", include_bytes!("pictures/still.png")),
    ("png that moves", include_bytes!("pictures/moving.apng")),
    ("gif", include_bytes!("pictures/moving.gif")),
    ("webp", include_bytes!("pictures/moving.webp")),
    ("ico", include_bytes!("pictures/still.ico")),
];

/// Rune reads only the kinds that are named among its features. The rest would be empty places.
#[test]
fn every_kind_of_picture_is_drawn() {
    for (kind, file) in KINDS {
        let covers = Rc::new(Covers::new(
            Arc::new(|| {}),
            Arc::new(move |_: &str, _, _| Ok(file.into())),
        ));
        let picture = covers.get("a", 480.0, SCALE);
        assert!(picture.wait().is_ok(), "{kind}: {:?}", picture.error());
        if rune::render::Gpu::test_headless().is_none() {
            continue;
        }
        let state = Window {
            covers,
            side: Some(480.0),
            song: false,
        };
        let spec = AppSpec::without_init("cover", WINDOW, build).with_state(state);
        let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
        let mut stepper = spec.headless_stepper(config).unwrap();
        stepper.step_frame().unwrap();
        let drawn = stepper.read_rgba_buffer().unwrap();
        let inside = (240 * drawn.width as usize + 240) * 4;
        let [red, green, blue] = drawn.bytes[inside..inside + 3] else {
            panic!("a colour has three parts");
        };
        assert!(
            red > 250 && green < 5 && blue < 5,
            "{kind}: {red} {green} {blue}"
        );
    }
}

/// The frame that shows a shelf's cover for the first time does not wait for its texture, or a
/// shelf that is scrolled fast stutters.
#[test]
fn a_cover_larger_than_a_rows_is_on_the_card_before_it_is_shown() {
    if rune::render::Gpu::test_headless().is_none() {
        return;
    }
    let covers = Rc::new(Covers::new(
        Arc::new(|| {}),
        Arc::new(|_: &str, pixels, _| Ok(stripes(pixels))),
    ));
    let state = Window {
        covers: Rc::clone(&covers),
        side: None,
        song: false,
    };
    let spec = AppSpec::without_init("cover", WINDOW, build).with_state(state);
    let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
    let mut stepper = spec.headless_stepper(config).unwrap();
    stepper.step_frame().unwrap();
    // The first one tells whether there is a card, and is not kept waiting for that.
    let first = comes(&covers, &mut stepper, "first", 200.0);
    let begin = Instant::now();
    while !first.is_resident() {
        assert!(begin.elapsed() < Duration::from_secs(10), "there is a card");
        covers.arrived(begin);
        std::thread::park_timeout(Duration::from_millis(2));
    }
    covers.arrived(begin);
    for (n, side) in [200.0, 160.0, 320.0].into_iter().enumerate() {
        let picture = comes(&covers, &mut stepper, &n.to_string(), side);
        assert!(picture.is_resident(), "{side} is left to the frame");
    }
    // A row's costs the frame nothing, and many share one texture.
    let row = comes(&covers, &mut stepper, "row", 48.0);
    assert!(!row.is_resident());
}

/// What is only drawn is held by the card and nowhere else, and is there at once when it is gone
/// back to. The song's can still be read, and is whole in the first frame of another window.
#[test]
fn with_a_card_only_the_songs_cover_keeps_its_pixels() {
    if rune::render::Gpu::test_headless().is_none() {
        return;
    }
    let covers = Covers::new(
        Arc::new(|| {}),
        Arc::new(|_: &str, pixels, _| Ok(stripes(pixels))),
    );
    let covers = Rc::new(covers.on_card());
    let window = |side| {
        let state = Window {
            covers: Rc::clone(&covers),
            side,
            song: false,
        };
        let spec = AppSpec::without_init("cover", WINDOW, build).with_state(state);
        let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
        spec.headless_stepper(config).unwrap()
    };
    let mut first = window(None);
    has_card(&covers, &mut first, "tells");
    first.update(|window, _| window.side = Some(200.0));
    let begin = Instant::now();
    let listed = covers.get("a", 200.0, SCALE);
    while !listed.is_resident() || listed.to_rgba().is_some() {
        assert!(begin.elapsed() < Duration::from_secs(10), "its pixels stay");
        covers.arrived(begin);
        first.step_frame().unwrap();
        std::thread::park_timeout(Duration::from_millis(2));
    }
    covers.arrived(begin);
    first.step_frame().unwrap();
    let shown = first.read_rgba_buffer().unwrap().bytes;
    // Away from it for longer than Rune keeps what nobody draws, and back.
    first.update(|window, _| window.side = None);
    for _ in 0..200 {
        first.step_frame().unwrap();
    }
    assert!(first.read_rgba_buffer().unwrap().bytes != shown);
    first.update(|window, _| window.side = Some(200.0));
    first.step_frame().unwrap();
    assert!(
        first.read_rgba_buffer().unwrap().bytes == shown,
        "it comes back later"
    );

    // The song's cover, in the size of the other test window.
    let song = covers.song("song", 200.0, SCALE);
    assert!(song.wait().is_ok());
    while !covers.song("song", 200.0, SCALE).is_here() {
        assert!(begin.elapsed() < Duration::from_secs(10), "it never comes");
        covers.arrived(begin);
        std::thread::park_timeout(Duration::from_millis(2));
    }
    first.update(|window, _| window.song = true);
    for _ in 0..200 {
        first.step_frame().unwrap();
    }
    assert!(song.to_rgba().is_some(), "it is read");
    let shown = first.read_rgba_buffer().unwrap().bytes;
    let mut second = window(Some(200.0));
    second.update(|window, _| window.song = true);
    second.step_frame().unwrap();
    assert!(
        second.read_rgba_buffer().unwrap().bytes == shown,
        "empty at first"
    );
}

/// Goes on until it is known that there is a card: the `first` picture that was asked for tells.
fn has_card<S: 'static>(covers: &Covers, stepper: &mut HeadlessStepper<S>, first: &str) {
    let begin = Instant::now();
    let first = covers.get(first, 200.0, SCALE);
    while !first.is_resident() {
        assert!(begin.elapsed() < Duration::from_secs(10), "there is a card");
        covers.arrived(begin);
        assert!(stepper.step_frame().is_ok());
        std::thread::park_timeout(Duration::from_millis(2));
    }
    covers.arrived(begin);
}

/// Several small pictures share a texture, and one that is filled again needs the pixels of all of
/// them. Rune does that when the window goes from the processor to the card, just after it opened.
/// Without their pixels the covers of the first page came and went for as long as it was open.
#[test]
fn a_cover_that_shares_a_texture_keeps_its_pixels() {
    if rune::render::Gpu::test_headless().is_none() {
        return;
    }
    let covers = Covers::new(
        Arc::new(|| {}),
        Arc::new(|_: &str, pixels, _| Ok(stripes(pixels))),
    );
    let covers = Rc::new(covers.on_card());
    let build = |covers: &Rc<Covers>, _: &mut Cx<Rc<Covers>>| {
        let theme = Theme::neutral(false, false);
        let cover = |address, side| {
            let picture = covers.quiet(address, side, SCALE);
            Cover::new(&theme, Some(picture), side).build()
        };
        let page = el().w_full().h_full().child(cover("first", 200.0));
        page.child(cover("second", 160.0)).child(cover("row", 48.0))
    };
    let spec = AppSpec::without_init("shelf", WINDOW, build).with_state(Rc::clone(&covers));
    let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
    let mut stepper = spec.headless_stepper(config).unwrap();
    // The first page asks before anybody knows of a card, and goes on asking after that.
    stepper.step_frame().unwrap();
    let page = [("first", 200.0), ("second", 160.0), ("row", 48.0)];
    for (address, side) in page {
        assert!(covers.quiet(address, side, SCALE).wait().is_ok());
    }
    has_card(&covers, &mut stepper, "first");
    let begin = Instant::now();
    for _ in 0..60 {
        covers.arrived(begin);
        stepper.step_frame().unwrap();
    }
    for (address, side) in page {
        let picture = covers.quiet(address, side, SCALE);
        assert!(picture.to_rgba().is_some(), "{address} has no pixels");
    }
}

/// Neither empty nor soft for a moment, whether it is uploaded within the frame or, being larger
/// than 512 pixels, beside it.
#[test]
fn a_cover_that_is_here_is_whole_and_sharp_in_its_first_frame() {
    if rune::render::Gpu::test_headless().is_none() {
        return;
    }
    for points in [48_u16, 200, 480] {
        let side = f32::from(points);
        let covers = Rc::new(Covers::new(
            Arc::new(|| {}),
            Arc::new(|_: &str, pixels, _| Ok(stripes(pixels))),
        ));
        let state = Window {
            covers: Rc::clone(&covers),
            side: None,
            song: false,
        };
        let spec = AppSpec::without_init("cover", WINDOW, build).with_state(state);
        let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
        let mut stepper = spec.headless_stepper(config).unwrap();
        stepper.step_frame().unwrap();
        comes(&covers, &mut stepper, "a", side);
        stepper.update(|window, _| window.side = Some(side));
        stepper.step_frame().unwrap();
        let first = stepper.read_rgba_buffer().unwrap();
        for _ in 0..60 {
            stepper.step_frame().unwrap();
            std::thread::park_timeout(Duration::from_millis(1));
        }
        let last = stepper.read_rgba_buffer().unwrap();
        let own = without_card(&mut stepper, last.width).unwrap();
        // A row through the middle of the cover.
        let middle = usize::from(points) * last.width as usize * 4;
        let row = |bytes: &[u8]| bytes[middle..][..usize::from(points) * 2 * 4].to_vec();
        let levels = row(&last.bytes);
        assert!(
            levels.contains(&40) && levels.contains(&220),
            "the stripes are not sharp at {side}"
        );
        assert!(
            row(&first.bytes) == levels,
            "it changed after it came at {side}"
        );
        assert!(
            row(&own) == levels,
            "it looks otherwise without a card at {side}"
        );
    }
}

/// A list that is scrolled fast has a picture arrive every other frame. Each is there at
/// once: nothing is built again for it, and no fade keeps the frames after it from being cheap.
#[test]
fn a_quiet_cover_is_there_at_once_and_nothing_is_built_for_it() {
    struct Listed {
        covers: Covers,
        builds: Rc<Cell<usize>>,
        room: f32,
    }
    let go = Arc::new(Barrier::new(2));
    let gate = Arc::clone(&go);
    let covers = Covers::new(
        Arc::new(|| {}),
        Arc::new(move |_: &str, _, _| {
            gate.wait();
            Ok(pixel())
        }),
    );
    let builds = Rc::new(Cell::new(0));
    let state = Listed {
        covers,
        builds: Rc::clone(&builds),
        room: 0.0,
    };
    let build = |listed: &Listed, _: &mut Cx<Listed>| {
        listed.builds.set(listed.builds.get() + 1);
        let image = listed.covers.quiet("a", 48.0, SCALE);
        let cover = Cover::new(&Theme::neutral(false, false), Some(image), 48.0).build();
        rune::col().pt(listed.room).child(cover)
    };
    let spec = AppSpec {
        poll: Some(|listed: &mut Listed, _, _| listed.covers.arrived(Instant::now())),
        ..AppSpec::without_init("cover", WINDOW, build)
    }
    .with_state(state);
    let config = HeadlessStepperConfig::default().scale(SCALE).dark(false);
    let mut stepper = spec.headless_stepper(config).unwrap();
    stepper.step_frame().unwrap();
    let seen = |stepper: &mut HeadlessStepper<Listed>| {
        let all = stepper.runtime_mut().elements();
        let is_picture =
            |key: &Option<String>| key.as_deref().is_some_and(|key| key.starts_with("picture"));
        let picture = all.into_iter().find(|one| is_picture(&one.key));
        picture.unwrap().opacity
    };
    assert!(seen(&mut stepper) < 0.01, "it is not there yet");
    let before = builds.get();
    let image = stepper.state().covers.quiet("a", 48.0, SCALE);
    go.wait();
    assert!(image.wait().is_ok());
    let mut film = vec![0.0];
    for frame in 0..60 {
        stepper.step_frame().unwrap();
        film.push(seen(&mut stepper));
        if frame == 4 {
            assert_eq!(builds.get(), before, "the view was built again for it");
            // What is built again meanwhile for another reason goes on with it.
            stepper.update(|listed, _| listed.room = 8.0);
        }
    }
    assert!(film.windows(2).all(|two| two[0] <= two[1]), "{film:?}");
    let between = film.iter().filter(|seen| (0.01..0.99).contains(*seen));
    assert_eq!(between.count(), 0, "it fades: {film:?}");
    assert!(film[60] > 0.99, "{film:?}");
}

/// The view is built again for one that something else depends on, and for one that failed.
#[test]
fn what_needs_a_cover_is_told_when_it_comes() {
    let now = Instant::now();
    for (works, asked_for, told) in [
        (true, "quiet", false),
        (true, "both", true),
        (true, "loud", true),
        (false, "quiet", true),
    ] {
        let go = Arc::new(Barrier::new(2));
        let gate = Arc::clone(&go);
        let fetch = move |_: &str, _, _| {
            gate.wait();
            if works {
                Ok(pixel())
            } else {
                Err(String::new())
            }
        };
        let covers = Covers::new(Arc::new(|| {}), Arc::new(fetch));
        let mut image = None;
        if asked_for != "loud" {
            image = Some(covers.quiet("a", 48.0, 1.0));
        }
        if asked_for != "quiet" {
            image = Some(covers.get("a", 48.0, 1.0));
        }
        assert!(!covers.arrived(now));
        go.wait();
        assert_eq!(image.unwrap().wait().is_ok(), works);
        assert_eq!(covers.arrived(now), told, "{asked_for}, {works}");
        assert!(!covers.arrived(now), "it is told once");
        assert_eq!(covers.quiet("a", 48.0, 1.0).is_here(), works);
    }
}

#[test]
fn a_cover_that_failed_is_tried_again() {
    let asked = Arc::default();
    let covers = covers(&asked, false);
    let image = covers.get("a", 48.0, 1.0);
    assert!(image.wait().is_err());
    // It may have failed before `get` came back. Then it was never on its way, and nothing arrives.
    covers.arrived(Instant::now());
    drop(image);
    let _again = covers.get("a", 48.0, 1.0);
    let begin = Instant::now();
    while asked.load(Ordering::SeqCst) < 2 {
        assert!(
            begin.elapsed() < Duration::from_secs(10),
            "it was not tried again"
        );
        std::thread::park_timeout(Duration::from_millis(2));
    }
}

/// Holds everybody who fetches until it is opened, and tells who came.
#[derive(Default)]
struct Gate {
    state: Mutex<(Vec<String>, bool)>,
    bell: Condvar,
}

impl Gate {
    fn covers(self: &Arc<Self>) -> Covers {
        let gate = Arc::clone(self);
        let fetch = move |address: &str, _, _| {
            let mut state = gate.state.lock();
            state.0.push(address.to_owned());
            gate.bell.notify_all();
            gate.bell.wait_while(&mut state, |state| !state.1);
            Ok(pixel())
        };
        Covers::new(Arc::new(|| {}), Arc::new(fetch))
    }

    /// Waits until so many came. `false` if they do not.
    fn came(&self, count: usize, time: Duration) -> bool {
        let mut state = self.state.lock();
        let too_few = |state: &mut (Vec<String>, bool)| state.0.len() < count;
        !self
            .bell
            .wait_while_for(&mut state, too_few, time)
            .timed_out()
    }

    fn open(&self) {
        self.state.lock().1 = true;
        self.bell.notify_all();
    }

    fn names(&self) -> Vec<String> {
        let mut names = self.state.lock().0.clone();
        names.sort_unstable();
        names
    }
}

const LONG: Duration = Duration::from_secs(10);
/// How long nothing has to happen to be sure that it will not.
const QUIET: Duration = Duration::from_millis(200);

/// Twenty come with a page. Each is fetched once, whoever does it.
#[test]
fn sixteen_covers_are_fetched_at_a_time_where_they_come_from_a_server() {
    let gate = Arc::new(Gate::default());
    let covers = gate.covers();
    // Rune's four have something to do, or one of them might wait for a cover that is on its way
    // early.
    let mut names: Vec<String> = (0..4).map(|n| format!("/music/{n}.jpg")).collect();
    let mut images: Vec<Picture> = names
        .iter()
        .map(|name| covers.get(name, 48.0, 1.0))
        .collect();
    assert!(gate.came(4, LONG));
    let far: Vec<String> = (0..20)
        .map(|n| format!("https://pictures.test/{n}"))
        .collect();
    images.extend(far.iter().map(|name| covers.get(name, 48.0, 1.0)));
    // Drawn again before any is there.
    for name in &far {
        covers.get(name, 48.0, 1.0);
    }
    assert!(gate.came(16, LONG), "only {:?}", gate.names());
    assert!(!gate.came(17, QUIET), "too many: {:?}", gate.names());
    gate.open();
    for image in &images {
        assert!(image.wait().is_ok());
    }
    names.extend(far);
    names.sort_unstable();
    assert_eq!(gate.names(), names);
}

/// Those in files are read, or cut by a program, and more at a time are not faster.
#[test]
fn covers_of_ones_own_are_read_four_at_a_time() {
    let gate = Arc::new(Gate::default());
    let covers = gate.covers();
    for n in 0..20 {
        covers.get(&format!("/music/{n}.jpg"), 48.0, 1.0);
    }
    assert!(gate.came(4, LONG));
    assert!(!gate.came(5, QUIET), "too many: {:?}", gate.names());
    gate.open();
}

#[test]
fn no_cover_is_fetched_after_the_window_is_gone() {
    let gate = Arc::new(Gate::default());
    let covers = gate.covers();
    for n in 0..4 {
        covers.get(&format!("/music/{n}.jpg"), 48.0, 1.0);
    }
    assert!(gate.came(4, LONG));
    for n in 0..20 {
        covers.get(&format!("https://pictures.test/{n}"), 48.0, 1.0);
    }
    assert!(gate.came(16, LONG));
    drop(covers);
    gate.open();
    assert!(!gate.came(17, QUIET), "too many: {:?}", gate.names());
}
