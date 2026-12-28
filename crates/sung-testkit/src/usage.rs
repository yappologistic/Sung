//! What a process holds, and a check that it does not grow.

#[cfg(target_os = "linux")]
mod linux;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};
use std::{env, fmt, io, process, thread};

#[cfg(not(target_os = "linux"))]
use sung_native::usage as system;

#[cfg(target_os = "linux")]
use self::linux as system;

/// The variable by which glibc is told how many pools of memory to have at most. Elsewhere it only
/// says that a test runs by itself.
const POOLS: &str = "MALLOC_ARENA_MAX";
/// The one that keeps it from raising the size from which on memory is given back at once.
const LARGE: &str = "MALLOC_MMAP_THRESHOLD_";

/// How many times more the rounds are run while memory grows.
const MORE: usize = 6;

/// How long threads that are ending may take.
const SETTLE: Duration = Duration::from_secs(2);

/// Threads, open files, child processes and memory of a process at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    /// Running threads.
    pub threads: usize,
    /// Open files, sockets and pipes. On Windows everything else it has a handle to as well.
    pub files: usize,
    /// Children that run. On Unix also those that ended and were not waited for.
    pub children: usize,
    /// Memory in kilobytes that is not backed by files, in the machine or swapped out.
    pub memory: usize,
}

impl Usage {
    /// Reads the numbers of this process now.
    pub fn now() -> Self {
        let usage = Self::of(process::id());
        #[expect(clippy::panic, reason = "a test that cannot measure proves nothing")]
        usage.unwrap_or_else(|error| panic!("nothing says what this process holds: {error}"))
    }

    /// Those of another process of this user.
    pub fn of(process: u32) -> io::Result<Self> {
        Ok(Self {
            threads: system::threads(process)?.len(),
            files: system::files(process)?,
            children: system::children(process)?.len(),
            memory: usize::try_from(system::memory(process)? / 1024).unwrap_or(usize::MAX),
        })
    }
}

/// The programs that a process has started and that still run, by their numbers: those with this
/// name, or all. The name has no `.exe` at its end on Windows either.
pub fn children<'a>(process: u32, name: impl Into<Option<&'a str>>) -> io::Result<Vec<u32>> {
    let name = name.into();
    let children = system::children(process)?.into_iter();
    Ok(children
        .filter(|(_, own)| name.is_none_or(|name| own == name))
        .map(|(id, _)| id)
        .collect())
}

/// All that a process started, and what those started, by their numbers. The program that does the
/// work may be started by another of the same name: what Chocolatey puts in `PATH` is no more than
/// that.
pub fn family(process: u32) -> io::Result<Vec<u32>> {
    let mut all = children(process, None)?;
    let mut next = 0;
    while let Some(one) = all.get(next) {
        all.extend(children(*one, None)?);
        next += 1;
    }
    Ok(all)
}

/// Whether a process runs. On Unix one that ended and was not waited for does not.
pub fn runs(process: u32) -> bool {
    system::threads(process).is_ok_and(|threads| !threads.is_empty())
}

/// Ends a process at once, without asking it.
pub fn kill(process: u32) -> io::Result<()> {
    let id = process.to_string();
    if cfg!(windows) {
        carry_out(Command::new("taskkill").args(["/F", "/PID", &id]))
    } else {
        carry_out(Command::new("kill").args(["-KILL", &id]))
    }
}

/// Makes a process stand still, as one that hangs.
pub fn stop(process: u32) -> io::Result<()> {
    #[cfg(windows)]
    return system::stop(process);
    #[cfg(not(windows))]
    carry_out(Command::new("kill").args(["-STOP", &process.to_string()]))
}

fn carry_out(command: &mut Command) -> io::Result<()> {
    let output = command.output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{output:?}")))
    }
}

/// How many threads run now that are not the system's. macOS and Windows have a pool of threads
/// without a name that come and go by themselves, and all of ours have one.
fn ours() -> usize {
    let threads = system::threads(process::id()).unwrap_or_default();
    let ours = threads
        .iter()
        .filter(|name| cfg!(target_os = "linux") || !name.is_empty());
    ours.count()
}

