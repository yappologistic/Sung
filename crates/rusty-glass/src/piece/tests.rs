//! How a piece moves, frame by frame.

use super::*;
use crate::env::Env;
use crate::material::SYMBOL_CONTRAST;
use crate::render::screens;
use crate::shape;

const FRAME: f32 = 1.0 / 60.0;

/// Numbers that look random and are the same in every run.
struct Dice(u32);

impl Dice {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f32::from(u16::try_from(self.0 >> 16).unwrap()) / 65535.0
    }

    fn colour(&mut self) -> Color {
        colour::decode([self.next(), self.next(), self.next()])
    }
}

fn glass() -> Glass {
    Glass::regular(Color::WHITE, Color::BLACK)
}

fn spec(behind: Option<&str>, shown: bool) -> Spec {
    Spec {
        glass: glass(),
        other: None,
        behind: behind.map(Into::into),
        shown,
        radii: [32.0; 4],
        turns: false,
        pressed: None,
        turn: (0, 1),
        travel: Travel::Slides,
        quick: false,
        arrives: false,
        disabled: false,
    }
}

fn piece(x: f32, half: [f32; 2], spec: Spec) -> Piece {
    let env = Air::from(&Env::default());
    let mut piece = Piece::new(1, "piece".into(), spec.clone(), &env);
    piece.update(spec, &env);
    piece.settle(Some(Area {
        centre: [x, 48.0],
        half,
    }));
    piece
}

/// What `child` does to `parent`, as a group works it out.
fn pull(parent: &Piece, child: &Piece) -> Pull {
    let place = parent.place.unwrap();
    Pull {
        strain: child.strain(&place),
        kept: child.keeps(&place).unwrap_or(0.0),
    }
}

fn outline(body: &Body) -> shape::Body {
    shape::Body {
        centre: body.place.centre,
        half: body.place.half,
        radii: body.place.radii,
        reach: body.reach,
    }
}

/// The numbers a jump would show in.
fn numbers(body: Option<Body>, tucked: [f32; 2]) -> [f32; 5] {
    body.map_or([tucked[0], tucked[1], 0.0, 0.0, 0.0], |b| {
        [
            b.place.centre[0],
            b.place.half[0],
            b.reach,
            b.content * 100.0,
            b.place.radii[0],
        ]
    })
}

#[test]
fn ink_can_be_read_at_every_moment_of_a_colour_change() {
    let mut dice = Dice(7);
    let neutral = (glass(), Glass::regular(Color::BLACK, Color::WHITE));
    // Two tones that carry black, and half way between them one that does not.
    let [red, green] = [0x00ff_0000, 0x0000_9a00]
        .map(|tone| Glass::regular(Color::srgb(tone), Color::BLACK).prominent());
    let mut icon = false;
    let random = std::iter::repeat_with(|| {
        let mut one = || {
            icon = !icon && dice.next() > 0.3;
            let make = if icon { Glass::icon } else { Glass::regular };
            make(dice.colour(), dice.colour())
        };
        (one(), one())
    });
    for (from, to) in [neutral, (red, green)].into_iter().chain(random.take(200)) {
        for step in 0..=160_u16 {
            let look = blend(&from.look, &to.look, f32::from(step) / 160.0);
            let contrast = look.worst(look.ink);
            assert!(contrast >= look.floor - 1e-3, "{contrast} at {step}");
            assert!(look.floor >= SYMBOL_CONTRAST);
        }
    }
}

/// A colour that follows the glass has its contrast at every moment, or that of the ink where even
/// this has less. A piece keeps no more than it has room for, and none once the glass rests.
#[test]
fn colours_follow_a_change_of_the_glass_and_are_dropped_after_it() {
    let mut dice = Dice(11);
    for _ in 0..40 {
        let [from, to] = [(); 2].map(|()| Glass::regular(dice.colour(), dice.colour()));
        let own = Spec {
            glass: from,
            ..spec(None, true)
        };
        let mut piece = piece(100.0, [40.0, 20.0], own);
        assert!(piece.tint(&from.look, dice.colour(), None, 4.5).is_none());
        for step in 0..=40_u16 {
            let look = blend(&from.look, &to.look, f32::from(step) / 40.0);
            piece.drawn.set(look);
            piece.colour(look);
            if look == to.look {
                break;
            }
            let live = piece.tint(&to.look, dice.colour(), None, 4.5).unwrap();
            for tint in &piece.tints {
                let has = look.worst(colour::encode(tint.live.get()));
                assert!(
                    has >= look.worst(look.ink).min(4.5) - 0.02,
                    "{has} at {step}"
                );
            }
            assert_eq!(live.get(), piece.tints.last().unwrap().live.get());
            assert!(piece.tints.len() <= TINTS);
        }
        assert!(piece.tint(&to.look, dice.colour(), None, 4.5).is_none());
        assert!(piece.tints.is_empty());
    }
}

/// The most that each of the [`numbers`] changes for a way of 1, by how far the piece is and by how
/// far it has turned home, over a grid so fine that a phase that starts at once shows.
fn slopes(spec: &Spec, half: [f32; 2], parent: &Piece, env: &Air) -> [[f32; 5]; 2] {
    let parent = parent.as_parent(Pull::default());
    let mut child = piece(170.0, half, spec.clone());
    let mut at = |presence: u16, homing: u16| {
        child.presence.at = f32::from(presence) / 1000.0;
        child.homing.at = f32::from(homing) / 10.0;
        numbers(child.body(parent.as_ref(), Pull::default(), env), [0.0; 2])
    };
    let mut most = [[0.0_f32; 5]; 2];
    for homing in 0..=10 {
        for presence in 1..1040 {
            let here = at(presence, homing);
            let on = at(presence + 1, homing);
            let turned = at(presence, (homing + 1).min(10));
            for i in 0..5 {
                most[0][i] = most[0][i].max((on[i] - here[i]).abs() * 1000.0);
                most[1][i] = most[1][i].max((turned[i] - here[i]).abs() * 10.0);
            }
        }
    }
    most
}

