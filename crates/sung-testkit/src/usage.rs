//! What this process holds, read from `/proc/self`, and a check that it does not grow.

use std::collections::BTreeMap;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};
use std::{env, fmt, fs, thread};

/// The variable by which glibc is told how many pools of memory to have at most.
const POOLS: &str = "MALLOC_ARENA_MAX";

/// How long threads that are ending may take.
const SETTLE: Duration = Duration::from_secs(2);

/// Threads, open files, child processes and memory of this process at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    /// Running threads.
    pub threads: usize,
    /// Open files, sockets and pipes.
    pub files: usize,
    /// Children that were not waited for yet, running or not.
    pub children: usize,
    /// Memory in kilobytes that is not backed by files, in the machine or swapped out.
    pub memory: usize,
}

impl Usage {
    /// Reads the numbers now. What cannot be read counts as 0.
    pub fn now() -> Self {
        let tasks = || {
            fs::read_dir("/proc/self/task")
                .into_iter()
                .flatten()
                .flatten()
        };
        let children = tasks()
            .filter_map(|task| fs::read_to_string(task.path().join("children")).ok())
            .map(|children| children.split_whitespace().count())
            .sum();
        Self {
            threads: tasks().count(),
            // Listing them opens one.
            files: fs::read_dir("/proc/self/fd").map_or(0, |files| files.count().saturating_sub(1)),
            children,
            memory: held(&fs::read_to_string("/proc/self/status").unwrap_or_default()),
        }
    }
}

/// The memory in kilobytes that is not backed by files, from the text of `/proc/self/status`.
///
/// A machine that is short of memory swaps out what was not touched lately. That is still held, so
/// it is counted: without it a leak could shrink and plain work could grow.
pub fn held(status: &str) -> usize {
    ["RssAnon:", "VmSwap:"]
        .iter()
        .filter_map(|part| {
            let line = status.lines().find_map(|line| line.strip_prefix(part))?;
            line.split_whitespace().next()?.parse::<usize>().ok()
        })
        .sum()
}

/// The names of the threads that run now, in order. A pool names its threads alike but for a
/// number, and those are one name with their count.
fn threads() -> String {
    let mut names = BTreeMap::<String, usize>::new();
    for task in fs::read_dir("/proc/self/task")
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = fs::read_to_string(task.path().join("comm")).unwrap_or_default();
        let name = name
            .trim_end()
            .trim_end_matches(|c: char| c.is_ascii_digit());
        *names.entry(name.to_owned()).or_default() += 1;
    }
    let names: Vec<_> = names
        .iter()
        .map(|(name, n)| format!("{n} {name}"))
        .collect();
    names.join(", ")
}

impl fmt::Display for Usage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            threads,
            files,
            children,
            memory,
        } = self;
        write!(
            f,
            "{threads} threads, {files} files, {children} children, {memory} kB"
        )
    }
}

/// Runs `round` until everything is warm, then `rounds` times twice over, and panics if threads,
/// files or children were left behind or memory went on growing.
///
/// Memory is judged by the second half: an allocator keeps some of what it was given, so the
/// first rounds always grow, while a leak grows by as much in the second half as in the first.
/// `round` is given its number, counting from 0. `slack` is the growth in kilobytes to accept there.
///
/// The numbers belong to the process, and other tests running in it disturb them. So the test that
/// calls this is run once more by itself, and that run is the one that counts.
pub fn assert_no_leak(rounds: usize, slack: usize, mut round: impl FnMut(usize)) {
    if !alone() {
        return;
    }
    let mut numbers = 0..;
    let mut run = |count: usize| {
        numbers.by_ref().take(count).for_each(&mut round);
        Usage::now()
    };
    let warm = run(rounds.div_ceil(2));
    let threads_when_warm = threads();
    let first = run(rounds);
    let mut second = run(rounds);
    let more = |now: &Usage| {
        now.threads > warm.threads || now.files > warm.files || now.children > warm.children
    };
    // A library may end a thread of its own a moment after it was dropped. A leak stays.
    let begin = Instant::now();
    while more(&second) && begin.elapsed() < SETTLE {
        thread::park_timeout(Duration::from_millis(5));
        let memory = second.memory;
        second = Usage {
            memory,
            ..Usage::now()
        };
    }
    let left_behind = more(&second);
    let grew = second.memory > first.memory + slack;
    assert!(
        !left_behind && !grew,
        "leak over {rounds} rounds.\nwarm:   {warm}\nfirst:  {first}\nsecond: {second}\n\
         threads when warm: {threads_when_warm}\nthreads now:       {}",
        threads()
    );
}

/// Whether this process has one pool of memory for all its threads. Without that the test this
/// thread belongs to is run again in a process that has, and must pass there.
///
/// glibc gives threads pools of their own, up to eight for each processor, and keeps what was
/// freed in them. Several threads that decode covers fill them one after another, which looks like
/// a leak for minutes and is none.
///
/// [`assert_no_leak`] asks this itself. A test that does more than that asks first and returns
/// when it is `false`.
pub fn alone() -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is how the run knows itself"
    )]
    let pools = env::var_os(POOLS);
    if pools.is_some_and(|most| most == "1") {
        return true;
    }
    // The harness names the thread of a test after it. Anything else is measured where it is.
    let thread = thread::current();
    let Some(name) = thread.name().filter(|name| *name != "main") else {
        return true;
    };
    let run = env::current_exe().and_then(|test| {
        Command::new(test)
            .args(["--exact", name, "--nocapture", "--include-ignored"])
            .env(POOLS, "1")
            .status()
    });
    let passed = run.as_ref().is_ok_and(ExitStatus::success);
    assert!(passed, "{name} by itself: {run:?}");
    false
}
