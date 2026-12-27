//! The connection to the bus and the thread that tells it what changed.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use parking_lot::RwLock;
use sung_model::{Art, Command};
use zbus::object_server::InterfaceRef;
use zbus::{Connection, block_on, connection};

use crate::board::{Board, Shown};
use crate::notices::Notices;
use crate::order;
use crate::power::{Awake, Battery};
use crate::remote::{self, Remote};
use crate::service::{Application, Player};
use crate::tray::{Hands, Tray, Wish};
use crate::view::{View, file_address, micros};

pub(crate) const PATH: &str = "/org/mpris/MediaPlayer2";
pub(crate) const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// How long a program that shows notifications may take to answer. Meanwhile the player's controls
/// are not told anything new.
pub(crate) const ANSWER: Duration = Duration::from_secs(2);

/// Finds the file of a cover, which may take a while.
type FindArt = Box<dyn Fn(&Art) -> Option<PathBuf> + Send>;

/// How the player introduces itself.
#[derive(Clone, Copy, Debug)]
pub struct Identity {
    /// The last part of the bus name, `org.mpris.MediaPlayer2.<this>`.
    pub bus_name: &'static str,
    /// The name people see.
    pub name: &'static str,
    /// The name of the `.desktop` file without its ending, which gives the shell the icon.
    pub desktop_entry: &'static str,
}

impl Identity {
    /// The whole name on the bus.
    pub(crate) fn address(self) -> String {
        format!("org.mpris.MediaPlayer2.{}", self.bus_name)
    }
}

/// The session bus, or the one at `address`.
pub(crate) fn join(address: Option<&str>) -> connection::Builder<'_> {
    match address {
        Some(address) => connection::Builder::address(address),
        None => connection::Builder::session(),
    }
}

/// Sung on the session bus, following <https://specifications.freedesktop.org/mpris-spec/latest/>.
/// Dropping it leaves the bus and joins its thread.
#[derive(Debug)]
pub struct Mpris {
    board: Board,
    thread: Option<JoinHandle<()>>,
}

impl Mpris {
    /// Joins the session bus, or the bus at `address`.
    ///
    /// What is written on `board` is told from now on, and what was written last before. `send`
    /// gets what the shell asks for and `wish` what the sign in the tray asks of the window, on a
    /// thread of the bus. `art` finds the file of a cover and may block. Fails when there is no bus
    /// or the name is taken.
    pub fn start(
        identity: Identity,
        address: Option<&str>,
        board: Board,
        send: impl Fn(Command) + Send + Sync + 'static,
        wish: impl Fn(Wish) + Send + Sync + 'static,
        art: impl Fn(&Art) -> Option<PathBuf> + Send + 'static,
    ) -> zbus::Result<Self> {
        let view = Arc::new(RwLock::new(View::default()));
        let send: Arc<dyn Fn(Command) + Send + Sync> = Arc::new(send);
        let player = Player {
            view: Arc::clone(&view),
            send: Arc::clone(&send),
        };
        let remote = Remote {
            view: Arc::clone(&view),
            send: Arc::clone(&send),
            followed: AtomicBool::new(false),
        };
        let (connection, player, remote) = block_on(async {
            let connection = join(address)
                .name(identity.address())
                .serve_at(PATH, Application(identity))
                .serve_at(PATH, player)
                .serve_at(remote::PATH, remote)
                .method_timeout(ANSWER)
                .build()
                .await?;
            let objects = connection.object_server();
            let player = objects.interface(PATH).await?;
            let remote = objects.interface(remote::PATH).await?;
            Ok::<_, zbus::Error>((connection, player, remote))
        })?;
        let mut teller = Teller {
            connection,
            address: address.map(str::to_owned),
            identity,
            player,
            remote,
            send,
            wish: Arc::new(wish),
            tray: None,
            awake: Awake::default(),
            battery: None,
            view,
            art: Box::new(art),
            notices: Notices::default(),
        };
        let source = board.clone();
        let thread = std::thread::Builder::new()
            .name("mpris".into())
            .spawn(move || teller.run(&source))
            .map_err(|error| zbus::Error::InputOutput(Arc::new(error)))?;
        Ok(Self {
            board,
            thread: Some(thread),
        })
    }
}

