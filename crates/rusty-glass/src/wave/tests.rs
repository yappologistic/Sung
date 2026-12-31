use super::*;

const FRAME: f32 = 1.0 / 60.0;
const FLAT: Way = Way::Straight([0.0, 0.0], [1.0, 0.0]);

/// Numbers that look random and are the same in every run, from 0 to 1.
fn dice(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    f32::from(u16::try_from(*seed >> 16).unwrap()) / 65535.0
}

/// How far beside the way a line is at `x`.
fn off(points: &[[f32; 2]], x: f32) -> f32 {
    let at = points.partition_point(|p| p[0] < x);
    let at = at.clamp(1, points.len() - 1);
    let ([ax, ay], [bx, by]) = (points[at - 1], points[at]);
    ay + (by - ay) * ((x - ax) / (bx - ax).max(1e-6)).clamp(0.0, 1.0)
}

/// Whatever the phase, the height and the length: a line ends where it is to end, has no corner
/// that could be seen, and stays within its height.
#[test]
fn a_line_ends_where_it_ends_and_has_no_corners() {
    let mut seed = 5;
    for round in 0..400 {
        let [high, long] = [BAR, [BAR[0], UNKNOWN], RING][round % 3];
        let crest = Crest {
            height: high * dice(&mut seed),
            long,
            phase: dice(&mut seed),
        };
        let scale = [1.0, 1.25, 2.0, 3.0][round % 4];
        let from = 50.0 * dice(&mut seed);
        let to = from + 300.0 * dice(&mut seed) * dice(&mut seed);
        let Some((points, pen)) = course(FLAT, [from, to], 4.0, scale, crest) else {
            assert!(to - from <= 0.0);
            continue;
        };
        let (first, last) = (points[0], points[points.len() - 1]);
        assert!((first[0] - pen * 0.5 - from).abs() < 1e-3, "{crest:?}");
        assert!((last[0] + pen * 0.5 - to).abs() < 1e-3, "{crest:?}");
        // As much as it takes for the edges that are covered twice.
        let thick = pen + 2.0 * TWICE / scale;
        assert!((thick - 4.0_f32.min(to - from)).abs() < 0.35, "{pen}");
        let room = to - from - 4.0_f32.min(to - from);
        let height = crest.height * range(room, 0.0, long * 0.5);
        for two in points.windows(2) {
            let [[ax, ay], [bx, by]] = [two[0], two[1]];
            assert!(bx >= ax && ay.abs() <= height + 1e-3, "{two:?}");
            let middle = f32::midpoint(ax, bx);
            let curve = height * ((middle / long + crest.phase) * TAU).sin();
            // An eighth of a pixel is too little for an eye.
            let beside = (f32::midpoint(ay, by) - curve).abs() * scale;
            assert!(beside < 0.125, "{beside} on {crest:?} at {scale}");
        }
    }
}

/// A little later, a little lower or a little longer it is nearly the same line.
#[test]
fn a_line_does_not_jump() {
    let mut seed = 11;
    let draw = |to: f32, crest| course(FLAT, [0.0, to], 4.0, 2.0, crest).unwrap().0;
    for _ in 0..200 {
        let to = 5.0 + 200.0 * dice(&mut seed);
        // Also over the end of a wave, where the phase begins again.
        let phase = 1.0 - 0.004 * dice(&mut seed);
        let crest = Crest {
            height: 3.0 * dice(&mut seed),
            long: 40.0,
            phase,
        };
        let before = draw(to, crest);
        let changes = [
            (to, crest.phase + 0.004, crest.height),
            (to, crest.phase, crest.height * 0.99),
            (to, crest.phase, 0.0_f32.max(crest.height - 0.02)),
            (to + 0.1, crest.phase, crest.height),
        ];
        for (long, phase, height) in changes {
            let after = draw(
                long,
                Crest {
                    phase: phase.fract(),
                    height,
                    ..crest
                },
            );
            for x in (0_u8..200).map(f32::from).take_while(|x| *x < to) {
                let moved = (off(&before, x) - off(&after, x)).abs();
                assert!(moved < 0.12, "{moved} at {x} of {to}, {crest:?}");
            }
        }
        // It runs as one piece, corners and all, or it would flicker.
        let ran = 0.3 * dice(&mut seed);
        let after = draw(
            to,
            Crest {
                phase: (crest.phase + ran).fract(),
                ..crest
            },
        );
        for x in (3_u8..200).map(f32::from).take_while(|x| x + 15.0 < to) {
            let moved = (off(&before, x + ran * 40.0) - off(&after, x)).abs();
            assert!(moved < 0.01, "{moved} at {x} of {to}, {crest:?}");
        }
    }
}