#[test]
fn interrupting_and_reversing_never_jumps() {
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    for travel in [Travel::Slides, Travel::Unrolls, Travel::Opens] {
        let half = match travel {
            Travel::Slides => [32.0, 48.0],
            Travel::Unrolls => [98.0, 24.0],
            Travel::Opens => [100.0, 40.0],
        };
        let at = |shown| Spec {
            travel,
            ..spec(Some("parent"), shown)
        };
        let slopes = slopes(&at(true), half, &parent, &env);
        // A jump of a single point, or of one per cent of what is written on it, is 1000 here.
        assert!(
            slopes.iter().flatten().all(|slope| *slope < 1000.0),
            "{slopes:?}"
        );
        for turn_at in 1..60 {
            let mut child = piece(170.0, half, at(false));
            child.update(at(true), &env);
            let mut last: Option<([f32; 5], [f32; 2])> = None;
            for frame in 0..200 {
                if frame == turn_at {
                    child.update(at(false), &env);
                }
                if frame == turn_at + 9 {
                    child.update(at(true), &env);
                }
                let spring = child.pace(&env);
                child.step(&env, FRAME, false, [0.0; 4]);
                let way = [child.presence.at, child.homing.at];
                let body = child.body(
                    parent.as_parent(Pull::default()).as_ref(),
                    Pull::default(),
                    &env,
                );
                let Some(body) = body else {
                    last = None;
                    continue;
                };
                let now = numbers(Some(body), [0.0; 2]);
                if let Some((before, from)) = last.replace((now, way)) {
                    let gone = [0, 1].map(|i| (way[i] - from[i]).abs());
                    // A spring that is let go one length away is never faster than the root of its
                    // stiffness. Turned round on the way it has a little more to it.
                    let most = spring.stiffness.sqrt() * FRAME * 1.1;
                    assert!(gone[0] < most, "{travel:?} goes {} at {frame}", gone[0]);
                    for (i, (now, before)) in now.iter().zip(before).enumerate() {
                        let moved = (now - before).abs();
                        let most = slopes[0][i] * gone[0] + slopes[1][i] * gone[1];
                        assert!(
                            moved < most * 1.01 + 0.05,
                            "{travel:?}: {i} jumped {moved} of {most} at {frame}, turned {turn_at}"
                        );
                    }
                }
            }
            assert!(child.rests(&env));
            let body = child
                .body(
                    parent.as_parent(Pull::default()).as_ref(),
                    Pull::default(),
                    &env,
                )
                .unwrap();
            assert_eq!(Some(body.place), child.place);
            assert_eq!(body.content.to_bits(), 1.0_f32.to_bits());
        }
    }
}

/// It vanishes at the end, and where others lie on the parent it shows at the seams until then.
#[test]
fn a_piece_leaves_no_colour_of_its_own_at_home() {
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    for travel in [Travel::Slides, Travel::Unrolls, Travel::Opens] {
        let at = |shown| Spec {
            travel,
            glass: Glass::regular(Color::BLACK, Color::WHITE),
            ..spec(Some("parent"), shown)
        };
        let mut child = piece(150.0, [100.0, 24.0], at(true));
        child.update(at(false), &env);
        let mut seen = Vec::new();
        for _ in 0..120 {
            let body = child.body(
                parent.as_parent(Pull::default()).as_ref(),
                Pull::default(),
                &env,
            );
            seen.extend(body.map(|body| child.shape(&body, 1.0).tone));
            child.step(&env, FRAME, false, [0.0; 4]);
        }
        let home = parent.shape(&parent.body(None, Pull::default(), &env).unwrap(), 1.0);
        let apart = |tone: &[f32; 4]| (tone[0] - home.tone[0]).abs();
        let (first, last) = (seen.first().unwrap(), seen.last().unwrap());
        assert!(apart(first) > 0.5, "{travel:?} has its own colour");
        assert!(apart(last) < 0.05, "{travel:?} ends as {last:?}");
    }
}

/// A piece begins in the colour of its parent and has its own before it parts, so that nothing of it
/// changes once it is seen alone. What stands on it is drawn for the colour it has, not for the one
/// it will have.
#[test]
fn a_piece_has_its_own_colour_before_it_parts() {
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let place = parent.as_parent(Pull::default());
    let tone = |piece: &Piece, body: &Body| piece.shape(body, 1.0).tone[0];
    let theirs = tone(&parent, &parent.body(None, Pull::default(), &env).unwrap());
    for travel in [Travel::Slides, Travel::Unrolls, Travel::Opens] {
        let at = |shown| Spec {
            travel,
            glass: Glass::regular(Color::BLACK, Color::WHITE),
            ..spec(Some("parent"), shown)
        };
        let mut child = piece(172.0, [100.0, 24.0], at(false));
        let mut first = None;
        let mut apart = 0;
        for shown in [true, false] {
            child.update(at(shown), &env);
            for frame in 0..120 {
                child.step(&env, FRAME, false, [0.0; 4]);
                let Some(body) = child.body(place.as_ref(), Pull::default(), &env) else {
                    continue;
                };
                let here = tone(&child, &body);
                first.get_or_insert(here);
                if body.place.low(Axis::X) > 64.0 {
                    apart += 1;
                    assert!(here < 0.1, "{travel:?} {frame}: {here}");
                }
                child.publish(Some(&body));
                let [ink, ..] = colour::encode(child.lives.ink.get());
                assert!(
                    (ink - here).abs() > 0.4,
                    "{travel:?} {frame}: {ink} on {here}"
                );
            }
        }
        let first = first.unwrap();
        assert!((first - theirs).abs() < 0.1, "{travel:?} begins as {first}");
        assert!(apart > 60, "{travel:?} is apart for {apart} frames");
    }
}

/// Where a dark piece and a light one are one drop, the glass goes from one colour to the other as
/// glass: it never closes to a slab of the grey between the two. What is written on it is gone by
/// then, and its colour does not leap.
#[test]
fn a_dark_piece_goes_home_into_light_glass_as_glass() {
    let env = Air::from(&Env::default());
    let mut dice = Dice(0x5eed_1e55);
    let mut between = 0;
    for _ in 0..200 {
        let [dark, light] = [(0.0, 0.25), (0.75, 1.0)].map(|(low, high)| {
            let grey = |t: f32| lerp(low, high, t);
            colour::decode([grey(dice.next()), grey(dice.next()), grey(dice.next())])
        });
        let glasses = [(dark, light), (light, dark)].map(|(tone, ink)| Glass::regular(tone, ink));
        for [mine, theirs] in [[0, 1], [1, 0]] {
            let parent = Spec {
                glass: glasses[theirs],
                ..spec(None, true)
            };
            let parent = piece(0.0, [150.0, 32.0], parent).as_parent(Pull::default());
            let parent = parent.unwrap();
            let at = |shown| Spec {
                glass: glasses[mine],
                quick: true,
                ..spec(Some("parent"), shown)
            };
            let mut child = piece(0.0, [124.0, 24.0], at(true));
            child.settle(Some(Area {
                centre: [0.0, -16.0],
                half: [124.0, 24.0],
            }));
            for shown in [false, true] {
                child.update(at(shown), &env);
                for frame in 0..90 {
                    child.step(&env, FRAME, false, [0.0; 4]);
                    let Some(body) = child.body(Some(&parent), Pull::default(), &env) else {
                        continue;
                    };
                    let (worn, own) = (child.worn(&body), child.look());
                    let most = own.density.max(parent.look.density) + 0.001;
                    assert!(
                        worn.density <= most,
                        "{shown}, {frame}: {} of {most}",
                        worn.density
                    );
                    if body
                        .beside
                        .is_some_and(|(_, own)| (0.05..0.7).contains(&own))
                    {
                        between += 1;
                        assert!(body.content <= 0.0, "{shown}, {frame}: {}", body.content);
                    }
                }
            }
        }
    }
    assert!(between > 200, "{between} frames between the two");
}