impl Drop for Mpris {
    fn drop(&mut self) {
        self.board.close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Teller {
    /// Dropping the last handle leaves the bus.
    connection: Connection,
    /// Of the bus, unless it is the session's.
    address: Option<String>,
    identity: Identity,
    player: InterfaceRef<Player>,
    remote: InterfaceRef<Remote>,
    send: Arc<dyn Fn(Command) + Send + Sync>,
    wish: Arc<dyn Fn(Wish) + Send + Sync>,
    /// The sign in the tray, while there is to be one.
    tray: Option<Tray>,
    awake: Awake,
    /// Hears of the battery, while somebody wants to know.
    battery: Option<Battery>,
    view: Arc<RwLock<View>>,
    art: FindArt,
    notices: Notices,
}

impl Teller {
    fn run(&mut self, board: &Board) {
        while let Some(snapshot) = board.take() {
            let art = |snapshot: &Shown| snapshot.player.track.as_ref()?.art.clone();
            let (old, old_address) = {
                let view = self.view.read();
                (art(&view.snapshot), view.art.clone())
            };
            let new = art(&snapshot);
            let known = if new == old { old_address } else { None };
            // The title should not wait for the picture, so it goes out first.
            let missing = new.filter(|_| known.is_none());
            self.show(&View {
                snapshot: snapshot.clone(),
                art: known,
            });
            if let Some(path) = missing.and_then(|art| (self.art)(&art)) {
                self.show(&View {
                    snapshot,
                    art: Some(file_address(&path)),
                });
            }
            self.sign();
            self.power();
            // After the picture, because it is shown with it.
            let now = self.view.read().clone();
            block_on(self.notices.look(&self.connection, self.identity, &now));
        }
    }

    /// Puts the sign in the tray or takes it away, and has it say what plays.
    fn sign(&mut self) {
        let wanted = self.view.read().snapshot.tray;
        match &mut self.tray {
            Some(tray) if wanted => tray.look(),
            Some(_) => self.tray = None,
            None if wanted => {
                let hands = Hands {
                    view: Arc::clone(&self.view),
                    send: Arc::clone(&self.send),
                    wish: Arc::clone(&self.wish),
                };
                // Without one, a second start still brings the window back.
                self.tray = Tray::start(self.identity, self.address.as_deref(), hands).ok();
            }
            None => {}
        }
    }

    /// Keeps the computer awake or lets it sleep, and listens for the battery or no longer.
    fn power(&mut self) {
        let (awake, saves) = {
            let now = &self.view.read().snapshot;
            (now.awake, now.saves)
        };
        let address = self.address.as_deref();
        self.awake.want(awake, self.identity, address);
        if !saves {
            self.battery = None;
        } else if self.battery.is_none() {
            let send = Arc::clone(&self.send);
            let tell = Arc::new(move |on| send(Command::OnBattery(on)));
            self.battery = Battery::watch(address, tell).ok();
        }
    }

    /// Replaces the view and announces the properties that differ. An error here means the bus
    /// went away, and with it whoever listened.
    fn show(&self, now: &View) {
        let before = std::mem::replace(&mut *self.view.write(), now.clone());
        let _: zbus::Result<()> = block_on(async {
            let emitter = self.player.signal_emitter();
            let player = self.player.get().await;
            if now.has_track() != before.has_track() {
                player.can_go_next_changed(emitter).await?;
                player.can_go_previous_changed(emitter).await?;
                player.can_pause_changed(emitter).await?;
            }
            if now.snapshot.playable != before.snapshot.playable {
                player.can_play_changed(emitter).await?;
            }
            if now.can_seek() != before.can_seek() {
                player.can_seek_changed(emitter).await?;
            }
            if !now.same_metadata(&before) {
                player.metadata_changed(emitter).await?;
            }
            if now.status() != before.status() {
                player.playback_status_changed(emitter).await?;
            }
            if now.repeat() != before.repeat() {
                player.loop_status_changed(emitter).await?;
            }
            let (new, old) = (&now.snapshot.player, &before.snapshot.player);
            if new.shuffle != old.shuffle {
                player.shuffle_changed(emitter).await?;
            }
            if (new.volume, new.muted) != (old.volume, old.muted) {
                player.volume_changed(emitter).await?;
            }
            if now.snapshot.speed != before.snapshot.speed {
                player.rate_changed(emitter).await?;
            }
            if now.jumped_from(&before) {
                let position = now.position(now.snapshot.player.clock.taken);
                Player::seeked(emitter, micros(position)).await?;
            }
            if self.remote.get().await.followed.load(Ordering::Relaxed)
                && order::differ(now, &before)
            {
                Remote::changed(self.remote.signal_emitter(), &order::line(now)).await?;
            }
            Ok(())
        });
    }
}
