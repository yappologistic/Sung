//! What the steps a person takes most often may cost the processor: how often the view is built,
//! and how often memory is asked for. Neither depends on the machine or on what else it does.

use allocation_counter::measure;
use sung_testkit::State;

use crate::fake::grow;
use crate::rig::{Rig, WIDE};
use crate::scenes::{Press, Step, act};

/// Steps through the window in this order, each with the most memory requests that are fine: about
/// half as many again as there were when this was written, and one more run of the view.
const STEPS: [(&str, Step, u64); 13] = [
    ("library", Step::Ctrl('3'), 26_000),
    ("albums", Step::Click(&["library tabs/2"]), 18_000),
    ("album", Step::Click(&["albums Album"]), 11_000),
    ("albums again", Step::Click(&["back"]), 28_000),
    ("songs", Step::Click(&["library tabs/1"]), 28_000),
    ("scroll", Step::Wheel(2000.0), 12_000),
    ("settings", Step::Ctrl(','), 14_000),
    ("home", Step::Ctrl('1'), 21_000),
    ("scroll home", Step::Wheel(300.0), 17_000),
    ("queue", Step::Ctrl('l'), 40_000),
    ("queue away", Step::Ctrl('l'), 22_000),
    ("now playing", Step::Press(Press::Full), 27_000),
    ("back", Step::Press(Press::Full), 15_000),
];

/// How often a step builds the view at most: once, when what was asked for is there, and when the
/// time of the song goes on.
const VIEWS: u64 = 5;

/// Goes through all steps and says what each of them cost: views and memory.
fn walk(rig: &mut Rig) -> Vec<(u64, u64)> {
    let mut costs = Vec::new();
    for (name, step, _) in STEPS {
        let before = rig.runtime().present_view_commits();
        let memory = measure(|| {
            act(rig.runtime(), step).unwrap_or_else(|problem| panic!("{name}: {problem}"));
            rig.wait(0.8);
        });
        let views = rig.runtime().present_view_commits() - before;
        costs.push((views, memory.count_total));
        while rig.engine.drawing() > 0 {
            rig.rest(0.1);
        }
    }
    costs
}

/// The cost of a second round. The covers and the letters are there from the first.
fn second(state: State) -> Vec<(u64, u64)> {
    let mut rig = Rig::new(state, WIDE);
    if state == State::Large {
        rig.engine.change(grow);
    }
    // The fonts of all scripts get ready.
    rig.rest(4.0);
    walk(&mut rig);
    walk(&mut rig)
}

#[test]
fn a_step_builds_the_view_seldom_and_asks_for_little_memory() {
    let costs = second(State::Playing);
    let too_much = STEPS
        .iter()
        .zip(&costs)
        .any(|((_, _, most), (views, memory))| *views > VIEWS || memory > most);
    let names = STEPS.iter().map(|(name, ..)| *name);
    let said: Vec<_> = names.zip(&costs).collect();
    assert!(!too_much, "{said:?}");
}

/// Ten thousand songs cost what thirty do, and the same is true of albums, playlists and the queue,
/// because only what is on screen is looked at. When a list comes on screen each of its rows says
/// its name once, and that is all.
#[test]
fn a_long_library_costs_what_a_short_one_does() {
    let (short, long) = (second(State::Playing), second(State::Large));
    let pairs = STEPS.iter().zip(short.iter().zip(&long));
    let pairs: Vec<_> = pairs
        .map(|((name, ..), ((_, short), (_, long)))| (*name, *short, *long))
        .collect();
    // Two for each song would be more. A short list ends before a whole turn of the wheel as well,
    // and so shows fewer rows.
    let grows = |(_, short, long): &(&str, u64, u64)| *long > short + 19_000;
    assert!(!pairs.iter().any(grows), "{pairs:?}");
}
