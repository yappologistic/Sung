//! What the site said about words, and what it is being asked about them.
//!
//! Whoever wants something says so with [`Shelf::want`]. What was asked in the last hours is
//! there at once, what is being asked is not asked twice, and the rest is asked. So the list of
//! songs of a search for everything is also the page with only songs, and going back a letter
//! costs nothing.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::json;
use sung_model::Collection;
use sung_net::Cancel;

use crate::Error;
use crate::answers::{self, Hint, Kind, Step};
use crate::crew::Hand;
use crate::site::{Site, Trouble};

/// The most answers that are kept: those of a dozen searches. Each is some 20 rows, about 12 KB.
const KEPT: usize = 72;
/// How long they are good for. What there is of somebody hardly changes in an evening, and whoever
/// searches for the same again is after what they saw.
const AGE: Duration = Duration::from_hours(2);
/// The most questions that go on although nobody waits for them any more. Ending one closes its
/// connection, and opening another takes longer than the rest of most answers.
const UNWANTED: usize = 5;
/// No answer takes this long unless something is wrong. Then a connection is not worth saving.
const LATE: Duration = Duration::from_secs(1);

/// What can be asked about words. They are in small letters, because the site makes no difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// What stands under the search field while they are typed.
    Hint(Arc<str>),
    /// The first results of a kind.
    First(Kind, Arc<str>),
    /// Those that follow, by what the site said to say for them.
    Next(Kind, Arc<str>),
}

/// An answer.
#[derive(Clone, Debug)]
pub(crate) enum Got {
    Hint(Arc<Hint>),
    Best(Option<Collection>),
    Step(Arc<Step>),
}

/// Why there is none. `None` if the helper may know better.
pub(crate) type Fault = Option<Error>;

type Tell = Box<dyn FnOnce(Result<Got, Fault>) + Send>;

struct Waiter {
    cancel: Cancel,
    tell: Tell,
}

struct Entry {
    number: u64,
    want: Want,
    state: State,
}

enum State {
    Coming {
        cancel: Cancel,
        begun: Option<Instant>,
        waiters: Vec<Waiter>,
    },
    Here(Instant, Got),
}

#[derive(Default)]
struct Table {
    is_closed: bool,
    last_number: u64,
    /// The latest used last.
    entries: VecDeque<Entry>,
}

/// The answers and the questions under way.
pub(crate) struct Shelf {
    site: Arc<Site>,
    hand: Hand,
    table: Mutex<Table>,
}

impl std::fmt::Debug for Shelf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Shelf of {}", self.table.lock().entries.len())
    }
}

impl Entry {
    fn is_wanted(&self) -> bool {
        match &self.state {
            State::Coming { waiters, .. } => {
                waiters.iter().any(|waiter| !waiter.cancel.is_cancelled())
            }
            State::Here(..) => true,
        }
    }
}

impl Table {
    /// Ends questions that nobody waits for if they were not begun, take too long or are too many.
    fn tidy(&mut self) {
        let mut spared = 0;
        // From the latest on.
        let mut keep = Vec::with_capacity(self.entries.len());
        for entry in self.entries.iter().rev() {
            keep.push(match &entry.state {
                State::Here(at, _) => at.elapsed() < AGE,
                State::Coming { .. } if entry.is_wanted() => true,
                State::Coming { cancel, begun, .. } => {
                    let goes_on = begun.is_some_and(|begun| begun.elapsed() < LATE);
                    let goes_on = goes_on && spared < UNWANTED;
                    spared += usize::from(goes_on);
                    if !goes_on {
                        cancel.cancel();
                    }
                    goes_on
                }
            });
        }
        self.entries.retain(|_| keep.pop().unwrap_or(true));
        let here = |entry: &Entry| matches!(entry.state, State::Here(..));
        while self.entries.iter().filter(|entry| here(entry)).count() > KEPT {
            let Some(oldest) = self.entries.iter().position(here) else {
                break;
            };
            self.entries.remove(oldest);
        }
    }

    fn position(&self, number: u64) -> Option<usize> {
        self.entries.iter().position(|entry| entry.number == number)
    }
}

impl Shelf {
    pub(crate) fn new(site: Arc<Site>, hand: Hand) -> Self {
        Self {
            site,
            hand,
            table: Mutex::default(),
        }
    }

    /// Whether this was asked, and the answer is there or on its way to somebody.
    pub(crate) fn knows(&self, want: &Want) -> bool {
        let mut table = self.table.lock();
        table.tidy();
        table.entries.iter().any(|entry| entry.want == *want)
    }

