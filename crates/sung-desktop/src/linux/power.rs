//! The computer's sleep and its battery. While music plays the computer can be kept from going to
//! sleep by itself, and whoever wants to save power is told when it runs on its battery.
//!
//! Nothing here looks again and again: the first is held and let go of, and the second is said by
//! the system when it changes.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use sung_language::{mark, tr};
use zbus::{
    Address, Connection, MessageStream, OwnedFd, OwnedObjectPath, OwnedVariant, Variant, block_on,
    connection,
};

use super::mpris::{ANSWER, join};
use super::remote::next;
use super::sandbox;
use crate::identity::Identity;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
/// What the portal is to hold back: only sleep, and not that the screen goes dark.
const SUSPEND: u32 = 4;
const LOGIN: &str = "org.freedesktop.login1";
const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// The bus of the system, or the one at `address`.
fn system(address: Option<&str>) -> connection::Builder<'_> {
    match address {
        Some(address) => connection::Builder::address(address),
        None => sandbox::way(Address::system()).unwrap_or_else(connection::Builder::system),
    }
}

/// Keeps the computer awake while somebody wants that. The screen may still go dark.
///
/// Both the desktop and the system are asked, because some desktops listen to one of them only.
/// Where neither is there nothing holds the computer, and nothing else is different.
#[derive(Debug, Default)]
pub(crate) struct Awake {
    is_wanted: bool,
    /// The system lets go when this is closed.
    /// <https://systemd.io/INHIBITOR_LOCKS/>
    lock: Option<OwnedFd>,
    /// From the first wish on.
    desk: Option<Desk>,
}

impl Awake {
    /// Asks for it or lets go of it, if that is something new. The two places are found on the
    /// buses at `address`, or on the usual ones.
    pub(crate) fn want(&mut self, wanted: bool, who: Identity, address: Option<&str>) {
        if wanted == self.is_wanted {
            return;
        }
        self.is_wanted = wanted;
        self.lock = wanted.then(|| block_on(lock(who, address)).ok()).flatten();
        if self.desk.is_none() {
            self.desk = Desk::join(address).ok();
        }
        if let Some(desk) = &self.desk {
            desk.want(wanted);
        }
    }
}

/// In English. It is shown in the language of the person.
const REASON: &str = mark!("Music is playing");

async fn lock(who: Identity, address: Option<&str>) -> zbus::Result<OwnedFd> {
    let bus = system(address).method_timeout(ANSWER).build().await?;
    let answer = bus
        .call_method(
            Some(LOGIN),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &("idle", who.name, tr(REASON), "block"),
        )
        .await?;
    answer.body().deserialize()
}

/// Asks the desktop, on a thread of its own that waits for an answer as long as it takes. One that
/// was given up would be a computer that never sleeps: the desktop holds it all the same, and
/// nobody knows any more what to let go of.
#[derive(Debug)]
struct Desk {
    connection: Connection,
    /// Taken away to end the thread.
    wishes: Option<Sender<bool>>,
    thread: Option<JoinHandle<()>>,
}

impl Desk {
    fn join(address: Option<&str>) -> zbus::Result<Self> {
        let connection = block_on(join(address).build())?;
        let bus = connection.clone();
        let (wishes, told) = channel();
        let thread = std::thread::Builder::new()
            .name("awake".into())
            .spawn(move || block_on(hold(&bus, &told)))
            .map_err(|error| zbus::Error::InputOutput(Arc::new(error)))?;
        Ok(Self {
            connection,
            wishes: Some(wishes),
            thread: Some(thread),
        })
    }

    fn want(&self, wanted: bool) {
        if let Some(wishes) = &self.wishes {
            let _ = wishes.send(wanted);
        }
    }
}

impl Drop for Desk {
    /// The desktop lets go of what was asked by somebody who has left the bus.
    fn drop(&mut self) {
        self.wishes = None;
        let _ = block_on(self.connection.clone().close());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Goes by the last wish. What came while an answer was awaited is looked at after it.
/// <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Inhibit.html>
async fn hold(bus: &Connection, wishes: &Receiver<bool>) {
    let mut held: Option<OwnedObjectPath> = None;
    while let Ok(first) = wishes.recv() {
        let is_wanted = wishes.try_iter().last().unwrap_or(first);
        if !is_wanted && let Some(request) = held.take() {
            let interface = Some("org.freedesktop.portal.Request");
            // One that is not there any more holds nothing either.
            let _ = bus
                .call_method(Some(PORTAL), &request, interface, "Close", &())
                .await;
        } else if is_wanted && held.is_none() {
            let options = HashMap::from([("reason", Variant::from(tr(REASON)))]);
            let asked = bus
                .call_method(
                    Some(PORTAL),
                    PORTAL_PATH,
                    Some("org.freedesktop.portal.Inhibit"),
                    "Inhibit",
                    &("", SUSPEND, options),
                )
                .await;
            held = asked.and_then(|answer| answer.body().deserialize()).ok();
        }
    }
}

/// Tells whether the computer runs on its battery, at once and whenever that changes. Dropping it
/// ends that and joins its thread.
/// <https://upower.freedesktop.org/docs/UPower.html>
pub(crate) struct Battery {
    connection: Connection,
    thread: Option<JoinHandle<()>>,
}

impl Battery {
    /// Fails where nobody knows, and then it is as if there were none.
    pub(crate) fn watch(
        address: Option<&str>,
        tell: Arc<dyn Fn(bool) + Send + Sync>,
    ) -> zbus::Result<Self> {
        let (connection, stream) = block_on(async {
            let bus = system(address).method_timeout(ANSWER).build().await?;
            let rule = format!(
                "type='signal',sender='{UPOWER}',path='{UPOWER_PATH}',\
                 interface='{PROPERTIES}',member='PropertiesChanged'"
            );
            let daemon = "org.freedesktop.DBus";
            // Before it is asked, so that no change falls between the two.
            bus.call_method(
                Some(daemon),
                "/org/freedesktop/DBus",
                Some(daemon),
                "AddMatch",
                &(rule,),
            )
            .await?;
            let stream = MessageStream::from(&bus);
            Ok::<_, zbus::Error>((bus, stream))
        })?;
        let bus = connection.clone();
        let thread = std::thread::Builder::new()
            .name("battery".into())
            .spawn(move || block_on(follow(&bus, stream, &*tell)))
            .map_err(|error| zbus::Error::InputOutput(Arc::new(error)))?;
        Ok(Self {
            connection,
            thread: Some(thread),
        })
    }
}

impl Drop for Battery {
    fn drop(&mut self) {
        let _ = block_on(self.connection.clone().close());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Ends with the connection.
async fn follow(bus: &Connection, mut stream: MessageStream, tell: &(dyn Fn(bool) + Send + Sync)) {
    let answer = bus
        .call_method(
            Some(UPOWER),
            UPOWER_PATH,
            Some(PROPERTIES),
            "Get",
            &(UPOWER, "OnBattery"),
        )
        .await;
    let is = |value: &OwnedVariant| bool::try_from(value).ok();
    let now = answer.and_then(|answer| answer.body().deserialize::<OwnedVariant>());
    // Without an answer there is no battery to spare.
    tell(now.ok().as_ref().and_then(is).unwrap_or(false));
    while let Some(Ok(message)) = next(&mut stream).await {
        type Changed = (String, HashMap<String, OwnedVariant>, Vec<String>);
        let Ok((of, changed, _)) = message.body().deserialize::<Changed>() else {
            continue;
        };
        if of == UPOWER
            && let Some(on) = changed.get("OnBattery").and_then(is)
        {
            tell(on);
        }
    }
}
