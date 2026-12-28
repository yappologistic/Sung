//! Steering and following the player from bars and scripts, beyond what MPRIS has words for: an
//! interface of its own beside it, on the bus of the person who is logged in, which nobody else
//! can reach.

use std::io::Write;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::RwLock;
use sung_model::{Command, Repeat};
use zbus::export::futures_core::Stream;
use zbus::names::MemberName;
use zbus::object_server::SignalEmitter;
use zbus::{MessageStream, block_on, interface};

use super::mpris::{ANSWER, join, name_of};
use crate::identity::Identity;
use crate::order::{self, CLOSED, Order, Step, Switch};
use crate::view::View;

/// Where it is, and what it is called.
pub(crate) const PATH: &str = "/io/github/yappologistic/SungNext";
const NAME: &str = "io.github.yappologistic.SungNext";

/// The object on the bus.
pub(crate) struct Remote {
    pub(crate) view: Arc<RwLock<View>>,
    pub(crate) send: Arc<dyn Fn(Command) + Send + Sync>,
    /// Whether anybody has asked to be told of changes. Until then nothing is written for them.
    pub(crate) followed: AtomicBool,
}

impl Remote {
    fn give(&self, order: Order) {
        order.give(&self.view, &*self.send);
    }
}

/// The word for it on the bus.
fn word(switch: Switch) -> &'static str {
    match switch {
        Switch::On => "on",
        Switch::Off => "off",
        Switch::Turn => "turn",
    }
}

fn switch(name: &str) -> zbus::fdo::Result<Switch> {
    [Switch::On, Switch::Off, Switch::Turn]
        .into_iter()
        .find(|one| word(*one) == name)
        .ok_or_else(|| wrong(name))
}

fn repeat(name: &str) -> zbus::fdo::Result<Option<Repeat>> {
    [
        None,
        Some(Repeat::Off),
        Some(Repeat::All),
        Some(Repeat::One),
    ]
    .into_iter()
    .find(|one| order::repeat_word(*one) == name)
    .ok_or_else(|| wrong(name))
}

fn wrong(what: &str) -> zbus::fdo::Error {
    zbus::fdo::Error::InvalidArgs(what.chars().take(100).collect())
}

fn step(value: f64, relative: bool) -> zbus::fdo::Result<Step> {
    if !value.is_finite() {
        return Err(wrong("no number"));
    }
    Ok(if relative {
        Step::By(value)
    } else {
        Step::To(value)
    })
}

#[interface(name = "io.github.yappologistic.SungNext")]
impl Remote {
    /// What plays, as one line of JSON.
    fn status(&self) -> String {
        order::line(&self.view.read())
    }

    /// The same, and `Changed` from now on whenever something of it is another.
    fn follow(&self) -> String {
        self.followed.store(true, Ordering::Relaxed);
        order::line(&self.view.read())
    }

    fn volume(&self, percent: f64, relative: bool) -> zbus::fdo::Result<()> {
        self.give(Order::Volume(step(percent, relative)?));
        Ok(())
    }

    fn seek(&self, seconds: f64, relative: bool) -> zbus::fdo::Result<()> {
        self.give(Order::Seek(step(seconds, relative)?));
        Ok(())
    }

    fn like(&self, to: &str) -> zbus::fdo::Result<()> {
        self.give(Order::Like(switch(to)?));
        Ok(())
    }

    fn shuffle(&self, to: &str) -> zbus::fdo::Result<()> {
        self.give(Order::Shuffle(switch(to)?));
        Ok(())
    }

    fn repeat(&self, to: &str) -> zbus::fdo::Result<()> {
        self.give(Order::Repeat(repeat(to)?));
        Ok(())
    }

    fn play(&self, words: &str) {
        self.give(Order::Play(words.to_owned()));
    }

    fn queue(&self, words: &str) {
        self.give(Order::Queue(words.to_owned()));
    }

