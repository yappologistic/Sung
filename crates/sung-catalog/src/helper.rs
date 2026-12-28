//! One helper program, the questions it has not answered, and the thread that looks after both.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::path::PathBuf;
use std::process::{ChildStdin, ChildStdout};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;
use sung_process::{Program, Running};

use crate::{Config, Error};

/// The helper's source, part of this binary.
const SOURCE: &str = include_str!("helper.py");
/// How long a program may take to be gone once its output has ended.
const GOODBYE: Duration = Duration::from_millis(500);
/// The longest answer: a playlist of 5,000 songs is about 2 MB.
const LONGEST: u64 = 32 * 1024 * 1024;

/// Writes the helper where Python can read it and returns the config with its path.
pub(crate) fn install(config: Config) -> io::Result<Installed> {
    fs::create_dir_all(&config.directory)?;
    let script = config.directory.join("helper.py");
    if fs::read(&script).ok().as_deref() != Some(SOURCE.as_bytes()) {
        // Another Sung may be starting it right now, so it is replaced in one step.
        let part = config
            .directory
            .join(format!("helper-{}.part", std::process::id()));
        fs::write(&part, SOURCE)?;
        fs::rename(&part, &script)?;
    }
    Ok(Installed { config, script })
}

/// The config and where the helper was written.
#[derive(Debug)]
pub(crate) struct Installed {
    config: Config,
    script: PathBuf,
}

type Reply = Box<dyn FnOnce(Result<Value, Error>) + Send>;

enum Message {
    Ask {
        id: u64,
        text: String,
        limit: Duration,
        reply: Reply,
    },
    Cancel(u64),
    /// A question is likely soon.
    Warm,
    /// There are newer libraries in this directory.
    Renewed(PathBuf),
    /// From the program with this number.
    Answer(u64, String),
    /// The output of the program with this number ended.
    Gone(u64),
    Quit,
}

/// Stands for a question. Dropping it withdraws the question: its closure is dropped without
/// being called, unless it is running at that moment.
#[derive(Debug)]
#[must_use = "dropping this withdraws the question"]
pub(crate) struct Ticket {
    id: u64,
    inbox: Sender<Message>,
}

impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ask { .. } => "Ask",
            Self::Cancel(_) => "Cancel",
            Self::Warm => "Warm",
            Self::Renewed(_) => "Renewed",
            Self::Answer(..) => "Answer",
            Self::Gone(_) => "Gone",
            Self::Quit => "Quit",
        })
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = self.inbox.send(Message::Cancel(self.id));
    }
}

/// A handle to one helper program, whether it runs at the moment or not.
#[derive(Debug)]
pub(crate) struct Helper {
    inbox: Sender<Message>,
    last_id: AtomicU64,
    thread: Option<JoinHandle<()>>,
}

impl Helper {
    pub(crate) fn new(role: &'static str, installed: Arc<Installed>) -> io::Result<Self> {
        let (inbox, messages) = channel();
        let keeper = Keeper {
            role,
            renewed: installed.config.renewed.clone(),
            installed,
            inbox: inbox.clone(),
            program: None,
            number: 0,
            waiting: HashMap::new(),
            idle_since: Instant::now(),
        };
        let thread = std::thread::Builder::new()
            .name(role.into())
            .spawn(move || keeper.run(&messages))?;
        Ok(Self {
            inbox,
            last_id: AtomicU64::new(0),
            thread: Some(thread),
        })
    }

    /// Starts the program ahead of a question.
    pub(crate) fn warm(&self) {
        let _ = self.inbox.send(Message::Warm);
    }

    /// Has the next question answered with the libraries in this directory.
    pub(crate) fn renewed(&self, libraries: PathBuf) {
        let _ = self.inbox.send(Message::Renewed(libraries));
    }

