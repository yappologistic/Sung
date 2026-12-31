//! The thread that keeps Discord up to date. It owns the connection; the desktop only leaves the
//! newest state in a mailbox, and never waits for Discord.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use parking_lot::{Condvar, Mutex};
use sung_model::Status;

use super::Discord;
use super::activity::{Activity, Ask};
use super::ipc::{Allow, Link, Wire};
use super::pace::Pace;

/// How the worker is timed. One place, so that a test may make it quick.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timing {
    pub(crate) allow: Allow,
    /// How long the latest change waits, so that a run of skips is one update.
    pub(crate) debounce: Duration,
    /// Discord's window, of which never more than `limit` updates are used.
    pub(crate) window: Duration,
    pub(crate) limit: usize,
    /// How long the presence of the song before stays while the next one loads.
    pub(crate) hold: Duration,
    /// The first wait after Discord was not there, which doubles up to `retry_cap`.
    pub(crate) retry: Duration,
    pub(crate) retry_cap: Duration,
    /// How often a connection that shows an unchanged song is checked.
    pub(crate) health: Duration,
}

impl Timing {
    pub(crate) const USUAL: Self = Self {
        allow: Allow::USUAL,
        debounce: Duration::from_millis(600),
        window: Duration::from_secs(20),
        // One fewer than Discord's five, so that a clear or a reconnect never tips it over.
        limit: 4,
        hold: Duration::from_secs(10),
        retry: Duration::from_secs(2),
        retry_cap: Duration::from_secs(15),
        health: Duration::from_secs(15),
    };
}

/// The newest state, kept for the worker. One slot: what was not taken is replaced.
#[derive(Debug, Default)]
pub(crate) struct Mailbox {
    state: Mutex<Slot>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Slot {
    ask: Ask,
    rev: u64,
    closed: bool,
}

impl Mailbox {
    /// Leaves the newest state. Never waits for the worker, and does nothing when the state is
    /// one the worker was told of already.
    pub(crate) fn put(&self, ask: Ask) {
        let mut slot = self.state.lock();
        if slot.closed || ask.same(&slot.ask) {
            return;
        }
        slot.ask = ask;
        slot.rev = slot.rev.wrapping_add(1);
        drop(slot);
        self.changed.notify_one();
    }

    /// Ends the worker once it has said goodbye.
    pub(crate) fn close(&self) {
        self.state.lock().closed = true;
        self.changed.notify_all();
    }

    fn read(&self) -> (bool, u64, Ask) {
        let slot = self.state.lock();
        (slot.closed, slot.rev, slot.ask.clone())
    }

    /// Waits for a newer state, for the end, or for `wait` to pass. `None` waits without a
    /// deadline. A state that came while the worker was working is not slept through.
    fn wait(&self, seen: u64, wait: Option<Duration>) {
        let mut slot = self.state.lock();
        if slot.rev == seen && !slot.closed {
            match wait {
                Some(time) => {
                    let _ = self.changed.wait_for(&mut slot, time);
                }
                None => self.changed.wait(&mut slot),
            }
        }
    }
}

/// What the worker holds between turns.
#[derive(Debug)]
struct Keep {
    link: Option<Link>,
    /// What Discord shows on this connection, as far as Sung knows.
    shown: Option<Activity>,
    pace: Pace,
    retry_at: Option<Instant>,
    backoff: Duration,
    /// When the latest change may be sent, after the short wait that joins a run of skips.
    pending: Option<Instant>,
    /// When the connection was last known to be open.
    checked: Option<Instant>,
    /// Which place is tried first. One that takes a call and never answers uses up the time, and
    /// those after it have their turn the next time.
    first: usize,
}

impl Keep {
    fn new(timing: Timing) -> Self {
        Self {
            link: None,
            shown: None,
            pace: Pace::new(timing.window, timing.limit),
            retry_at: None,
            backoff: timing.retry,
            pending: None,
            checked: None,
            first: 0,
        }
    }

    /// Clears what is shown and closes the connection. The socket closing clears it on Discord's
    /// side as well, so the clear itself is best effort and skips the rate limit when needed.
    fn clear(&mut self, pid: u32, timing: Timing, now: Instant) {
        self.pending = None;
        if let Some(mut link) = self.link.take() {
            let until = now + timing.allow.goodbye;
            if self.shown.is_some()
                && self.pace.wait(now).is_none()
                && link.clear(pid, until).is_ok()
            {
                self.pace.sent(now);
            }
            let _ = link.leave(until);
            self.shown = None;
        }
        self.retry_at = None;
        self.backoff = timing.retry;
        self.checked = None;
    }

