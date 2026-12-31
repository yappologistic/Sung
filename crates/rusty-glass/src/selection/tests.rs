//! How a marker moves in a hand and out of it.

use super::*;

const FRAME: f32 = 1.0 / 60.0;

fn row() -> Row {
    Row::new([40.0, 90.0, 60.0].into_iter())
}

/// A marker on the choice `on`, as a view that was drawn left it. It is there for as long as the
/// second of these.
fn marker(on: usize, env: &Env) -> (Marker, Rc<()>) {
    let mut marker = Marker::new("row");
    aim(&mut marker, on, env);
    let alive = marker.hold().1;
    (marker, alive)
}

fn aim(marker: &mut Marker, on: usize, env: &Env) {
    let row = row();
    marker.aim((Axis::X, 40.0, row.total), row.span(on), Color::BLACK, env);
}

/// Left and right end as they are drawn.
fn ends(marker: &Marker) -> [f32; 2] {
    let (way, [before, after]) = (&marker.lives.forward, marker.base);
    let from = before + way.offset.get()[0];
    [
        from,
        from + way.wide.get() * (marker.total - before - after),
    ]
}

#[test]
fn a_held_marker_is_as_long_as_the_choices_under_it() {
    let row = row();
    for (at, span) in row.spans.iter().enumerate() {
        let middle = f32::midpoint(span[0], span[1]);
        let held = row.held(middle).unwrap();
        assert!((held[0] - span[0]).abs() + (held[1] - span[1]).abs() < 1e-3);
        assert_eq!(row.at(middle), Some(at));
    }
    let mut last = row.held(-400.0).unwrap();
    assert!((-SLACK..0.0).contains(&last[0]), "{last:?}");
    for step in -399..600_i16 {
        let now = row.held(f32::from(step)).unwrap();
        assert!(now[1] - now[0] >= 40.0 && now[1] <= row.total + SLACK);
        for (now, last) in now.iter().zip(last) {
            // Half of what the length changes comes to the way of the middle.
            assert!((0.0..1.5).contains(&(now - last)), "{last} to {now}");
        }
        last = now;
    }
    assert_eq!([row.at(-1e9), row.at(1e9)], [Some(0), Some(2)]);
    let none = Row::new(std::iter::empty());
    assert!(none.held(3.0).is_none() && none.at(3.0).is_none());
}

/// A marker that is taken where it is stays under the hand, also when that turns round, and has the
/// speed of the hand when it is let go.
#[test]
fn a_marker_goes_with_the_hand_that_has_it() {
    let env = Env::default();
    let (mut marker, _alive) = marker(0, &env);
    let row = row();
    let off = marker.grab(30.0);
    marker.lead(row.held(30.0 - off).unwrap(), false);
    let mut hand = 30.0;
    let mut most = 0.0_f32;
    for tick in 0..60_u8 {
        let by = if tick < 24 { 5.0 } else { -3.0 };
        hand += by;
        let to = row.held(hand - off).unwrap();
        marker.lead(to, true);
        let front = usize::from(by > 0.0);
        let now = ends(&marker);
        // What a press adds to its size, and a change of hands to its length, has a frame or two.
        if (4..24).contains(&tick) || tick > 34 {
            let apart = (now[front] - to[front]).abs();
            assert!(apart <= LIFT * 1.2 + 0.1, "{now:?} for {to:?} in {tick}");
        }
        most = most.max(now[1] - now[0]);
        marker.step(FRAME);
    }
    assert!(most > 100.0, "it does not stretch: {most}");
    let before = ends(&marker);
    marker.let_go(row.span(0), -180.0);
    aim(&mut marker, 0, &env);
    marker.step(FRAME);
    let after = ends(&marker);
    let speed = (after[0] - before[0]) / FRAME;
    assert!((-240.0..-90.0).contains(&speed), "{before:?} {after:?}");
}

/// Hands that take it, throw it, press and change their minds, and a view that says something else
/// at any moment: it stays on its bar, never jumps, and comes to rest on what the view marks.
#[test]
fn a_marker_never_jumps_and_always_comes_home() {
    let mut dice = 5_u32;
    let mut below = |most: u32| {
        dice ^= dice << 13;
        dice ^= dice >> 17;
        dice ^= dice << 5;
        (dice >> 8) % most
    };
    let env = Env::default();
    let (mut marker, _alive) = marker(1, &env);
    let row = row();
    let (mut home, mut hand) = (1, None::<(f32, f32)>);
    let point = |v: u32| f32::from(u8::try_from(v).unwrap()) - 20.0;
    for tick in 0..20_000 {
        let before = ends(&marker);
        let mut by = 0.0;
        match (below(12), hand) {
            (0, None) => {
                let at = point(below(230));
                let off = marker.grab(at);
                marker.lead(row.held(at - off).unwrap(), false);
                hand = Some((at, off));
            }
            (1, Some((at, off))) => {
                let on = row.at(at - off).filter(|_| below(4) > 0);
                marker.let_go(on.and_then(|on| row.span(on)), 400.0);
                if below(3) > 0 {
                    home = on.unwrap_or(home);
                }
                aim(&mut marker, home, &env);
                hand = None;
            }
            (2..8, Some((at, off))) => {
                by = point(below(30)) + 5.0;
                marker.lead(row.held(at + by - off).unwrap(), true);
                hand = Some((at + by, off));
            }
            (8, _) => {
                home = usize::try_from(below(3)).unwrap();
                aim(&mut marker, home, &env);
            }
            (9, _) => marker.press(row.span(usize::try_from(below(4)).unwrap())),
            _ => {}
        }
        let now = ends(&marker);
        // The hand moves an edge by as much as itself, and nothing else moves any before time does.
        for (now, before) in now.iter().zip(before) {
            let jump = (now - before).abs();
            assert!(jump <= by.abs() * 1.5 + 0.01, "{before} to {now}, {tick}");
        }
        marker.step(FRAME);
        let [low, high] = ends(&marker);
        assert!(low >= -SLACK - 0.1 && high <= row.total + SLACK + 0.1);
        assert!(high - low >= 1.0, "{low} {high}");
    }
    marker.let_go(None, f32::NAN);
    marker.press(None);
    aim(&mut marker, home, &env);
    let frames = (0..100).take_while(|_| marker.step(FRAME)).count();
    assert!(frames < 60, "it rests after {frames} frames");
    assert_eq!(ends(&marker), row.span(home).unwrap());
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
}