/// The last of a row waits for its turn, and not when it is called back half way.
#[test]
fn a_piece_in_flight_turns_round_at_once() {
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let parent = parent.as_parent(Pull::default());
    let at = |shown| Spec {
        turn: (0, 6),
        ..spec(Some("parent"), shown)
    };
    let mut child = piece(170.0, [32.0, 48.0], at(false));
    let far = |child: &Piece| {
        let body = child.body(parent.as_ref(), Pull::default(), &env);
        body.unwrap().place.centre[0]
    };
    child.update(at(true), &env);
    for _ in 0..8 {
        child.step(&env, FRAME, false, [0.0; 4]);
    }
    let turned = far(&child);
    assert!((40.0..165.0).contains(&turned), "not on its way: {turned}");
    child.update(at(false), &env);
    // It carries its speed over, so it neither stands nor leaps.
    child.step(&env, FRAME, false, [0.0; 4]);
    let next = far(&child);
    assert!((0.5..20.0).contains(&(next - turned)), "{turned} to {next}");
    for _ in 0..120 {
        child.step(&env, FRAME, false, [0.0; 4]);
    }
    let home = child.body(parent.as_ref(), Pull::default(), &env);
    assert!(home.is_none(), "it is still at {home:?}");
}

/// With tight corners the bar and what leaves its side would have the outline of an octagon.
#[test]
fn a_bar_is_round_where_a_smaller_piece_leaves_it() {
    let env = Air::from(&Env::default());
    for (half, rounder) in [([24.0, 24.0], true), ([32.0, 48.0], false)] {
        let parent = piece(0.0, [64.0, 48.0], spec(None, true));
        let mut child = piece(130.0, half, spec(Some("parent"), false));
        child.update(spec(Some("parent"), true), &env);
        let mut most = 0.0_f32;
        let mut last = 0.0;
        for _ in 0..90 {
            child.step(&env, FRAME, false, [0.0; 4]);
            // What a closed row does to its bar is another matter.
            let pull = Pull {
                kept: 0.0,
                ..pull(&parent, &child)
            };
            last = parent.body(None, pull, &env).unwrap().place.radii[0];
            most = most.max(last);
        }
        assert_eq!(most > 40.0, rounder, "{half:?}: {most}");
        assert!((last - 32.0).abs() < 0.01, "{half:?} ends at {last}");
    }
}

#[test]
fn any_order_of_events_ends_at_rest_in_place() {
    let env = Air::from(&Env::default());
    let mut dice = Dice(99);
    let mut parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), false));
    let mut shown = false;
    for _ in 0..1000 {
        shown = dice.next() > 0.5;
        child.update(spec(Some("parent"), shown), &env);
        let held = dice.next() > 0.5;
        // On average ten frames, and often only one or two.
        while dice.next() < 0.9 {
            let place = child.place.unwrap();
            let give = if held && shown {
                Piece::yields_to(&parent.place.unwrap(), &place)
            } else {
                [0.0; 4]
            };
            parent.step(&env, FRAME, false, give);
            child.step(&env, FRAME, held && shown, [0.0; 4]);
            if let Some(body) = child.body(
                parent.as_parent(Pull::default()).as_ref(),
                Pull::default(),
                &env,
            ) {
                let Place {
                    centre,
                    half,
                    radii,
                } = body.place;
                assert!(
                    centre
                        .iter()
                        .chain(&half)
                        .chain(&radii)
                        .all(|v| v.is_finite())
                );
                assert!(half[0] >= 0.5 && half[1] >= 0.5);
                assert!((0.0..=1.0).contains(&body.content));
            }
        }
    }
    for _ in 0..400 {
        parent.step(&env, FRAME, false, [0.0; 4]);
        child.step(&env, FRAME, false, [0.0; 4]);
    }
    assert!(parent.rests(&env) && child.rests(&env));
    assert_eq!(
        parent.body(None, Pull::default(), &env).unwrap().place,
        parent.place.unwrap()
    );
    let body = child.body(
        parent.as_parent(Pull::default()).as_ref(),
        Pull::default(),
        &env,
    );
    assert_eq!(body.map(|b| b.place), child.place.filter(|_| shown));
}

#[test]
fn a_row_of_equal_height_keeps_that_height_on_the_way() {
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), false));
    for shown in [true, false] {
        child.update(spec(Some("parent"), shown), &env);
        for frame in 0..90 {
            child.step(&env, FRAME, false, [0.0; 4]);
            let pull = pull(&parent, &child);
            let bodies: Vec<shape::Body> = [
                parent.body(None, pull, &env),
                child.body(parent.as_parent(pull).as_ref(), Pull::default(), &env),
            ]
            .iter()
            .flatten()
            .map(outline)
            .collect();
            for x in -8..18_i8 {
                let top = shape::union([f32::from(x) * 8.0, -0.1], &bodies).unwrap();
                assert!(top.distance > 0.0, "swells in frame {frame} at {x}");
            }
        }
    }
}

#[test]
fn a_row_that_closed_is_a_pill_that_hides_it() {
    let env = Air::from(&Env::default());
    let mut parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), true));
    let mut hidden = 0;
    let mut last = parent.place.unwrap().radii[0];
    for (frames, shown) in [
        (200, false),
        (30, true),
        (12, false),
        (200, true),
        (200, false),
    ] {
        child.update(spec(Some("parent"), shown), &env);
        for frame in 0..frames {
            parent.step(&env, FRAME, false, [0.0; 4]);
            child.step(&env, FRAME, false, [0.0; 4]);
            let pull = pull(&parent, &child);
            let play = parent.body(None, pull, &env).unwrap();
            let radius = play.place.radii[0];
            // The spring's own top speed is 5 points a frame here, and a jump would be 16.
            assert!((radius - last).abs() < 6.0, "{last} to {radius} in {frame}");
            last = radius;
            // At the moment it is gone, nothing of it may stick out and vanish with it. No frame
            // need fall on that moment: it goes a twentieth of the way in one.
            let now = child.presence.at;
            child.presence.at = now.min(0.003);
            let side = child.body(parent.as_parent(pull).as_ref(), Pull::default(), &env);
            child.presence.at = now;
            if let Some(side) = side.filter(|_| now < 0.06) {
                hidden += 1;
                for step in 0..=90_u8 {
                    let angle = f32::from(step).to_radians();
                    let (half, r) = (side.place.half, side.place.radii[1]);
                    let point = [
                        side.place.centre[0] + half[0] - r + r * angle.cos(),
                        side.place.centre[1] - half[1] + r - r * angle.sin(),
                    ];
                    let over = shape::union(point, &[outline(&play)]).unwrap().distance;
                    assert!(over < 0.8, "sticks out by {over} at {step} degrees");
                }
            }
        }
        if frames == 200 {
            assert_eq!(
                last.to_bits(),
                if shown { 32.0_f32 } else { 48.0 }.to_bits()
            );
        }
    }
    assert!(hidden > 0, "never seen near the end");
}