    /// The connection failed. The next try waits, longer each time.
    fn failed(&mut self, now: Instant, timing: Timing) {
        self.link = None;
        self.shown = None;
        self.pending = None;
        self.checked = None;
        let wait = self.backoff.min(timing.retry_cap);
        self.retry_at = Some(now + wait);
        self.backoff = (self.backoff * 2).min(timing.retry_cap);
    }
}

/// Where Discord may be, and what it is shown as.
pub(crate) fn run<F>(discord: &Discord, mail: &Mailbox, timing: Timing, mut open: F)
where
    F: FnMut(&Path, Instant) -> io::Result<Box<dyn Wire>>,
{
    let pid = std::process::id();
    let mut seen = 0_u64;
    let mut latest = Ask::default();
    let mut enabled = false;
    let mut prior: Option<Status> = None;
    let mut hold_until: Option<Instant> = None;
    let mut gave_up = false;
    let mut keep = Keep::new(timing);

    loop {
        let (closed, rev, ask) = mail.read();
        if rev != seen {
            seen = rev;
            if ask.on && !enabled {
                // What was tried while it was off says nothing about now.
                keep.retry_at = None;
                keep.backoff = timing.retry;
                keep.pending = None;
                prior = None;
            }
            enabled = ask.on;
            if prior.as_ref() != Some(&ask.player.status) {
                if ask.on && ask.player.status == Status::Loading {
                    hold_until = Some(Instant::now() + timing.hold);
                    gave_up = false;
                } else {
                    hold_until = None;
                    gave_up = false;
                }
                prior = Some(ask.player.status.clone());
            }
            if ask.on && ask.player.status == Status::Playing {
                keep.pending = Some(Instant::now() + timing.debounce);
            }
            latest = ask;
        }
        if closed {
            finish(keep.link.take(), keep.shown.as_ref(), pid, timing.allow);
            return;
        }
        let now = Instant::now();

        if !latest.on {
            keep.clear(pid, timing, now);
            mail.wait(seen, None);
            continue;
        }

        match latest.player.status {
            Status::Playing => {
                hold_until = None;
                gave_up = false;
                let Some(activity) = Activity::of(&latest, now, unix_now()) else {
                    keep.clear(pid, timing, now);
                    mail.wait(seen, None);
                    continue;
                };
                if keep.link.is_none() {
                    if let Some(at) = keep.retry_at.filter(|at| *at > now) {
                        mail.wait(seen, Some(at - now));
                        continue;
                    }
                    match connect(discord, &mut open, timing.allow, &mut keep.first) {
                        Ok(link) => {
                            keep.link = Some(link);
                            keep.shown = None;
                            keep.retry_at = None;
                            keep.backoff = timing.retry;
                            keep.checked = Some(Instant::now());
                            // The song did not change while Discord was away: speak now.
                            if keep.pending.is_none() {
                                keep.pending = Some(Instant::now());
                            }
                        }
                        Err(_) => {
                            keep.failed(now, timing);
                        }
                    }
                    continue;
                }
                if keep.shown.as_ref().is_some_and(|old| old.same(&activity)) {
                    keep.pending = None;
                    let due = keep.checked.unwrap_or(now) + timing.health;
                    if now < due {
                        mail.wait(seen, Some(due - now));
                        continue;
                    }
                    let until = now + timing.allow.io;
                    if keep.link.as_mut().is_some_and(|link| link.alive(until)) {
                        keep.checked = Some(Instant::now());
                        continue;
                    }
                    keep.failed(now, timing);
                    continue;
                }
                if keep.pending.is_none() {
                    keep.pending = Some(now + timing.debounce);
                }
                if let Some(due) = keep.pending
                    && now < due
                {
                    mail.wait(seen, Some(due - now));
                    continue;
                }
                if let Some(wait) = keep.pace.wait(now) {
                    mail.wait(seen, Some(wait));
                    continue;
                }
                let at = Instant::now();
                let fresh = Activity::of(&latest, at, unix_now());
                let Some(link) = keep.link.as_mut() else {
                    continue;
                };
                match fresh {
                    Some(fresh) if !keep.shown.as_ref().is_some_and(|old| old.same(&fresh)) => {
                        let answer = link.set(&fresh, pid, at + timing.allow.io);
                        // Without an answer it may have arrived all the same. Counted from now,
                        // it is never forgotten before Discord does.
                        keep.pace.sent(Instant::now());
                        match answer {
                            Ok(()) => {
                                keep.shown = Some(fresh);
                                keep.pending = None;
                                keep.checked = Some(Instant::now());
                            }
                            Err(_) => keep.failed(Instant::now(), timing),
                        }
                    }
                    _ => keep.pending = None,
                }
            }
            Status::Loading => {
                if !gave_up && let Some(until) = hold_until {
                    if now < until {
                        // The song before stays while the next one comes.
                        mail.wait(seen, Some(until - now));
                        continue;
                    }
                    gave_up = true;
                    hold_until = None;
                }
                keep.clear(pid, timing, now);
                mail.wait(seen, None);
            }
            _ => {
                hold_until = None;
                gave_up = false;
                keep.clear(pid, timing, now);
                mail.wait(seen, None);
            }
        }
    }
}

/// Ends the thread: one last clear, when something was shown, and goodbye.
fn finish(link: Option<Link>, shown: Option<&Activity>, pid: u32, allow: Allow) {
    if let Some(mut link) = link {
        let until = Instant::now() + allow.goodbye;
        if shown.is_some() {
            let _ = link.clear(pid, until);
        }
        let _ = link.leave(until);
    }
}

/// Tries every place Discord may be, one after the other from `first` on, until one answers. Where
/// the time does not suffice for all, `first` is the one to go on with.
fn connect<F>(discord: &Discord, open: &mut F, allow: Allow, first: &mut usize) -> io::Result<Link>
where
    F: FnMut(&Path, Instant) -> io::Result<Box<dyn Wire>>,
{
    let until = Instant::now() + allow.connect;
    let mut last = io::Error::new(io::ErrorKind::NotFound, "Discord is not there");
    let places = discord.places.iter().enumerate();
    let (before, after): (Vec<_>, Vec<_>) = places.partition(|(at, _)| at < first);
    for (tried, (at, place)) in after.into_iter().chain(before).enumerate() {
        let now = Instant::now();
        // One that would be given less than its time would be tried in vain, so it is the first of
        // the next round.
        if tried > 0 && now + allow.place > until {
            *first = at;
            return Err(last);
        }
        let place_until = (now + allow.place).min(until);
        match open(place, place_until) {
            Ok(wire) => {
                let mut link = Link::over(wire);
                match link.handshake(&discord.app, place_until) {
                    Ok(()) => return Ok(link),
                    Err(error) => last = error,
                }
            }
            Err(error) => last = error,
        }
    }
    *first = 0;
    Err(last)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::time::Duration;

    use serde_json::Value;
    use sung_model::{Clock, Status, TrackId};
    use sung_testkit::{State, snapshot};

    use super::super::ipc::mock;
    use super::super::ipc::{FRAME, read_frame, write_frame};
    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    fn quick() -> Timing {
        Timing {
            allow: Allow {
                connect: Duration::from_millis(200),
                place: Duration::from_millis(200),
                io: Duration::from_millis(300),
                goodbye: Duration::from_millis(200),
            },
            debounce: Duration::from_millis(20),
            window: Duration::from_millis(200),
            limit: 2,
            hold: Duration::from_millis(120),
            retry: Duration::from_millis(20),
            retry_cap: Duration::from_millis(60),
            health: Duration::from_secs(60),
        }
    }

    fn discord() -> Discord {
        Discord {
            app: "1234".into(),
            places: Arc::from([PathBuf::from("fake")]),
        }
    }

    /// A player on `title`, at `status`.
    fn ask(title: &str, status: Status) -> Ask {
        let now = snapshot(State::Playing);
        let mut player = (*now.player).clone();
        let mut track = (*player.track.clone().expect("a song")).clone();
        track.id = TrackId(format!("youtube:{title}").into());
        track.title = title.into();
        track.duration = Some(Duration::from_secs(200));
        player.track = Some(Arc::new(track));
        let rate = if status == Status::Playing { 1.0 } else { 0.0 };
        player.status = status;
        player.clock = Clock {
            at: Duration::from_secs(10),
            taken: Instant::now(),
            rate,
        };
        Ask {
            on: true,
            player: Arc::new(player),
            speed: 100,
        }
    }

    /// What the other side of the connection saw, and the answers it gave.
    fn peer(mut wire: Box<dyn Wire>, seen: &Sender<(u32, Value)>) {
        let until = || Instant::now() + WAIT;
        while let Ok((opcode, body)) = read_frame(wire.as_mut(), until()) {
            let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let _ = seen.send((opcode, value.clone()));
            match opcode {
                0 => {
                    let ready = br#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#;
                    let _ = write_frame(wire.as_mut(), FRAME, ready, until());
                }
                FRAME if value.get("cmd").and_then(Value::as_str) == Some("SET_ACTIVITY") => {
                    if let Some(nonce) = value.get("nonce").and_then(Value::as_str) {
                        let answer =
                            serde_json::json!({"cmd": "SET_ACTIVITY", "nonce": nonce, "data": {}});
                        let answer = answer.to_string();
                        let _ = write_frame(wire.as_mut(), FRAME, answer.as_bytes(), until());
                    }
                }
                _ => {}
            }
        }
    }

    fn next(seen: &Receiver<(u32, Value)>, what: &str) -> (u32, Value) {
        let (opcode, value) = seen.recv_timeout(WAIT).unwrap_or_else(|_| panic!("{what}"));
        (opcode, value)
    }

    fn until_activity(seen: &Receiver<(u32, Value)>, cmd: &str) -> Value {
        loop {
            let (opcode, value) = next(seen, cmd);
            if opcode == FRAME && value.get("cmd").and_then(Value::as_str) == Some(cmd) {
                return value;
            }
        }
    }

    #[test]
    fn a_song_is_shown_then_cleared_when_it_pauses() {
        let (client, server) = mock::pair();
        let (tell, seen) = channel();
        let watcher = std::thread::spawn(move || peer(server, &tell));
        let mail = Arc::new(Mailbox::default());
        let mine = Arc::clone(&mail);
        let worker = std::thread::spawn(move || {
            let mut one = Some(client);
            let discord = discord();
            run(&discord, &mine, quick(), move |_, _| {
                one.take()
                    .ok_or_else(|| io::Error::other("there is no Discord any more"))
            });
        });
        mail.put(ask("A Long Song", Status::Playing));
        let (opcode, hello) = next(&seen, "the handshake");
        assert_eq!(opcode, 0);
        assert_eq!(hello["v"], 1);
        assert_eq!(hello["client_id"], "1234");
        let shown = until_activity(&seen, "SET_ACTIVITY");
        let activity = &shown["args"]["activity"];
        assert_eq!(activity["type"], 2);
        assert_eq!(activity["status_display_type"], 2);
        assert_eq!(activity["details"], "A Long Song");
        assert_eq!(
            activity["timestamps"]["end"],
            activity["timestamps"]["start"].as_u64().unwrap() + 200
        );
        assert_eq!(shown["args"]["pid"], std::process::id());
        mail.put(ask("A Long Song", Status::Paused));
        let cleared = until_activity(&seen, "SET_ACTIVITY");
        assert!(cleared["args"]["activity"].is_null(), "{cleared}");
        mail.close();
        worker.join().unwrap();
        watcher.join().unwrap();
    }

    #[test]
    fn a_run_of_changes_is_one_update_and_pause_waits_for_no_debounce() {
        let (client, server) = mock::pair();
        let (tell, seen) = channel();
        let watcher = std::thread::spawn(move || peer(server, &tell));
        let mail = Arc::new(Mailbox::default());
        let mine = Arc::clone(&mail);
        let worker = std::thread::spawn(move || {
            let mut one = Some(client);
            let discord = discord();
            run(&discord, &mine, quick(), move |_, _| {
                one.take()
                    .ok_or_else(|| io::Error::other("there is no Discord any more"))
            });
        });
        mail.put(ask("First", Status::Playing));
        // Before the short wait is over, two more songs.
        mail.put(ask("Second", Status::Playing));
        mail.put(ask("Third", Status::Playing));
        let shown = until_activity(&seen, "SET_ACTIVITY");
        assert_eq!(shown["args"]["activity"]["details"], "Third", "{shown}");
        mail.close();
        worker.join().unwrap();
        watcher.join().unwrap();
    }

    #[test]
    fn the_song_before_stays_while_the_next_loads_then_goes() {
        let (client, server) = mock::pair();
        let (tell, seen) = channel();
        let watcher = std::thread::spawn(move || peer(server, &tell));
        let mail = Arc::new(Mailbox::default());
        let mine = Arc::clone(&mail);
        let worker = std::thread::spawn(move || {
            let mut one = Some(client);
            let discord = discord();
            run(&discord, &mine, quick(), move |_, _| {
                one.take()
                    .ok_or_else(|| io::Error::other("there is no Discord any more"))
            });
        });
        mail.put(ask("First", Status::Playing));
        let shown = until_activity(&seen, "SET_ACTIVITY");
        assert_eq!(shown["args"]["activity"]["details"], "First");
        mail.put(ask("Second", Status::Loading));
        // Nothing is said about the second while it loads; after a while the first goes too.
        let cleared = until_activity(&seen, "SET_ACTIVITY");
        assert!(cleared["args"]["activity"].is_null(), "{cleared}");
        mail.close();
        worker.join().unwrap();
        watcher.join().unwrap();
    }

    #[test]
    fn a_connection_lost_between_songs_is_found_again() {
        let (first_client, mut first_server) = mock::pair();
        let (second_client, second_server) = mock::pair();
        let (tell, seen) = channel();
        let first_tell = tell.clone();
        let first = std::thread::spawn(move || {
            let until = || Instant::now() + WAIT;
            let _ = read_frame(first_server.as_mut(), until()).unwrap();
            let ready = br#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#;
            write_frame(first_server.as_mut(), FRAME, ready, until()).unwrap();
            let (opcode, body) = read_frame(first_server.as_mut(), until()).unwrap();
            let value: Value = serde_json::from_slice(&body).unwrap();
            let _ = first_tell.send((opcode, value.clone()));
            if let Some(nonce) = value.get("nonce").and_then(Value::as_str) {
                let answer = serde_json::json!({"cmd": "SET_ACTIVITY", "nonce": nonce, "data": {}})
                    .to_string();
                write_frame(first_server.as_mut(), FRAME, answer.as_bytes(), until()).unwrap();
            }
            // Dropping this end closes the connection while the song stays the same.
        });
        let second = std::thread::spawn(move || peer(second_server, &tell));
        let mail = Arc::new(Mailbox::default());
        let mine = Arc::clone(&mail);
        let timing = Timing {
            health: Duration::from_millis(30),
            ..quick()
        };
        let worker = std::thread::spawn(move || {
            let mut wires = vec![first_client, second_client];
            let discord = discord();
            run(&discord, &mine, timing, move |_, _| Ok(wires.remove(0)));
        });
        mail.put(ask("Still Here", Status::Playing));
        let first_shown = until_activity(&seen, "SET_ACTIVITY");
        assert_eq!(first_shown["args"]["activity"]["details"], "Still Here");
        // With no change in what plays, the closed socket is noticed and the song shown again.
        let again = until_activity(&seen, "SET_ACTIVITY");
        assert_eq!(again["args"]["activity"]["details"], "Still Here");
        mail.close();
        worker.join().unwrap();
        first.join().unwrap();
        second.join().unwrap();
    }

    #[test]
    fn places_that_never_answer_do_not_hide_the_one_that_does() {
        let allow = Allow {
            connect: Duration::from_millis(500),
            place: Duration::from_millis(200),
            ..quick().allow
        };
        let names = ["mute 1", "mute 2", "mute 3", "mute 4", "mute 5", "good"];
        let discord = Discord {
            app: "1234".into(),
            places: names.iter().map(PathBuf::from).collect(),
        };
        let (tell, _seen) = channel();
        let mut kept = Vec::new();
        let mut open = |place: &Path, _: Instant| {
            let (client, server) = mock::pair();
            if place == Path::new("good") {
                let tell = tell.clone();
                std::thread::spawn(move || peer(server, &tell));
            } else {
                kept.push(server);
            }
            Ok(client)
        };
        let mut first = 0;
        // However slow the computer is, each round is done with one of them at least.
        let mut rounds = names.iter();
        let found = rounds.any(|_| connect(&discord, &mut open, allow, &mut first).is_ok());
        assert!(found, "the next would begin with {first}");
    }

    #[test]
    fn a_discord_that_comes_later_is_tried_again() {
        let (client, server) = mock::pair();
        let (tell, seen) = channel();
        let watcher = std::thread::spawn(move || peer(server, &tell));
        let mail = Arc::new(Mailbox::default());
        let mine = Arc::clone(&mail);
        let worker = std::thread::spawn(move || {
            let mut one = Some(client);
            let mut tries = 0;
            let discord = discord();
            run(&discord, &mine, quick(), move |_, _| {
                tries += 1;
                if tries == 1 {
                    return Err(io::Error::new(io::ErrorKind::NotFound, "not yet"));
                }
                one.take()
                    .ok_or_else(|| io::Error::other("there is no Discord any more"))
            });
        });
        mail.put(ask("When It Comes", Status::Playing));
        let shown = until_activity(&seen, "SET_ACTIVITY");
        assert_eq!(shown["args"]["activity"]["details"], "When It Comes");
        mail.close();
        worker.join().unwrap();
        watcher.join().unwrap();
    }
}