    #[zbus(signal)]
    pub(crate) async fn changed(emitter: &SignalEmitter<'_>, line: &str) -> zbus::Result<()>;
}

/// Has the player of this name on the session bus, or on the bus at `address`, do something.
/// Returns whether there was one that answered.
pub fn pass_on(identity: Identity, address: Option<&str>, order: &Order) -> bool {
    let done: zbus::Result<()> = block_on(async {
        let bus = join(address).method_timeout(ANSWER).build().await?;
        let name = name_of(identity);
        // What MPRIS has words for is asked with those, so that an older player understands it.
        macro_rules! ask {
            ($path:expr, $interface:expr, $method:expr, $body:expr) => {
                bus.call_method(Some(name.as_str()), $path, Some($interface), $method, $body)
                    .await?
            };
        }
        let (mpris, player) = (super::mpris::PATH, super::mpris::PLAYER);
        let split = |step: Step| match step {
            Step::To(value) => (value, false),
            Step::By(value) => (value, true),
        };
        match order {
            Order::Toggle => ask!(mpris, player, "PlayPause", &()),
            Order::Resume => ask!(mpris, player, "Play", &()),
            Order::Next => ask!(mpris, player, "Next", &()),
            Order::Previous => ask!(mpris, player, "Previous", &()),
            Order::Volume(step) => ask!(PATH, NAME, "Volume", &split(*step)),
            Order::Seek(step) => ask!(PATH, NAME, "Seek", &split(*step)),
            Order::Like(to) => ask!(PATH, NAME, "Like", &(word(*to),)),
            Order::Shuffle(to) => ask!(PATH, NAME, "Shuffle", &(word(*to),)),
            Order::Repeat(to) => ask!(PATH, NAME, "Repeat", &(order::repeat_word(*to),)),
            Order::Play(words) => ask!(PATH, NAME, "Play", &(words,)),
            Order::Queue(words) => ask!(PATH, NAME, "Queue", &(words,)),
        };
        Ok(())
    });
    done.is_ok()
}

/// One line of JSON about what plays there.
pub fn status(identity: Identity, address: Option<&str>) -> String {
    let told: zbus::Result<String> = block_on(async {
        let bus = join(address).method_timeout(ANSWER).build().await?;
        let name = name_of(identity);
        let answer = bus
            .call_method(Some(name.as_str()), PATH, Some(NAME), "Status", &())
            .await?;
        answer.body().deserialize()
    });
    told.unwrap_or_else(|_| CLOSED.to_owned())
}

/// Writes such a line to `out` now and at every change, and goes on when the player ends and
/// begins again. Returns when nobody reads `out` any more or the bus is gone.
pub fn follow(
    identity: Identity,
    address: Option<&str>,
    out: &mut impl Write,
) -> std::io::Result<()> {
    let gone = |error: zbus::Error| std::io::Error::other(error.to_string());
    let name = name_of(identity);
    let mut say = order::each_once(out);
    block_on(async {
        let bus = join(address)
            .method_timeout(ANSWER)
            .build()
            .await
            .map_err(gone)?;
        // Only from that one: another player with other songs may be on the same bus.
        let lines = format!(
            "type='signal',sender='{name}',path='{PATH}',interface='{NAME}',member='Changed'"
        );
        let owners = format!(
            "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{name}'"
        );
        let daemon = "org.freedesktop.DBus";
        // Listened for before it is asked, so that no change falls between the two.
        for rule in [&lines, &owners] {
            bus.call_method(
                Some(daemon),
                "/org/freedesktop/DBus",
                Some(daemon),
                "AddMatch",
                &(rule,),
            )
            .await
            .map_err(gone)?;
        }
        let mut heard = MessageStream::from(&bus);
        let ask = async || -> String {
            let answer = bus
                .call_method(Some(name.as_str()), PATH, Some(NAME), "Follow", &())
                .await;
            let line = answer.and_then(|answer| answer.body().deserialize::<String>());
            line.unwrap_or_else(|_| CLOSED.to_owned())
        };
        say(&ask().await)?;
        while let Some(message) = next(&mut heard).await {
            let Ok(message) = message else {
                continue;
            };
            let header = message.header();
            match header.member().map(MemberName::as_str) {
                Some("Changed") => {
                    if let Ok(line) = message.body().deserialize::<String>() {
                        say(&line)?;
                    }
                }
                Some("NameOwnerChanged") => {
                    let owners = message.body().deserialize::<(String, String, String)>();
                    if owners.is_ok_and(|(_, _, new)| new.is_empty()) {
                        say(CLOSED)?;
                    } else {
                        say(&ask().await)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })
}

/// The next message. `None` once the connection is gone.
pub(crate) async fn next(stream: &mut MessageStream) -> Option<zbus::Result<zbus::Message>> {
    std::future::poll_fn(|context| Stream::poll_next(Pin::new(&mut *stream), context)).await
}