/// The bodies of every frame in which `sides` come out of `parent`, or go back.
fn frames(mut parent: Piece, mut sides: Vec<Piece>, held: bool) -> Vec<Vec<shape::Body>> {
    let env = Air::from(&Env::default());
    for side in &mut sides {
        let mut spec = side.spec.clone();
        spec.shown = !spec.shown;
        side.update(spec, &env);
    }
    let each = |frame: u8| {
        parent.step(&env, FRAME, held && frame < 6, [0.0; 4]);
        for side in &mut sides {
            side.step(&env, FRAME, false, [0.0; 4]);
        }
        let pull = pull(&parent, &sides[0]);
        let place = parent.as_parent(pull);
        let mut bodies: Vec<shape::Body> = sides
            .iter()
            .filter_map(|p| p.body(place.as_ref(), Pull::default(), &env))
            .map(|b| outline(&b))
            .collect();
        bodies.extend(parent.body(None, pull, &env).iter().map(outline));
        bodies
    };
    (0..56).map(each).collect()
}

#[test]
fn joining_pieces_do_not_tear_the_picture() {
    let Some(gpu) = rune::render::Gpu::test_headless() else {
        return;
    };
    let landing = screens::kernel(&gpu, "landing");
    // More than what any of the films covers.
    let around = [-240.0, -120.0, 480.0, 240.0];
    for shown in [true, false] {
        let play = || piece(0.0, [64.0, 48.0], spec(None, true));
        let side = |x| piece(x, [32.0, 48.0], spec(Some("parent"), !shown));
        let mut row = spec(Some("parent"), !shown);
        row.travel = Travel::Unrolls;
        let films = [
            (
                "split",
                frames(play(), vec![side(-104.0), side(104.0)], false),
            ),
            (
                "held",
                frames(play(), vec![side(-104.0), side(104.0)], true),
            ),
            (
                "opening",
                frames(
                    piece(0.0, [24.0; 2], spec(None, true)),
                    vec![piece(
                        156.0,
                        [124.0, 100.0],
                        Spec {
                            travel: Travel::Opens,
                            radii: [16.0; 4],
                            ..spec(Some("parent"), !shown)
                        },
                    )],
                    false,
                ),
            ),
            (
                "row",
                frames(
                    piece(0.0, [24.0; 2], spec(None, true)),
                    vec![piece(134.0, [98.0, 24.0], row)],
                    false,
                ),
            ),
        ];
        for (name, film) in films {
            // At rest nothing joins, and single pieces have a test of their own.
            let joins = |bodies: &Vec<shape::Body>| bodies.iter().any(|b| b.reach > 0.0);
            for (frame, bodies) in film.iter().enumerate().filter(|(_, b)| joins(b)) {
                // Frosted glass shows nothing twice. What opens grows by a tenth of its size in
                // a frame, over a blurred picture: a narrow fold is gone before it is seen.
                let (fold, at) = screens::worst_fold(&landing, 1.0, 0.0, bodies);
                let most = if name == "opening" { 0.6 } else { 0.0 };
                assert!(
                    fold <= most,
                    "{name}, frame {frame}: folds by {fold} at {at:?}"
                );
                // Liquid glass squeezes the picture up to 17 times at its edge. Where the
                // outline had a corner, or its normal turned at once, two neighbours would show
                // places that are farther apart than that.
                let (apart, at) = screens::worst_stretch(&landing, (1.0, 1.0), bodies, 0.5, around);
                // In the last frames of a neck, a few points wide, it is up to twice as much.
                let most = if name == "opening" { 24.0 } else { 13.0 };
                assert!(
                    apart < most,
                    "{name}, frame {frame}: torn by {apart} at {at:?}"
                );
            }
        }
    }
}

#[test]
fn what_opens_never_leaves_the_room_of_the_two() {
    let env = Air::from(&Env::default());
    let button = piece(300.0, [24.0; 2], spec(None, true));
    let menu = |shown| Spec {
        travel: Travel::Opens,
        radii: [16.0; 4],
        ..spec(Some("button"), shown)
    };
    let mut panel = piece(200.0, [124.0, 150.0], menu(false));
    panel.settle(Some(Area {
        centre: [200.0, 48.0 + 24.0 + 8.0 + 150.0],
        half: [124.0, 150.0],
    }));
    let mut times = [0.0_f32; 2];
    for (shown, time) in [true, false].into_iter().zip(&mut times) {
        panel.update(menu(shown), &env);
        while !panel.rests(&env) {
            *time += FRAME;
            panel.step(&env, FRAME, false, [0.0; 4]);
            let pull = pull(&button, &panel);
            assert!(pull.strain <= 0.0 && pull.kept <= 0.0, "{pull:?}");
            let parent = button.as_parent(pull);
            let Some(body) = panel.body(parent.as_ref(), Pull::default(), &env) else {
                continue;
            };
            let edge = |axis: Axis| [body.place.low(axis), body.place.high(axis)];
            let ([left, right], [top, bottom]) = (edge(Axis::X), edge(Axis::Y));
            // 1.5 % past the end, of the way each edge has to go.
            assert!(
                top >= 24.0 - 1e-3 && bottom <= 380.0 + 0.016 * 308.0,
                "{top} {bottom}"
            );
            assert!(left >= 76.0 - 0.016 * 200.0, "{left}");
            assert!(right <= 324.0 + 1e-3, "{right}");
        }
    }
    // Not longer than a menu may take, and closed sooner than opened.
    assert!(times[0] < 0.6 && times[1] < 0.45, "{times:?}");
}

