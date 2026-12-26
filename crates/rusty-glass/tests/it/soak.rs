//! Glass that comes and goes all day must not leave anything behind.

use std::fs;

use rune::{Color, El};

use crate::rig::{Rig, State};

/// What this process holds, from `/proc/self`.
#[derive(Clone, Copy, Debug)]
struct Usage {
    threads: usize,
    files: usize,
    children: usize,
    /// Kilobytes of memory that no file backs.
    memory: usize,
}

impl Usage {
    fn now() -> Self {
        let count = |path: &str| fs::read_dir(path).map_or(0, Iterator::count);
        let children = fs::read_dir("/proc/self/task")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|task| fs::read_to_string(task.path().join("children")).ok())
            .map(|children| children.split_whitespace().count())
            .sum();
        let memory = fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("RssAnon:")?.split_whitespace().next())
            .and_then(|number| number.parse().ok())
            .unwrap();
        Self {
            threads: count("/proc/self/task"),
            files: count("/proc/self/fd"),
            children,
            memory,
        }
    }
}

/// Memory the second half of the rounds may add to the first, in kilobytes. An allocator keeps
/// some of what it was given. A leak of one motion's data in every round would be far more.
const SLACK: usize = 3072;

/// Runs `round` until everything is warm, then `rounds` times twice.
fn soak(rounds: usize, mut round: impl FnMut(usize)) {
    (0..rounds / 2).for_each(&mut round);
    let warm = Usage::now();
    (0..rounds).for_each(&mut round);
    let first = Usage::now();
    (0..rounds).for_each(&mut round);
    let second = Usage::now();
    let story = format!("warm {warm:?}\nfirst {first:?}\nsecond {second:?}");
    assert!(second.threads <= warm.threads, "threads\n{story}");
    assert!(second.files <= warm.files, "files\n{story}");
    assert!(second.children <= warm.children, "children\n{story}");
    assert!(second.memory <= first.memory + SLACK, "memory\n{story}");
}

/// A menu whose keys change with the round, so that the stage meets a new group and new pieces
/// every time. A third of the rounds has no glass at all.
fn fresh(state: &State) -> El {
    let ground = rune::el().w_full().h_full().fill(Color::WHITE);
    if state.round % 3 == 2 {
        return ground;
    }
    let mut group = state.glass.group(&format!("group {}", state.round));
    let mut column = rune::col().gap(8.0);
    column = column.child(group.piece("button", state.quiet).size(48.0, 48.0).el());
    for index in 0..3 {
        let key = format!("{} of {}", index, state.round);
        let piece = group
            .piece(&key, state.quiet)
            .size(160.0, 40.0)
            .pill()
            .behind("button")
            .unrolls()
            .stagger(index, 3)
            .shown(state.out);
        column = column.child(piece.el());
    }
    ground.child(rune::row().absolute(24.0, 24.0).child(group.el(column)))
}

/// The groups are named `screens` so that the runner gives them the graphics adapter alone.
mod screens {
    use super::{Rig, fresh, soak};

    /// 1,000 motions in all, each with a group and pieces that were never seen before.
    #[test]
    fn soak_motions_of_new_glass_leave_nothing() {
        let Some(mut rig) = Rig::new((240.0, 260.0), 1.0, |s| s.view = fresh) else {
            return;
        };
        soak(400, |round| {
            rig.stepper.update(|state, _| {
                state.round = round;
                state.out = false;
            });
            rig.frames(2);
            rig.stepper.update(|state, _| state.out = true);
            rig.frames(8);
            rig.collect();
            let (groups, pieces) = rig.stepper.state().glass.held();
            let wanted = if round % 3 == 2 { (0, 0) } else { (1, 4) };
            assert_eq!((groups, pieces), wanted, "in round {round}");
        });
    }

    /// Windows opened and closed, each with textures, buffers and pipelines of its own.
    #[test]
    fn soak_painters_made_and_dropped_leave_nothing() {
        let Some(mut rig) = Rig::new((240.0, 260.0), 1.0, |s| s.view = fresh) else {
            return;
        };
        soak(60, |_| {
            rig.pass.borrow_mut().release_gpu();
            assert_eq!(rig.pass.borrow().texture_bytes(), 0);
            rig.frames(2);
            assert!(rig.pass.borrow().texture_bytes() > 0);
            rig.collect();
        });
    }

    #[test]
    fn textures_follow_the_glass_and_go_when_it_goes() {
        let Some(mut rig) = Rig::new((240.0, 260.0), 1.0, |s| s.view = fresh) else {
            return;
        };
        let bytes = |rig: &Rig| rig.pass.borrow().texture_bytes();
        rig.frames(2);
        let small = bytes(&rig);
        // Half the window in each direction rounded up to 64 pixels, half floats, two chains.
        assert!(small > 0 && small <= 160 * 160 * 8 * 2 * 4 / 3, "{small}");
        // Every size on the way must not add up.
        for step in 0..40_u8 {
            let size = 240.0 + f32::from(step) * 20.0;
            rig.stepper.resize((size, size), 2.0).unwrap();
            rig.frames(1);
        }
        let large = bytes(&rig);
        assert!(large > small && large < 9 * small, "{small} to {large}");
        rig.stepper.resize((240.0, 260.0), 1.0).unwrap();
        rig.frames(250);
        assert_eq!(bytes(&rig), small);
        rig.stepper.update(|state, _| state.round = 2);
        rig.frames(250);
        assert_eq!(bytes(&rig), 0);
        assert_eq!(rig.stepper.state().glass.held(), (0, 0));
    }
}
