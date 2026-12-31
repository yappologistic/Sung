use super::*;

const BAR: Form = Form {
    length: 240.0,
    thick: 4.0,
    gap: 4.0,
    ring: false,
    wave: None,
};
const RING: Form = Form {
    length: 113.0,
    ring: true,
    ..BAR
};
const FRAME: f32 = 1.0 / 60.0;

fn moved(form: Form, value: Option<f32>, env: &Env) -> (Progress, Rc<()>) {
    let mut progress = Progress::new("work");
    let (_, alive) = progress.aim(form, value, env);
    progress.see(true);
    (progress, alive)
}

fn bars(progress: &Progress) -> [[f32; 4]; PARTS] {
    let [forward, _] = &progress.lives.bars;
    std::array::from_fn(|at| forward[at].get())
}

/// The way of the arc: where it begins and ends, in turns.
fn arc(progress: &Progress) -> [f32; 2] {
    let turn = progress.lives.turn.get() / TAU;
    [turn, turn + progress.lives.arc.get()[1]]
}

/// How far two places on a ring are apart, in turns.
fn apart(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(1.0);
    d.min(1.0 - d)
}

#[test]
fn known_work_has_a_line_a_gap_and_the_rest() {
    let (progress, _alive) = moved(BAR, Some(0.5), &Env::default());
    let [before, between, behind, ahead, after] = bars(&progress);
    assert_eq!(ahead, [0.0, 0.0, 122.0, 4.0]);
    assert_eq!(behind, [126.0, 0.0, 114.0, 4.0]);
    for none in [before, between, after] {
        assert_eq!(none, [0.0; 4]);
    }
    // The other way round it is a mirror of that.
    let [_, backward] = &progress.lives.bars;
    assert_eq!(backward[3].get(), [118.0, 0.0, 122.0, 4.0]);
}

/// The two ends of the way, and a line that is not as long as it is thick.
#[test]
fn a_line_begins_as_a_dot_that_grows() {
    let (progress, _alive) = moved(BAR, Some(0.0), &Env::default());
    let [.., behind, ahead, _] = bars(&progress);
    assert_eq!((ahead[2], behind), (0.0, [0.0, 0.0, 240.0, 4.0]));
    let mut last = 0.0;
    for step in 1..=20_u8 {
        let (progress, _alive) = moved(BAR, Some(f32::from(step) / 1000.0), &Env::default());
        let [.., ahead, _] = bars(&progress);
        assert!(ahead[2] >= last && ahead[2] - last < 0.7, "{ahead:?}");
        assert!(ahead[3] <= 4.0 && ahead[0] >= 0.0);
        last = ahead[2];
    }
    let (progress, _alive) = moved(BAR, Some(1.0), &Env::default());
    let [.., behind, ahead, _] = bars(&progress);
    assert_eq!((ahead[2], behind[2]), (240.0, 0.0));
}

/// Nothing leaves the bar, nothing overlaps, and nothing jumps, for the whole cycle and over its
/// end.
#[test]
fn the_lines_run_on_without_a_jump() {
    let (mut progress, _alive) = moved(BAR, None, &Env::default());
    let mut last = bars(&progress);
    let mut longest = 0.0_f32;
    for frame in 0..320 {
        assert!(progress.step(FRAME));
        let now = bars(&progress);
        for (part, before) in now.iter().zip(&last) {
            let ends = |[x, _, w, _]: [f32; 4]| [x, x + w];
            let [from, to] = ends(*part);
            assert!(from >= 0.0 && to <= 240.0 + 1e-3, "{part:?}");
            if part[2] > 4.0 && before[2] > 4.0 {
                for (a, b) in ends(*part).into_iter().zip(ends(*before)) {
                    // The curve is steepest at its end.
                    assert!((a - b).abs() < 30.0, "{before:?} to {part:?} in {frame}");
                }
            }
        }
        let [before, between, behind, ahead, after] = now;
        let seen = [before, after, between, ahead, behind].into_iter();
        let mut end = 0.0;
        // A dot that only begins to grow lies over the gap that opens.
        for part in seen.filter(|part| part[3] >= 4.0) {
            assert!(part[0] >= end - 1e-3, "{now:?} in frame {frame}");
            end = part[0] + part[2];
        }
        longest = longest.max(ahead[2]);
        last = now;
    }
    assert!(longest > 120.0, "{longest}");
}

/// Compose's numbers at a few times.
#[test]
fn the_arc_goes_round_as_material_has_it() {
    for (time, turn, sweep) in [
        (0.0, 0.0, 0.1),
        (1.5, 1.0, 0.87 - 0.77 * (1.0 - ARC_EASING.eval(0.5))),
        (3.0, 2.0, 0.87),
        (4.5, 3.0, 0.87 - 0.77 * ARC_EASING.eval(0.5)),
        (5.999_999, 4.0, 0.1),
    ] {
        let [at, share] = ring(time);
        assert!((at - turn).abs() < 1e-3, "{at} at {time}");
        assert!((share - sweep).abs() < 1e-3, "{share} at {time}");
    }
}