/// A drop: it comes away from the button before it stands, while a neck still joins the two, and
/// it can be recognised after 0.08 s and used after 0.15.
#[test]
fn what_opens_hangs_on_a_neck_and_lets_go() {
    let env = Air::from(&Env::default());
    let button = piece(300.0, [24.0; 2], spec(None, true));
    let menu = |shown| Spec {
        travel: Travel::Opens,
        radii: [16.0; 4],
        ..spec(Some("button"), shown)
    };
    let mut panel = piece(200.0, [124.0, 150.0], menu(false));
    panel.settle(Some(Area {
        centre: [200.0, 48.0 + 24.0 + 8.0 + 150.0],
        half: [124.0, 150.0],
    }));
    panel.update(menu(true), &env);
    let parent = button.as_parent(Pull::default());
    let mut necks = 0;
    for tick in 1..=200_u16 {
        panel.step(&env, 0.001, false, [0.0; 4]);
        let body = panel
            .body(parent.as_ref(), Pull::default(), &env)
            .expect("it is on its way");
        let gap = body.place.low(Axis::Y) - 24.0;
        if gap > 0.0 && body.reach > 2.0 * gap {
            necks += 1;
            assert!(body.place.half[1] < 140.0, "it stands already: {body:?}");
            assert!(
                body.place.radii[0] > 20.0,
                "as square as at its place: {body:?}"
            );
        }
        // Of the way of its far side.
        let share = (body.place.high(Axis::Y) - 24.0) / 356.0;
        assert!(tick < 80 || share > 0.45, "{share} after {tick} ms");
        assert!(tick < 150 || share > 0.9, "{share} after {tick} ms");
        assert!(
            tick < 150 || body.content > 0.99,
            "no words after {tick} ms"
        );
    }
    assert!(necks > 15, "a neck for {necks} ms");
}

#[test]
fn a_menu_does_not_shape_the_button_it_hides_in() {
    let button = piece(0.0, [24.0, 24.0], spec(None, true));
    let mut hidden = spec(Some("button"), false);
    hidden.travel = Travel::Unrolls;
    let menu = piece(0.0, [98.0, 24.0], hidden);
    assert_eq!(menu.keeps(&button.place.unwrap()), None);
}

/// The most a speed changes at once while a movement runs, is turned round after `turn` seconds,
/// and runs out: per number of [`numbers`], a second.
fn jolts(travel: Travel, rest: [f32; 2], x: f32, start: bool, turn: f32) -> [f32; 5] {
    const TICK: f32 = 1.0 / 4000.0;
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut spec = spec(Some("play"), start);
    spec.travel = travel;
    let mut side = piece(x, rest, spec.clone());
    spec.shown = !start;
    side.update(spec.clone(), &env);
    let mut worst = [0.0_f32; 5];
    let mut at: Vec<[f32; 5]> = Vec::new();
    for tick in 0..8_000_u16 {
        if (f32::from(tick) * TICK - turn).abs() < TICK * 0.5 {
            spec.shown = start;
            side.update(spec.clone(), &env);
        }
        side.step(&env, TICK, false, [0.0; 4]);
        let parent = parent.as_parent(pull(&parent, &side)).unwrap();
        let Some(body) = side.body(Some(&parent), Pull::default(), &env) else {
            at.clear();
            continue;
        };
        let mut now = numbers(Some(body), [0.0; 2]);
        // A join shorter than the gap joins nothing: this number shows nowhere.
        let way = way(&side.place.unwrap(), &parent.rest);
        let apart = (way.of(body.place.centre) - way.of(parent.now.centre)).abs();
        if body.reach <= apart - way.of(body.place.half) - way.of(parent.now.half) {
            now[2] = 0.0;
        }
        at.push(now);
        // The change has to last for two ticks: a value that lands on its target from a hair's
        // breadth away is none.
        if let Some(five) = at.last_chunk::<5>() {
            for (i, worst) in worst.iter_mut().enumerate() {
                if i == 2 && five.iter().any(|at| at[2] <= 0.0) {
                    continue;
                }
                let speed = |from: usize| (five[from + 1][i] - five[from][i]) / TICK;
                let first = (speed(2) - speed(0)).abs();
                let second = (speed(3) - speed(1)).abs();
                *worst = worst.max(first.min(second));
            }
        }
    }
    worst
}

#[test]
fn no_speed_changes_at_once() {
    for (travel, rest, x) in [
        (Travel::Slides, [32.0, 48.0], 104.0),
        (Travel::Slides, [24.0, 24.0], 96.0),
        (Travel::Unrolls, [98.0, 24.0], 180.0),
        (Travel::Opens, [124.0, 150.0], 60.0),
    ] {
        for start in [false, true] {
            for turn in [9.0, 0.05, 0.12, 0.2, 0.3, 0.45] {
                let worst = jolts(travel, rest, x, start, turn);
                // Up to sixteen times the stiffness changes a speed as much faster. A phase
                // that began at full speed would show as more than a thousand.
                let most = if travel == Travel::Opens {
                    [100.0, 100.0, 100.0, 300.0, 100.0]
                } else {
                    // A spring turns a speed in proportion to its stiffness: 25 and 120 belong to
                    // one of 50. All of the way home is on one spring, the rest has a part on the
                    // other.
                    let spring = if start && turn > 8.0 {
                        motion::TUCK
                    } else {
                        motion::EMERGE
                    };
                    [25.0, 25.0, 25.0, 120.0, 25.0].map(|v| v * spring.stiffness / 50.0)
                };
                assert!(
                    worst.iter().zip(most).all(|(worst, most)| *worst < most),
                    "{travel:?} {rest:?} {start} {turn}: {worst:.1?}"
                );
            }
        }
    }
}

#[test]
fn corners_the_view_changes_move_and_do_not_jump() {
    let env = Air::from(&Env::default());
    let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
    let shape = |piece: &Piece| piece.body(None, Pull::default(), &env).unwrap().place;
    let place = piece.place.unwrap();
    let mut area = Area {
        centre: place.centre,
        half: place.half,
    };
    // As a pill is written, and back again.
    for (radius, landed) in [(4096.0, 48.0_f32), (28.0, 28.0), (4096.0, 48.0)] {
        let mut last = shape(&piece).radii[0];
        piece.spec.radii = [radius; 4];
        piece.settle(Some(area));
        assert_eq!(shape(&piece).radii[0].to_bits(), last.to_bits());
        assert!(!piece.rests(&env));
        for frame in 0..90 {
            piece.step(&env, FRAME, false, [0.0; 4]);
            let now = shape(&piece).radii[0];
            assert!((now - last).abs() < 7.0, "{last} to {now} in {frame}");
            // It starts at once, and does not wait beyond the size of the piece first.
            assert!(frame != 1 || (now - landed).abs() < 18.0, "{now} waits");
            last = now;
        }
        assert!(piece.rests(&env));
        assert_eq!(last.to_bits(), landed.to_bits());
    }
    assert_eq!(shape(&piece).radii, [48.0; 4]);
    // With a new size a pill stays one, in every frame.
    area.half = [80.0, 60.0];
    piece.settle(Some(area));
    assert_eq!(shape(&piece).radii, [60.0; 4]);
    assert!(piece.rests(&env));
    // A new size does not cut short the way to new corners.
    piece.spec.radii = [20.0; 4];
    piece.settle(Some(area));
    for frame in 0..90_u8 {
        area.half[0] += 1.0;
        let before = shape(&piece).radii[0];
        piece.settle(Some(area));
        assert_eq!(
            shape(&piece).radii[0].to_bits(),
            before.to_bits(),
            "{frame}"
        );
        piece.step(&env, FRAME, false, [0.0; 4]);
    }
    assert_eq!(shape(&piece).radii, [20.0; 4]);
}

