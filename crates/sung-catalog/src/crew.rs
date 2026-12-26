//! A few threads that wait for the network.

use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::{Condvar, Mutex};

/// The most threads: for the five questions of a search, those of a guess, those of a search that
/// was given up and has not ended, and one for a letter.
const MOST: usize = 16;
/// How long a thread without work stays for more.
const REST: Duration = Duration::from_secs(10);

type Job = Box<dyn FnOnce() + Send>;

/// One thread that is always there, so that work is always done, and others that are started when
/// there is more of it and end when there is none. Dropping it forgets the
/// work that was not begun and waits for the rest, so whatever ends that has to be told before.
#[derive(Debug)]
pub(crate) struct Crew(Arc<Shared>);

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    bell: Condvar,
}

#[derive(Default)]
struct State {
    jobs: VecDeque<Job>,
    /// How many threads wait for work.
    free: usize,
    /// How many there are.
    count: usize,
    threads: Vec<JoinHandle<()>>,
    is_over: bool,
}

impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = self.state.lock();
        write!(f, "{} of {} threads free", state.free, state.count)
    }
}

impl Crew {
    pub(crate) fn new() -> io::Result<Self> {
        let crew = Self(Arc::default());
        let mut state = crew.0.state.lock();
        state.threads.push(spawn(&crew.0)?);
        state.count = 1;
        drop(state);
        Ok(crew)
    }

    /// A handle for work that brings more work. It does not keep the threads.
    pub(crate) fn hand(&self) -> Hand {
        Hand(Arc::clone(&self.0))
    }
}

/// Gives work to a [`Crew`].
#[derive(Clone, Debug)]
pub(crate) struct Hand(Arc<Shared>);

impl Hand {
    /// Has a thread do this, unless the crew is gone. It is begun in the order it was given.
    pub(crate) fn start(&self, job: impl FnOnce() + Send + 'static) {
        let shared = &self.0;
        let mut state = shared.state.lock();
        if state.is_over {
            return;
        }
        for done in state.threads.extract_if(.., |thread| thread.is_finished()) {
            // It is over, so this does not wait. A panic was reported by the panic hook.
            let _ = done.join();
        }
        state.jobs.push_back(Box::new(job));
        if state.free < state.jobs.len()
            && state.count < MOST
            // Without another the ones that are there get to it later.
            && let Ok(thread) = spawn(shared)
        {
            state.count += 1;
            state.threads.push(thread);
        }
        shared.bell.notify_one();
    }
}

fn spawn(shared: &Arc<Shared>) -> io::Result<JoinHandle<()>> {
    let of = Arc::clone(shared);
    std::thread::Builder::new()
        .name("catalogue".into())
        .spawn(move || of.work())
}

impl Shared {
    fn work(&self) {
        let mut state = self.state.lock();
        loop {
            if let Some(job) = state.jobs.pop_front() {
                drop(state);
                job();
                state = self.state.lock();
                continue;
            }
            if state.is_over {
                break;
            }
            state.free += 1;
            let is_late = if state.count > 1 {
                self.bell.wait_for(&mut state, REST).timed_out()
            } else {
                self.bell.wait(&mut state);
                false
            };
            state.free -= 1;
            if is_late && state.jobs.is_empty() && state.count > 1 {
                break;
            }
        }
        state.count -= 1;
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        let (jobs, threads) = {
            let mut state = self.0.state.lock();
            state.is_over = true;
            (
                std::mem::take(&mut state.jobs),
                std::mem::take(&mut state.threads),
            )
        };
        // Outside of the lock: what they hold may want to give work when it is dropped.
        drop(jobs);
        self.0.bell.notify_all();
        for thread in threads {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::channel;

    use super::*;

    #[test]
    fn work_is_done_by_a_few_threads_that_stay_for_more() {
        let crew = Crew::new().unwrap();
        let (done, inbox) = channel();
        for number in 0..200 {
            let done = done.clone();
            crew.hand().start(move || done.send(number).unwrap());
        }
        let mut all: Vec<i32> = (0..200).map(|_| inbox.recv().unwrap()).collect();
        all.sort_unstable();
        assert!(all.into_iter().eq(0..200));
        assert!(crew.0.state.lock().count <= MOST);
    }

    #[test]
    fn as_many_as_fit_are_done_side_by_side() {
        let crew = Crew::new().unwrap();
        let meeting = Arc::new(std::sync::Barrier::new(MOST));
        let (done, inbox) = channel();
        for _ in 0..MOST {
            let (meeting, done) = (Arc::clone(&meeting), done.clone());
            crew.hand().start(move || {
                meeting.wait();
                done.send(()).unwrap();
            });
        }
        for _ in 0..MOST {
            inbox.recv_timeout(Duration::from_secs(20)).unwrap();
        }
    }

    #[test]
    fn what_was_not_begun_is_forgotten_at_the_end() {
        let crew = Crew::new().unwrap();
        let hand = crew.hand();
        let begun = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(std::sync::Barrier::new(MOST + 1));
        for _ in 0..MOST {
            let (begun, gate) = (Arc::clone(&begun), Arc::clone(&gate));
            hand.start(move || {
                gate.wait();
                begun.fetch_add(1, Ordering::Relaxed);
                gate.wait();
            });
        }
        gate.wait();
        for _ in 0..50 {
            let begun = Arc::clone(&begun);
            hand.start(move || {
                begun.fetch_add(1000, Ordering::Relaxed);
            });
        }
        let end = std::thread::spawn(move || drop(crew));
        while !hand.0.state.lock().is_over {
            std::thread::yield_now();
        }
        gate.wait();
        end.join().unwrap();
        assert_eq!(begun.load(Ordering::Relaxed), MOST);
        // Too late.
        let late = Arc::clone(&begun);
        hand.start(move || {
            late.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(begun.load(Ordering::Relaxed), MOST);
    }
}