/// From whatever moment on: the size of a download is known, and later that of the next is not.
#[test]
fn nothing_jumps_when_the_length_is_known() {
    for (form, frames) in [(BAR, 105), (RING, 360)] {
        for start in (0..frames).step_by(7) {
            let (mut progress, _alive) = moved(form, None, &Env::default());
            for _ in 0..start {
                progress.step(FRAME);
            }
            let mut last = (bars(&progress), arc(&progress));
            for value in [Some(0.4), None, Some(0.9), None] {
                let _ = progress.aim(form, value, &Env::default());
                for frame in 0..9 {
                    let now = (bars(&progress), arc(&progress));
                    if form.ring {
                        for (a, b) in now.1.into_iter().zip(last.1) {
                            assert!(apart(a, b) < 0.1, "{last:?} to {now:?}");
                        }
                    } else {
                        for (a, b) in now.0.iter().zip(&last.0) {
                            assert!((a[2] - b[2]).abs() < 30.0, "{last:?} to {now:?}, {frame}");
                        }
                    }
                    last = now;
                    progress.step(FRAME);
                }
            }
        }
    }
}

#[test]
fn known_work_comes_to_rest_and_unknown_work_only_out_of_sight() {
    for form in [BAR, RING] {
        let (mut progress, _alive) = moved(form, Some(0.2), &Env::default());
        assert!(!progress.step(FRAME));
        let _ = progress.aim(form, Some(0.8), &Env::default());
        let frames = (0..300).take_while(|_| progress.step(FRAME)).count();
        assert!((20..120).contains(&frames), "{frames}");
        let _ = progress.aim(form, None, &Env::default());
        assert!((0..600).all(|_| progress.step(FRAME)));
        progress.see(false);
        assert!(!progress.step(FRAME));
        progress.see(true);
        assert!(progress.step(FRAME));
    }
}

#[test]
fn nothing_travels_where_motion_is_reduced() {
    let calm = Env {
        reduced_motion: true,
        ..Env::default()
    };
    for form in [BAR, RING] {
        let (mut progress, _alive) = moved(form, None, &calm);
        let still = (bars(&progress), arc(&progress));
        let mut strengths = vec![];
        for _ in 0..240 {
            assert!(progress.step(FRAME));
            assert_eq!((bars(&progress), arc(&progress)), still);
            strengths.push(progress.lives.strength.get());
        }
        let least = strengths.iter().copied().fold(1.0, f32::min);
        let most = strengths.iter().copied().fold(0.0, f32::max);
        assert!((least - FAINT).abs() < 0.01 && most > 0.99);
        assert!(
            strengths
                .windows(2)
                .all(|two| (two[0] - two[1]).abs() < 0.02)
        );
        // And a value is there at once.
        let _ = progress.aim(form, Some(0.5), &calm);
        let at = (bars(&progress), arc(&progress));
        assert!(!progress.step(FRAME));
        assert_eq!((bars(&progress), arc(&progress)), at);
        assert!((progress.lives.strength.get() - 1.0).abs() < 1e-6);
    }
}

/// Known and unknown work have waves of different lengths. One lies down before it changes to the
/// other, and neither its height nor its end leaps on the way.
#[test]
fn a_wave_lies_down_to_change_its_length() {
    let waves = [(BAR, wave::BAR), (RING, wave::RING)];
    for (form, wave @ [most, long]) in waves {
        let form = Form {
            wave: Some(wave),
            ..form
        };
        let (mut progress, _alive) = moved(form, None, &Env::default());
        let shown = Rc::clone(&progress.lives.wave.shown);
        let mut last = shown.get();
        let values = [
            None,
            Some(0.4),
            None,
            Some(0.96),
            Some(0.5),
            Some(0.1),
            None,
        ];
        for value in values {
            let _ = progress.aim(form, value, &Env::default());
            for _ in 0..90 {
                progress.step(FRAME);
                let now = shown.get();
                let leap = (now.crest.height - last.crest.height).abs();
                assert!(leap < most * 0.2, "{last:?} to {now:?}");
                if (now.crest.long - last.crest.long).abs() > 0.0 {
                    let high = now.crest.height.max(last.crest.height);
                    assert!(high < most * 0.2, "{last:?} to {now:?}");
                }
                last = now;
            }
            let wavy = value.is_none_or(|value| value > 0.1 && value < 0.95);
            let high = if wavy { most } else { 0.0 };
            assert!(
                (last.crest.height - high).abs() < 0.02,
                "{value:?} {last:?}"
            );
            let half = value.is_none() && !form.ring;
            let long = if half { wave::UNKNOWN } else { long };
            assert!((last.crest.long - long).abs() < 1e-3, "{value:?} {last:?}");
        }
    }
}

/// The glass below goes on to change where the work stands still.
#[test]
fn a_wave_at_rest_follows_the_colour_of_its_glass() {
    let form = Form {
        wave: Some(wave::BAR),
        ..BAR
    };
    let mut progress = Progress::new("work");
    let tint = Live::new(Color::BLACK);
    progress.wear(Color::BLACK, Some(tint.clone()));
    let (lives, _alive) = progress.aim(form, Some(0.05), &Env::default());
    let shown = lives.wave.shown;
    for color in [Color::WHITE, Color::BLACK] {
        tint.set(color);
        assert!(!progress.step(FRAME));
        assert_eq!(shown.get().color, color);
    }
}