    /// Forgets the answers, the questions and who asked them, and takes no more of them. Whoever
    /// waits may hold this, so one that came later would keep all of it for good.
    pub(crate) fn close(&self) {
        let entries = {
            let mut table = self.table.lock();
            table.is_closed = true;
            std::mem::take(&mut table.entries)
        };
        // Outside of the lock: somebody may let go of the last handle to this.
        drop(entries);
    }

    /// Has `tell` called with the answer, at once if it is there. It is dropped without that once
    /// `cancel` is on or this is closed.
    pub(crate) fn want(
        self: &Arc<Self>,
        want: Want,
        cancel: &Cancel,
        tell: impl FnOnce(Result<Got, Fault>) + Send + 'static,
    ) {
        let waiter = Waiter {
            cancel: cancel.clone(),
            tell: Box::new(tell),
        };
        let mut table = self.table.lock();
        if table.is_closed {
            return drop(table);
        }
        table.tidy();
        let there = table.entries.iter().position(|entry| entry.want == want);
        if let Some(mut entry) = there.and_then(|at| table.entries.remove(at)) {
            let got = match &mut entry.state {
                State::Here(_, got) => Ok((got.clone(), waiter)),
                State::Coming { waiters, .. } => {
                    waiters.push(waiter);
                    Err(())
                }
            };
            table.entries.push_back(entry);
            drop(table);
            if let Ok((got, waiter)) = got {
                waiter.hear(Ok(got));
            }
            return;
        }
        table.last_number += 1;
        let number = table.last_number;
        table.entries.push_back(Entry {
            number,
            want,
            state: State::Coming {
                cancel: Cancel::new(),
                begun: None,
                waiters: vec![waiter],
            },
        });
        drop(table);
        let of = Arc::clone(self);
        self.hand.start(move || of.fetch(number));
    }

    /// Asks the site for an entry, unless nobody wants that any more.
    fn fetch(&self, number: u64) {
        let (want, cancel) = {
            let mut table = self.table.lock();
            let Some(at) = table.position(number) else {
                return;
            };
            if !table.entries.get(at).is_some_and(Entry::is_wanted) {
                table.entries.remove(at);
                return;
            }
            let Some(Entry {
                want,
                state: State::Coming { cancel, begun, .. },
                ..
            }) = table.entries.get_mut(at)
            else {
                return;
            };
            *begun = Some(Instant::now());
            (want.clone(), cancel.clone())
        };
        let got = self.ask(&want, &cancel);
        self.finish(number, &got.map_err(|trouble| trouble.settled()));
    }

    fn ask(&self, want: &Want, cancel: &Cancel) -> Result<Got, Trouble> {
        Ok(match want {
            Want::Hint(words) => {
                let body = json!({"input": words});
                let answer = self
                    .site
                    .ask("music/get_search_suggestions", body, cancel)?;
                Got::Hint(Arc::new(answers::hint(&answer)))
            }
            Want::First(kind, words) => {
                let body = match kind.params() {
                    Some(params) => json!({"query": words, "params": params}),
                    None => json!({"query": words}),
                };
                let answer = self.site.ask("search", body, cancel)?;
                match kind {
                    Kind::Best => Got::Best(answers::best(&answer)?),
                    kind => Got::Step(Arc::new(answers::step(*kind, &answer)?)),
                }
            }
            Want::Next(kind, token) => {
                let body = json!({"continuation": token});
                let answer = self.site.ask("search", body, cancel)?;
                Got::Step(Arc::new(answers::next_step(*kind, &answer)?))
            }
        })
    }

    /// Keeps an answer and gives it to those that wait. A failure is not kept.
    fn finish(&self, number: u64, got: &Result<Got, Fault>) {
        let waiters = {
            let mut table = self.table.lock();
            let entry = table.position(number);
            let Some(Entry {
                want,
                state: State::Coming { waiters, .. },
                ..
            }) = entry.and_then(|at| table.entries.remove(at))
            else {
                return;
            };
            if let Ok(got) = got {
                table.entries.push_back(Entry {
                    number,
                    want,
                    state: State::Here(Instant::now(), got.clone()),
                });
            }
            waiters
        };
        for waiter in waiters {
            waiter.hear(got.clone());
        }
    }
}

impl Waiter {
    fn hear(self, got: Result<Got, Fault>) {
        if !self.cancel.is_cancelled() {
            (self.tell)(got);
        }
    }
}