/// Corners on their way are for a moment those of both directions. The piece keeps the one it had,
/// or it would be drawn the other way round for a frame.
#[test]
fn corners_that_say_nothing_do_not_turn_a_piece_round() {
    let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
    piece.spec.turns = true;
    piece.spec.radii = [20.0, 4.0, 4.0, 20.0];
    for (laid, turned) in [
        ([20.0, 4.0, 4.0, 20.0], false),
        ([12.0; 4], false),
        ([4.0, 20.0, 20.0, 4.0], true),
        ([12.0; 4], true),
        ([18.0, 6.0, 6.0, 18.0], false),
    ] {
        piece.face(laid);
        assert_eq!(piece.turned, turned, "{laid:?}");
    }
}

#[test]
fn with_reduced_motion_corners_change_at_once() {
    let env = Air::from(&Env {
        reduced_motion: true,
        ..Env::default()
    });
    let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
    let place = piece.place.unwrap();
    let area = Area {
        centre: place.centre,
        half: place.half,
    };
    let radius = |piece: &Piece| {
        let body = piece.body(None, Pull::default(), &env).unwrap();
        body.place.radii[0]
    };
    piece.spec.radii = [48.0; 4];
    piece.settle(Some(area));
    piece.step(&env, FRAME, false, [0.0; 4]);
    assert_eq!(radius(&piece).to_bits(), 48.0_f32.to_bits());
    piece.step(&env, FRAME, true, [0.0; 4]);
    assert_eq!(radius(&piece).to_bits(), 20.0_f32.to_bits());
    piece.step(&env, FRAME, false, [0.0; 4]);
    assert_eq!(radius(&piece).to_bits(), 48.0_f32.to_bits());
}

#[test]
fn a_pressed_piece_takes_what_its_neighbours_give() {
    let env = Air::from(&Env::default());
    let mut middle = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut side = piece(104.0, [32.0, 48.0], spec(None, true));
    let give = Piece::yields_to(&side.place.unwrap(), &middle.place.unwrap());
    for _ in 0..300 {
        middle.step(&env, FRAME, true, [0.0; 4]);
        side.step(&env, FRAME, false, give);
    }
    let (middle, side) = (
        middle.body(None, Pull::default(), &env).unwrap().place,
        side.body(None, Pull::default(), &env).unwrap().place,
    );
    assert!(middle.half[0] > 70.0, "it does not grow: {middle:?}");
    let gap = side.low(Axis::X) - middle.high(Axis::X);
    assert!((gap - 8.0).abs() < 0.1, "the gap is {gap}");
    assert!(
        (side.high(Axis::X) - 136.0).abs() < 0.1,
        "the row got longer"
    );
}

#[test]
fn a_short_tap_can_be_seen() {
    let env = Air::from(&Env::default());
    let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
    piece.step(&env, FRAME, true, [0.0; 4]);
    let mut widest = 0.0_f32;
    for _ in 0..60 {
        piece.step(&env, FRAME, false, [0.0; 4]);
        widest = widest.max(piece.body(None, Pull::default(), &env).unwrap().place.half[0]);
    }
    assert!(widest > 69.0, "it only reached {widest}");
    assert!(piece.rests(&env));
}

#[test]
fn reduced_motion_moves_nothing() {
    let env = Air::from(&Env {
        reduced_motion: true,
        ..Env::default()
    });
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut child = piece(104.0, [32.0, 48.0], spec(Some("parent"), false));
    child.update(spec(Some("parent"), true), &env);
    let mut seen = 0;
    for _ in 0..60 {
        child.step(&env, FRAME, true, [8.0; 4]);
        if let Some(body) = child.body(
            parent.as_parent(Pull::default()).as_ref(),
            Pull::default(),
            &env,
        ) {
            assert_eq!(body.place.centre, [104.0, 48.0]);
            assert_eq!(body.place.half, [32.0, 48.0]);
            seen += 1;
        }
    }
    assert!(seen > 50);
    assert!(child.rests(&env), "a press that is held draws without end");
    child.step(&env, FRAME, false, [0.0; 4]);
    for _ in 0..60 {
        child.step(&env, FRAME, false, [0.0; 4]);
    }
    assert!(child.rests(&env));
}

#[test]
fn a_layout_that_has_gone_wrong_is_an_empty_place() {
    let air = Air::from(&Env::default());
    for side in [-20.0, f32::NAN, f32::NEG_INFINITY] {
        for half in [[side, 24.0], [24.0, side], [side; 2]] {
            let mut piece = piece(0.0, [64.0, 48.0], spec(None, true));
            piece.settle(Some(Area {
                centre: [0.0; 2],
                half,
            }));
            for held in [true, false] {
                piece.step(&air, FRAME, held, [0.0; 4]);
                let body = piece.body(None, Pull::default(), &air);
                let sides = body.map_or([0.0; 2], |body| body.place.half);
                assert!(sides.iter().all(|side| side.is_finite()), "{sides:?}");
            }
        }
    }
}

/// The film that [`motion::GROW`] is measured from: there within 0.2 s, back in its size within as
/// much, a little under it once, and still soon after.
#[test]
fn a_press_is_quick_and_springs_back_once() {
    let env = Air::from(&Env::default());
    let mut piece = piece(0.0, [32.0, 32.0], spec(None, true));
    let grown = Piece::growth(&piece.place.unwrap())[0];
    let mut film = |held: bool| -> Vec<f32> {
        let mut frame = || {
            piece.step(&env, 0.001, held, [0.0; 4]);
            let body = piece.body(None, Pull::default(), &env).unwrap();
            (body.place.half[0] - 32.0) / grown
        };
        (0..800).map(|_| frame()).collect()
    };
    let (down, up) = (film(true), film(false));
    let first = |seen: &[f32], past: &dyn Fn(f32) -> bool| seen.iter().position(|v| past(*v));
    let there = first(&down, &|v| v >= 1.0).expect("it never grows");
    let back = first(&up, &|v| v <= 0.0).expect("it never comes back");
    assert!((100..=200).contains(&there) && (100..=200).contains(&back));
    let least = up.iter().copied().fold(0.0, f32::min);
    assert!((-0.25..-0.1).contains(&least), "it swings back by {least}");
    let again = up.iter().skip(back).copied().fold(0.0, f32::max);
    assert!(again < 0.04, "and forth by {again}");
    assert!(up.iter().skip(600).all(|v| v.abs() < 0.02), "for long");
}