/// Without motion it is where the hand is, at once and no larger. To another choice it does not go:
/// it fades and comes back there, and nobody sees it in between.
#[test]
fn a_marker_without_motion_fades_and_does_not_travel() {
    let env = Env {
        reduced_motion: true,
        ..Env::default()
    };
    let (mut marker, _alive) = marker(0, &env);
    let row = row();
    marker.press(row.span(2));
    marker.step(FRAME);
    assert_eq!(ends(&marker), [0.0, 40.0]);
    let off = marker.grab(20.0);
    for at in [30.0, 70.0, 120.0] {
        let to = row.held(at - off).unwrap();
        marker.lead(to, true);
        marker.step(FRAME);
        let now = ends(&marker);
        assert!((now[0] - to[0]).abs() + (now[1] - to[1]).abs() < 0.02);
    }
    let mut left = ends(&marker);
    marker.let_go(row.span(1), 400.0);
    for on in [1, 0, 2] {
        aim(&mut marker, on, &env);
        marker.press(None);
        let there = row.span(on).unwrap();
        let (mut last, mut least, mut frames) = (1.0, 1.0_f32, 0);
        while marker.step(FRAME) {
            frames += 1;
            let (now, seen) = (ends(&marker), marker.lives.opacity.get());
            assert!(
                [left, there].iter().any(|at| near(now, *at)),
                "{now:?} of {left:?}, {there:?}"
            );
            assert!((0.0..=1.0).contains(&seen), "{seen}");
            assert!((seen - last).abs() < 0.6, "{last} to {seen}");
            (last, least) = (seen, least.min(seen));
        }
        assert_eq!(ends(&marker), there);
        assert!(least < FADED && last > 0.99, "{least} to {last}");
        assert!((6..20).contains(&frames), "{frames} frames");
        left = there;
    }
    // Asked for again before it has left, it stays.
    aim(&mut marker, 0, &env);
    marker.step(FRAME);
    aim(&mut marker, 2, &env);
    while marker.step(FRAME) {
        assert_eq!(ends(&marker), left);
    }
    assert!(marker.lives.opacity.get() > 0.99);
}

/// One event of a drag that was pressed at `start` and is at `now`.
pub(crate) fn event(phase: Phase, start: f32, now: f32) -> Drag {
    Drag {
        phase,
        x: now,
        y: 20.0,
        w: 190.0,
        h: 40.0,
        start_x: start,
        start_y: 20.0,
        dx: now - start,
        dy: 0.0,
        data: 0.0,
        data_xy: [0.0; 2],
        data_rect: [0.0; 4],
        clicks: 1,
        cancelled: false,
        escaped: false,
        rtl: false,
        touch: false,
        window: [now, 20.0],
        screen: None,
        edge: None,
        press_mods: rune::Mods::default(),
        velocity: [0.0; 2],
        time: 0.0,
        frame_id: 0,
        telemetry: rune::el::PointerTelemetry::default(),
    }
}

/// A dialog that opens in the moment of a press takes the press away, and then the end of it can
/// come before its beginning. The marker is not held for good by a hand that is not there.
#[test]
fn a_press_that_was_taken_away_holds_no_marker() {
    let env = Env::default();
    let (mut marker, _alive) = marker(1, &env);
    let row = row();
    let mut end = event(Phase::Up, 170.0, 170.0);
    end.cancelled = true;
    assert_eq!(carry(&mut marker, &row, Axis::X, &mut end), None);
    let mut start = event(Phase::Down, 170.0, 170.0);
    assert_eq!(carry(&mut marker, &row, Axis::X, &mut start), None);
    aim(&mut marker, 1, &env);
    while marker.step(FRAME) {}
    assert_eq!(ends(&marker), row.span(1).unwrap());
}

/// It is held from the first move on, by the point at which it was pressed.
#[test]
fn a_marker_is_taken_where_it_was_pressed() {
    let env = Env::default();
    let (mut marker, _alive) = marker(1, &env);
    let row = row();
    let [low, high] = row.span(1).unwrap();
    let mut drag = event(Phase::Down, low + 10.0, low + 10.0);
    carry(&mut marker, &row, Axis::X, &mut drag);
    (drag.phase, drag.x) = (Phase::Move, low + 16.0);
    carry(&mut marker, &row, Axis::X, &mut drag);
    let held = row.held(f32::midpoint(low, high) + 6.0).unwrap();
    assert_eq!([marker.low.to, marker.high.to], held);
    (drag.phase, drag.x) = (Phase::Up, low + 80.0);
    assert_eq!(carry(&mut marker, &row, Axis::X, &mut drag), Some(2));
}