    pub(crate) fn ask(
        &self,
        mut question: Value,
        limit: Duration,
        reply: impl FnOnce(Result<Value, Error>) + Send + 'static,
    ) -> Ticket {
        let id = self.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        if let Value::Object(fields) = &mut question {
            fields.insert("id".to_owned(), id.into());
        }
        let _ = self.inbox.send(Message::Ask {
            id,
            text: question.to_string(),
            limit,
            reply: Box::new(reply),
        });
        Ticket {
            id,
            inbox: self.inbox.clone(),
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.inbox.send(Message::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Waiting {
    text: String,
    until: Instant,
    reply: Reply,
    /// The program died with this question once already.
    again: bool,
}

struct Keeper {
    role: &'static str,
    installed: Arc<Installed>,
    renewed: Option<PathBuf>,
    inbox: Sender<Message>,
    program: Option<Live>,
    /// Counts programs, so that a line from an old one is recognised.
    number: u64,
    waiting: HashMap<u64, Waiting>,
    idle_since: Instant,
}

/// A program that runs, and the thread that reads from it.
struct Live {
    running: Running,
    input: Option<ChildStdin>,
    reader: Option<JoinHandle<()>>,
    /// It left a question unanswered for too long and is not to be trusted with another, or there are
    /// newer libraries than its own. What it was asked besides may still be answered, until there is
    /// something new to ask.
    stuck: bool,
}

impl Keeper {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let message = match self.wake_at() {
                Some(at) => messages.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            let busy = !self.waiting.is_empty();
            match message {
                Ok(Message::Ask {
                    id,
                    text,
                    limit,
                    reply,
                }) => {
                    let question = Waiting {
                        text,
                        until: Instant::now() + limit,
                        reply,
                        again: false,
                    };
                    self.ask(id, question);
                }
                Ok(Message::Cancel(id)) => {
                    if self.waiting.remove(&id).is_some() {
                        self.write(&format!("{{\"cancel\":{id}}}"));
                    }
                }
                Ok(Message::Warm) => {
                    // If it cannot start, the question that needs it says so.
                    if self.program.is_none() {
                        self.program = self.start().ok();
                    }
                    self.idle_since = Instant::now();
                }
                Ok(Message::Renewed(libraries)) => {
                    self.renewed = Some(libraries);
                    if let Some(live) = &mut self.program {
                        live.stuck = true;
                    }
                }
                Ok(Message::Answer(number, text)) if number == self.number => self.answer(&text),
                Ok(Message::Gone(number)) if number == self.number => self.gone(),
                Ok(Message::Answer(..) | Message::Gone(_)) => {}
                Ok(Message::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => self.overdue(),
            }
            if busy || !self.waiting.is_empty() {
                self.idle_since = Instant::now();
            }
            if self.waiting.is_empty() && self.program.as_ref().is_some_and(|live| live.stuck) {
                self.program = None;
            }
        }
    }

    /// When something has to happen without a message.
    fn wake_at(&self) -> Option<Instant> {
        let earliest = self.waiting.values().map(|question| question.until).min();
        earliest.or_else(|| {
            self.program
                .as_ref()
                .map(|_| self.idle_since + self.installed.config.idle)
        })
    }

    fn overdue(&mut self) {
        let now = Instant::now();
        if self.waiting.is_empty() {
            if now >= self.idle_since + self.installed.config.idle {
                self.program = None;
            }
            return;
        }
        for (_, question) in self.waiting.extract_if(|_, question| question.until <= now) {
            (question.reply)(Err(Error::Offline));
            if let Some(live) = &mut self.program {
                live.stuck = true;
            }
        }
    }

    fn ask(&mut self, id: u64, question: Waiting) {
        if self.program.as_ref().is_none_or(|live| live.stuck) {
            // The one before ends first.
            self.program = None;
            let mut before: Vec<(u64, Waiting)> = self.waiting.drain().collect();
            before.sort_unstable_by_key(|(id, _)| *id);
            match self.start() {
                Ok(live) => self.program = Some(live),
                Err(error) => {
                    for (_, question) in before {
                        (question.reply)(Err(error.clone()));
                    }
                    return (question.reply)(Err(error));
                }
            }
            for (id, question) in before {
                self.write(&question.text);
                self.waiting.insert(id, question);
            }
        }
        self.write(&question.text);
        self.waiting.insert(id, question);
    }

    fn start(&mut self) -> Result<Live, Error> {
        self.number += 1;
        let mut program = Program::python(&self.installed.config.python)
            .arg(&self.installed.script)
            .arg(self.role)
            .args(&self.renewed)
            .with_input();
        if let Some(modules) = &self.installed.config.modules {
            program = program.env("PYTHONPATH", modules);
        }
        let mut running = program.spawn().map_err(|error| match error {
            sung_process::Error::Missing(name) => Error::Missing(name),
            refused @ sung_process::Error::Refused { .. } => Error::Other(refused.to_string()),
        })?;
        let input = running.take_input();
        let output = running.take_output();
        let (inbox, number) = (self.inbox.clone(), self.number);
        let reader = std::thread::Builder::new()
            .name("answers".into())
            .spawn(move || {
                if let Some(output) = output {
                    read_lines(output, |line| {
                        inbox.send(Message::Answer(number, line)).is_ok()
                    });
                }
                let _ = inbox.send(Message::Gone(number));
            })
            .map_err(|error| Error::Other(error.to_string()))?;
        Ok(Live {
            running,
            input,
            reader: Some(reader),
            stuck: false,
        })
    }

    /// Writes a line. If the program is gone its reader says so too, and that is where the
    /// questions are taken care of.
    fn write(&mut self, text: &str) {
        if let Some(input) = self.program.as_mut().and_then(|live| live.input.as_mut()) {
            let _ = writeln!(input, "{text}").and_then(|()| input.flush());
        }
    }

    fn answer(&mut self, text: &str) {
        let Ok(Value::Object(mut answer)) = serde_json::from_str(text) else {
            return;
        };
        let Some(question) = answer
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|id| self.waiting.remove(&id))
        else {
            return;
        };
        (question.reply)(match answer.remove("ok") {
            Some(ok) => Ok(ok),
            None => Err(failure(answer.get("error").unwrap_or(&Value::Null))),
        });
    }

    /// The program ended by itself. Its questions are asked once more; they only read.
    fn gone(&mut self) {
        let words = self.program.take().map(|mut live| {
            live.running.wait(GOODBYE);
            live.running.last_words()
        });
        for (id, question) in std::mem::take(&mut self.waiting) {
            if question.again {
                let words = words.as_deref().unwrap_or_default();
                let line = words
                    .lines()
                    .last()
                    .unwrap_or("the catalogue helper stopped");
                (question.reply)(Err(Error::Other(line.to_owned())));
            } else {
                let again = Waiting {
                    again: true,
                    ..question
                };
                self.ask(id, again);
            }
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        // It only reads, so there is nothing to let it finish. Its output ends with it, and with
        // that the reader.
        self.running.killer().kill();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn read_lines(output: ChildStdout, mut line: impl FnMut(String) -> bool) {
    let mut output = BufReader::new(output);
    loop {
        let mut text = String::new();
        match output.by_ref().take(LONGEST).read_line(&mut text) {
            Ok(read) if read > 0 && line(text) => {}
            _ => return,
        }
    }
}

fn failure(error: &Value) -> Error {
    let field = |name: &str| error.get(name).and_then(Value::as_str).unwrap_or_default();
    let text = field("text").to_owned();
    match field("kind") {
        "missing" => Error::Missing(text),
        "offline" => Error::Offline,
        "sign_in" => Error::SignIn,
        "unavailable" => Error::Unavailable,
        "region" => Error::Region,
        "busy" => Error::Busy,
        "old" => Error::Old(text),
        _ => Error::Other(text),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;

    /// All that answer in the program wait for a site that says nothing. One question ran out of
    /// time, and others still wait: a new one must not be put behind them.
    #[test]
    fn a_new_question_is_not_put_to_a_program_that_is_stuck() {
        let directory = tempfile::tempdir().unwrap();
        let installed = install(Config {
            client: sung_net::Client::new("test"),
            sound_site: None,
            python: "python3".into(),
            directory: directory.path().to_owned(),
            modules: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/modules")),
            renewed: None,
            idle: Duration::from_mins(1),
            site: None,
        });
        let helper = Helper::new("browse", Arc::new(installed.unwrap())).unwrap();
        let (answers, inbox) = channel();
        let ask = |query: &'static str, limit| {
            let question = json!({"op": "search", "query": query, "filter": "songs", "after": 0});
            let answers = answers.clone();
            helper.ask(question, limit, move |answer| {
                answers.send((query, answer.is_ok())).unwrap();
            })
        };
        let long = Duration::from_mins(1);
        let _warm = ask("miles", long);
        assert_eq!(inbox.recv_timeout(long).unwrap(), ("miles", true));
        let _slow = [(); 3].map(|()| ask("slow", long));
        let _late = ask("slow", Duration::from_millis(300));
        assert_eq!(inbox.recv_timeout(long).unwrap(), ("slow", false));
        let begun = Instant::now();
        let _new = ask("miles", long);
        assert_eq!(inbox.recv_timeout(long).unwrap(), ("miles", true));
        // The site says nothing for 30 s.
        assert!(begun.elapsed() < Duration::from_secs(15));
    }
}