/// The side that the finger goes toward follows it, the one across from it stays, and the piece
/// gets thinner for it. A finger that has gone far does not pull it off its place.
#[test]
fn a_held_piece_leans_after_the_finger() {
    let env = Air::from(&Env::default());
    let calm = Air::from(&Env {
        reduced_motion: true,
        ..Env::default()
    });
    let held = |to: Option<[f32; 2]>, env: &Air| {
        let mut piece = piece(0.0, [32.0, 32.0], spec(None, true));
        piece.touch = Some([30.0, 30.0]);
        piece.step(env, FRAME, true, [0.0; 4]);
        piece.touch = to;
        for _ in 0..90 {
            piece.step(env, FRAME, true, [0.0; 4]);
        }
        let place = piece.body(None, Pull::default(), env).unwrap().place;
        for _ in 0..90 {
            piece.step(env, FRAME, false, [0.0; 4]);
        }
        assert!(piece.rests(env));
        assert_eq!(piece.touch, None, "the next press may be one of a key");
        let after = piece.body(None, Pull::default(), env).unwrap().place;
        assert_eq!(Some(after), piece.place);
        place
    };
    let still = held(Some([30.0, 30.0]), &env);
    assert_eq!(held(None, &env), still, "a press without a pointer leans");
    let right = held(Some([60.0, 30.0]), &env);
    assert!(right.high(Axis::X) > still.high(Axis::X) + 1.0, "{right:?}");
    assert!((right.low(Axis::X) - still.low(Axis::X)).abs() < 1.0);
    assert!(right.half[1] < still.half[1] - 0.5, "{right:?}");
    let left = held(Some([0.0, 30.0]), &env);
    assert!((left.low(Axis::X) + right.high(Axis::X)).abs() < 0.01);
    let far = held(Some([9e4, 9e4]), &env);
    let grown = Piece::growth(&far)[0];
    assert!(far.high(Axis::X) - still.high(Axis::X) < grown, "{far:?}");
    assert_eq!(held(Some([60.0, 30.0]), &calm).half, [32.0; 2]);
}

/// Neighbours of a pressed piece never come close to it, and are not on their way when it stands.
#[test]
fn neighbours_give_way_in_time() {
    let env = Air::from(&Env::default());
    let mut middle = piece(0.0, [64.0, 48.0], spec(None, true));
    let mut side = piece(104.0, [32.0, 48.0], spec(None, true));
    let give = Piece::yields_to(&side.place.unwrap(), &middle.place.unwrap());
    for held in [true, false] {
        for tick in 0..1000 {
            middle.step(&env, 0.001, held, [0.0; 4]);
            side.step(&env, 0.001, false, if held { give } else { [0.0; 4] });
            let [middle, side] = [&middle, &side]
                .map(|piece| piece.body(None, Pull::default(), &env).unwrap().place);
            let gap = side.low(Axis::X) - middle.high(Axis::X);
            assert!((6.0..10.0).contains(&gap), "{gap} after {tick} ms, {held}");
            assert!(tick < 500 || (gap - 8.0).abs() < 0.3, "{gap} at {tick}");
        }
    }
}

/// The same story at the rates of four displays, and at one of a computer that is busy: at the same
/// moment everything is at the same place, to a point.
#[test]
fn a_movement_is_the_same_at_any_rate() {
    let env = Air::from(&Env::default());
    let parent = piece(0.0, [64.0, 48.0], spec(None, true));
    let parent = parent.as_parent(Pull::default());
    // In thirtieths of a second, which all of them have.
    let story = |travel: Travel, half: [f32; 2], turn: u16, rate: u16| {
        let at = |shown| Spec {
            travel,
            turn: (2, 4),
            ..spec(Some("parent"), shown)
        };
        let mut side = piece(170.0, half, at(false));
        let mut seen = Vec::new();
        for tick in 0..60 {
            side.update(at(tick < turn || tick > turn + 7), &env);
            side.touch = Some([f32::from(tick), 0.0]);
            for _ in 0..rate / 30 {
                let held = (20..24).contains(&tick);
                side.step(&env, 1.0 / f32::from(rate), held, [0.0; 4]);
            }
            let body = side.body(parent.as_ref(), Pull::default(), &env);
            let glow = body.map_or(0.0, |body| side.shape(&body, 1.0).fx[2] * 100.0);
            let tucked = [44.0, 32.0];
            let numbers = numbers(body, tucked);
            seen.push((numbers, glow));
        }
        seen
    };
    for (travel, half) in [
        (Travel::Slides, [32.0, 48.0]),
        (Travel::Unrolls, [98.0, 24.0]),
        (Travel::Opens, [100.0, 40.0]),
    ] {
        for turn in [3, 6, 11, 40] {
            let true_one = story(travel, half, turn, 960);
            for rate in [30, 60, 120, 240] {
                let seen = story(travel, half, turn, rate);
                for (tick, (now, exact)) in seen.iter().zip(&true_one).enumerate() {
                    let apart = now.0.iter().zip(exact.0).map(|(a, b)| (a - b).abs());
                    let apart = apart.fold((now.1 - exact.1).abs(), f32::max);
                    assert!(
                        apart < 1.0,
                        "{travel:?} turned at {turn}, {rate} a second: {apart} at {tick}, \
                         {now:?} for {exact:?}"
                    );
                }
            }
        }
    }
}

/// The film that [`motion::EMERGE`] and [`motion::TUCK`] are measured from: in shape after 0.35 s and
/// still after 0.5, and gone after 0.5 but for what the other piece hides.
#[test]
fn a_piece_comes_and_goes_at_the_pace_of_the_film() {
    let env = Air::from(&Env::default());
    let mut side = piece(170.0, [32.0, 48.0], spec(Some("parent"), false));
    let mut film = |shown: bool| -> Vec<f32> {
        side.update(spec(Some("parent"), shown), &env);
        let mut frame = || {
            side.step(&env, 0.001, false, [0.0; 4]);
            side.presence.at
        };
        (0..1000).map(|_| frame()).collect()
    };
    let (out, home) = (film(true), film(false));
    assert!((0.9..1.0).contains(&out[350]), "{} is out", out[350]);
    assert!(out[500..].iter().all(|at| (at - 1.0).abs() < 0.03));
    assert!((0.0..0.05).contains(&home[500]), "{} is left", home[500]);
    let gone = home.iter().position(|at| *at <= 0.0);
    assert!(gone.is_some_and(|gone| gone < 750), "gone after {gone:?}");
}