/// The names of the threads that run now, in order. A pool names its threads alike but for a
/// number, and those are one name with their count.
pub fn threads() -> String {
    let mut names = BTreeMap::<String, usize>::new();
    for name in system::threads(process::id()).unwrap_or_default() {
        let name = name.trim_end_matches(|c: char| c.is_ascii_digit());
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

/// How many files more there may be after so many rounds than before. The threads that Windows has
/// in every program open and keep a few things of their own, now and then. One that stays for each
/// round is far more.
pub fn strays(rounds: usize) -> usize {
    if cfg!(windows) {
        (rounds / 4).min(8)
    } else {
        0
    }
}

/// Runs `round` until everything is warm, then `rounds` times twice over, and panics if threads,
/// files or children were left behind or memory went on growing.
///
/// Memory is judged by the second half: an allocator keeps some of what it was given, so the
/// first rounds always grow, while a leak grows by as much in the second half as in the first.
/// So are handles on Windows. While it does, the rounds go on for a while: an allocator that takes
/// longer comes to an end, and a leak does not. `slack` is the growth in kilobytes to accept
/// between one time and the next, and over two of them once it grew by more. `round` is given its
/// number, counting from 0.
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
    let (threads_when_warm, ours_when_warm) = (threads(), ours());
    let first = run(rounds);
    let mut second = run(rounds);
    let mut memory = vec![first.memory, second.memory];
    let mut open = vec![first.files, second.files];
    // Once it grew, a single quiet time may be chance.
    let grows = |all: &[usize], slack: usize| match all {
        [.., before, _, now] | [before, now] => *now > before + slack,
        _ => false,
    };
    // Windows may open several things at once for a thread of its own, and only a leak goes on.
    let opens = |open: &[usize]| cfg!(windows) && grows(open, strays(rounds));
    while (grows(&memory, slack) || opens(&open)) && memory.len() < 2 + MORE {
        second = run(rounds);
        memory.push(second.memory);
        open.push(second.files);
    }
    if memory.len() > 2 {
        let _ = writeln!(
            io::stderr(),
            "it took long to settle: {memory:?} kB, {open:?} files"
        );
    }
    let files = if cfg!(windows) {
        open.iter().nth_back(2).unwrap_or(&first.files) + strays(rounds)
    } else {
        warm.files
    };
    let more = |now: &Usage| {
        now.threads > warm.threads || now.files > files || now.children > warm.children
    };
    // A library may end a thread of its own a moment after it was dropped. A leak stays.
    let begin = Instant::now();
    while more(&second) && begin.elapsed() < SETTLE {
        thread::park_timeout(Duration::from_millis(5));
        second = Usage {
            memory: second.memory,
            ..Usage::now()
        };
    }
    // By now every thread has its name, which it gives itself.
    if ours() <= ours_when_warm {
        second.threads = second.threads.min(warm.threads);
    }
    let left_behind = more(&second);
    let grew = grows(&memory, slack);
    assert!(
        !left_behind && !grew,
        "leak over {rounds} rounds.\nwarm:   {warm}\nfirst:  {first}\nsecond: {second}\n\
         memory, each time: {memory:?} kB\n\
         files, each time: {open:?}\n\
         threads when warm: {threads_when_warm}\nthreads now:       {}",
        threads()
    );
}

/// Whether this process has one pool of memory for all its threads. Without that the test this
/// thread belongs to is run again in a process that has, and must pass there.
///
/// glibc gives threads pools of their own, up to eight for each processor, and keeps what was
/// freed in them. Several threads that decode covers fill them one after another, which looks like
/// a leak for minutes and is none. It also keeps large pieces, once it has seen them come and go,
/// instead of giving them back.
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
            .env(LARGE, "131072")
            .status()
    });
    let passed = run.as_ref().is_ok_and(ExitStatus::success);
    assert!(passed, "{name} by itself: {run:?}");
    false
}