#[test]
fn a_ring_is_a_wave_about_its_circle() {
    let (middle, radius) = ([24.0; 2], 20.4);
    let around = radius * TAU;
    for (height, share) in [(0.0, 1.0), (1.6, 0.6), (0.4, 0.9)] {
        let crest = Crest {
            height,
            long: 15.0,
            phase: 0.3,
        };
        let span = [-2.0, share * around + 2.0];
        let (points, _) = course(Way::Round(middle, radius), span, 4.0, 2.0, crest).unwrap();
        let from = |p: &[f32; 2]| (p[0] - middle[0]).hypot(p[1] - middle[1]) - radius;
        let far = points.iter().map(from).fold(0.0_f32, |a, b| a.max(b.abs()));
        assert!((far - height).abs() < 0.05, "{far} for {height}");
        for two in points.windows(2) {
            let long = (two[0][0] - two[1][0]).hypot(two[0][1] - two[1][1]);
            assert!(long < 1.8, "{long}");
        }
    }
}

/// What is no line is none, and nothing takes more than there is room for.
#[test]
fn lines_of_any_size_are_drawn_or_left_out() {
    let odd = [
        0.0,
        -1.0,
        1e-9,
        1.0,
        40.0,
        5e3,
        1e6,
        1e30,
        f32::NAN,
        f32::INFINITY,
    ];
    for way in [FLAT, Way::Round([0.0; 2], 20.0)] {
        for long in odd {
            for pen in odd {
                for (height, wave, scale) in
                    odd.iter().flat_map(|a| odd.map(|b| (a.min(1e6), b, *a)))
                {
                    let crest = Crest {
                        height,
                        long: wave,
                        phase: 0.5,
                    };
                    let Some((points, pen)) = course(way, [0.0, long], pen, scale, crest) else {
                        continue;
                    };
                    let name = format!("{long} {crest:?} {scale}");
                    assert!(points.len() <= usize::from(PIECES) * 2, "{name}");
                    assert!(pen > 0.0 && pen.is_finite(), "{name}");
                    assert!(
                        points.as_flattened().iter().all(|v| v.is_finite()),
                        "{name}"
                    );
                }
            }
        }
    }
}

fn run(on: bool, calm: bool) -> Run {
    Run {
        on,
        calm,
        color: Color::BLACK,
        tint: None,
    }
}

/// Every history of what an app, a hand and a page that scrolls can do. A wave asks for a frame if
/// it will look different, it is high only where it may be, and it never leaps while it is seen.
#[test]
fn a_wave_asks_for_frames_only_while_it_moves() {
    let mut seed = 3;
    let mut rested = [0; 2];
    for _ in 0..60 {
        let mut wave = Wave::new("place");
        let (mut on, mut calm, mut held, mut seen) = (false, false, false, true);
        let (drawn, _alive) = wave.aim(run(on, calm));
        wave.see(seen);
        for _ in 0..12 {
            let said = (on, calm);
            match dice(&mut seed) {
                0.0..0.35 => on = !on,
                0.35..0.45 => calm = !calm,
                0.45..0.75 => {
                    held = !held;
                    wave.hold(held);
                }
                _ => {
                    seen = !seen;
                    wave.see(seen);
                }
            }
            // The view runs only for what an app says.
            if (on, calm) != said {
                let before = drawn.shown.get().crest.height;
                let _again = wave.aim(run(on, calm));
                let after = drawn.shown.get().crest.height;
                assert!(calm || (after - before).abs() < 1e-6, "{before} to {after}");
            }
            let mut asked = false;
            for _ in 0..90 {
                let (before, rev) = (drawn.shown.get(), drawn.rev.get());
                asked = wave.step(FRAME);
                let after = drawn.shown.get();
                assert_eq!(after != before, drawn.rev.get() != rev);
                assert!(asked || !seen || after == before, "it moves and says no");
                let leap = (after.crest.height - before.crest.height).abs();
                assert!(leap < 0.5 || !seen, "{leap}");
            }
            let high = drawn.shown.get().crest.height;
            let wanted = if on && !calm && !held { BAR[0] } else { 0.0 };
            assert!((high - wanted).abs() < 0.01, "{high} for {wanted}");
            assert_eq!(asked, seen && wanted > 0.0);
            rested[usize::from(asked)] += 1;
        }
    }
    assert!(rested.iter().all(|count| *count > 50), "{rested:?}");
}

/// A hand is gone with the slider it held.
#[test]
fn a_wave_that_comes_back_is_in_no_hand() {
    let mut wave = Wave::new("place");
    let first = wave.aim(run(true, false));
    wave.hold(true);
    drop(first);
    let (drawn, _alive) = wave.aim(run(true, false));
    assert!((drawn.shown.get().crest.height - BAR[0]).abs() < 1e-6);
}