/// The light of a press comes at once and goes out slowly, as in the film: it is seen 0.1 s after
/// the release and not after 0.4.
#[test]
fn the_light_of_a_press_fades() {
    let env = Air::from(&Env::default());
    let mut piece = piece(0.0, [32.0, 32.0], spec(None, true));
    let mut after = |held: bool, time: u16| {
        for _ in 0..time {
            piece.step(&env, 0.001, held, [0.0; 4]);
        }
        piece.glow.at / env.glow
    };
    assert!(after(true, 150) > 0.95);
    let (soon, late) = (after(false, 100), after(false, 300));
    assert!(soon > 0.3 && late < 0.02, "{soon} and then {late}");
}

/// A piece that waits behind another is as far to its side as that one is, also while a finger
/// draws the other one over.
#[test]
fn a_piece_stays_hidden_behind_one_that_leans() {
    let env = Air::from(&Env::default());
    let mut front = piece(0.0, [48.0, 48.0], spec(None, true));
    let mut side = piece(104.0, [32.0, 48.0], spec(Some("front"), true));
    side.presence.at = 0.001;
    for to in [-200.0, 200.0] {
        front.touch = Some([48.0, 48.0]);
        front.step(&env, FRAME, true, [0.0; 4]);
        front.touch = Some([to, 48.0]);
        for _ in 0..90 {
            front.step(&env, FRAME, true, [0.0; 4]);
        }
        let parent = front.as_parent(Pull::default()).unwrap();
        assert!(parent.now.centre[0].abs() > 2.0, "it does not lean");
        let body = side.body(Some(&parent), Pull::default(), &env).unwrap();
        let sticks = body.place.high(Axis::X) - parent.now.high(Axis::X);
        assert!(sticks < 0.5, "it sticks out by {sticks}");
        for _ in 0..90 {
            front.step(&env, FRAME, false, [0.0; 4]);
        }
    }
}

/// How far the outline of all of `bodies` reaches up from `y` at `x`, and 0 where there is none.
fn height(bodies: &[shape::Body], along: Axis, at: [f32; 2]) -> f32 {
    let inside = |up: f32| {
        let mut p = at;
        along.other().set(&mut p, along.other().of(at) + up);
        shape::union(p, bodies).is_some_and(|field| field.distance < 0.0)
    };
    (0..100_u16)
        .map(f32::from)
        .find(|up| !inside(*up))
        .unwrap_or(100.0)
}

/// The neck between two bodies that touch: how thick it is at its thinnest, and by how much that is
/// less than the thinner of the two beside it. Both from the middle to one side.
fn neck(bodies: &[shape::Body], along: Axis) -> [f32; 2] {
    let [from, to] = [bodies[0].centre, bodies[1].centre];
    let row: Vec<f32> = (0..=40_u16)
        .map(|at| f32::from(at) / 40.0)
        .map(|t| {
            height(
                bodies,
                along,
                [lerp(from[0], to[0], t), lerp(from[1], to[1], t)],
            )
        })
        .collect();
    let mut best = [row[0], 0.0];
    for (at, here) in row.iter().enumerate() {
        let most = |side: &[f32]| side.iter().copied().fold(0.0, f32::max);
        let deep = most(&row[..=at]).min(most(&row[at..])) - here;
        if deep > best[1] {
            best = [*here, deep];
        }
    }
    best
}

/// How many frames two bodies are one with a neck: it is thinner than both, or bridges a gap.
fn necks(film: &[Vec<shape::Body>], along: Axis) -> usize {
    let has = |bodies: &&Vec<shape::Body>| {
        let [side, front] = &bodies[..] else {
            return false;
        };
        let away = along.of(side.centre) - along.of(front.centre);
        let gap = away.abs() - along.of(side.half) - along.of(front.half);
        let [thick, deep] = neck(bodies, along);
        thick >= 1.0 && (deep >= 3.0 || gap > 0.5)
    };
    film.iter().filter(has).count()
}

/// Pieces part and join like drops: with a neck that is seen for a tenth of a second and more, both
/// ways and in every kind of movement.
#[test]
fn a_neck_is_seen_when_pieces_part_and_join() {
    let slides = (false, Travel::Slides);
    let toast = (true, Travel::Slides);
    let action = (true, Travel::Unrolls);
    let row = (false, Travel::Unrolls);
    let menu = (false, Travel::Opens);
    for (name, parent, away, half, (quick, travel), along, least) in [
        (
            "button",
            [64.0, 48.0],
            104.0,
            [32.0, 48.0],
            slides,
            Axis::X,
            7,
        ),
        // One this wide soon lies on what it goes back to.
        (
            "snackbar",
            [28.0; 2],
            64.0,
            [140.0, 24.0],
            toast,
            Axis::Y,
            6,
        ),
        // Home it is a small ball at the end, on a neck as wide as itself.
        ("action", [28.0; 2], 64.0, [65.0, 28.0], action, Axis::Y, 7),
        ("row", [24.0; 2], 134.0, [98.0, 24.0], row, Axis::X, 7),
        ("menu", [24.0; 2], 156.0, [124.0, 100.0], menu, Axis::X, 7),
        (
            "menu below",
            [24.0; 2],
            132.0,
            [90.0, 100.0],
            menu,
            Axis::Y,
            7,
        ),
    ] {
        for shown in [true, false] {
            let from = Spec {
                travel,
                quick,
                ..spec(Some("parent"), !shown)
            };
            let mut side = piece(0.0, half, from);
            let mut centre = [0.0, 48.0];
            let there = along.of(centre) + away;
            along.set(&mut centre, there);
            side.settle(Some(Area { centre, half }));
            let film = frames(piece(0.0, parent, spec(None, true)), vec![side], false);
            let count = necks(&film, along);
            assert!(count >= least, "{name}, out {shown}: {count} frames");
        }
    }
}

/// Words stand 16 points inside the ends of a message (Material 3), so while they are seen it may
/// not be shorter than that, also where it comes out of something smaller.
#[test]
fn a_message_covers_its_words_while_they_are_seen() {
    let env = Air::from(&Env::default());
    let front = piece(0.0, [84.0, 32.0], spec(None, true));
    let front = front.as_parent(Pull::default());
    let at = |shown| Spec {
        quick: true,
        ..spec(Some("front"), shown)
    };
    let mut message = piece(0.0, [124.0, 24.0], at(false));
    message.settle(Some(Area {
        centre: [0.0, -16.0],
        half: [124.0, 24.0],
    }));
    let mut seen = 0;
    for shown in [true, false] {
        message.update(at(shown), &env);
        for frame in 0..60 {
            message.step(&env, FRAME, false, [0.0; 4]);
            let body = message.body(front.as_ref(), Pull::default(), &env);
            if let Some(body) = body.filter(|body| (0.1..0.99).contains(&body.content)) {
                seen += 1;
                let less = 124.0 - body.place.half[0];
                assert!(less < 16.0, "out {shown}, {frame}: {less} too short");
            }
        }
    }
    assert!(seen > 4, "{seen}");
}
