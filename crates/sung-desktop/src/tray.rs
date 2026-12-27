//! The sign in the tray, where a desktop has one:
//! <https://www.freedesktop.org/wiki/Specifications/StatusNotifierItem/> and the menu that goes
//! with it, `com.canonical.dbusmenu`. It is on a connection of its own, because a tray takes a
//! sign away when the connection it came over is gone and has no other word for that.

#![expect(
    clippy::unused_self,
    clippy::needless_pass_by_value,
    clippy::used_underscore_binding,
    reason = "the bus sets the shape of a method, whether or not its body needs every part"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::thread::JoinHandle;

use parking_lot::RwLock;
use sung_model::Command;
use zbus::object_server::{InterfaceRef, SignalEmitter};
use zbus::{Connection, MessageStream, ObjectPath, Str, Structure, Variant, block_on, interface};

use crate::mpris::{ANSWER, Identity, join};
use crate::order::{Order, Step};
use crate::remote::next;
use crate::view::View;

const ITEM: &str = "/StatusNotifierItem";
const MENU: &str = "/MenuBar";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
/// How far a notch of the wheel moves the volume, in percent. A notch is 120.
const NOTCH: f64 = 5.0;
/// The longest line in it, in letters.
const LETTERS: usize = 60;

/// Something about the window that is asked for outside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Show it, with the token that lets it come to the front, if the desktop gave one.
    Open(Option<String>),
    /// End the application.
    Quit,
}

/// What the sign and its menu do.
pub(crate) struct Hands {
    pub(crate) view: Arc<RwLock<View>>,
    pub(crate) send: Arc<dyn Fn(Command) + Send + Sync>,
    pub(crate) wish: Arc<dyn Fn(Wish) + Send + Sync>,
}

impl Hands {
    fn give(&self, order: Order) {
        let command = order.command(&self.view.read());
        if let Some(command) = command {
            (self.send)(command);
        }
    }

    /// The song, in one line.
    fn song(&self) -> Option<String> {
        let view = self.view.read();
        let track = view.snapshot.player.track.as_ref()?;
        let artist = track.artist_line();
        let line = if artist.is_empty() {
            track.title.to_string()
        } else {
            format!("{} · {artist}", track.title)
        };
        Some(if line.chars().count() > LETTERS {
            line.chars().take(LETTERS - 1).chain(['…']).collect()
        } else {
            line
        })
    }

    fn plays(&self) -> bool {
        self.view.read().status() == "Playing"
    }

    /// What its menu goes by: the song, whether it plays, and whether there is anything to play.
    fn said(&self) -> (Option<String>, bool, bool) {
        let playable = self.view.read().snapshot.playable;
        (self.song(), self.plays(), playable)
    }
}

/// The sign itself.
struct Item {
    who: Identity,
    hands: Arc<Hands>,
    /// What lets the window come to the front, given just before a press.
    token: Option<String>,
}

type Pixmap = Vec<(i32, i32, Vec<u8>)>;

#[interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property(emits_changed_signal = "const"))]
    fn category(&self) -> &'static str {
        "ApplicationStatus"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn id(&self) -> &str {
        self.who.desktop_entry
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn title(&self) -> &str {
        self.who.name
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn status(&self) -> &'static str {
        "Active"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn icon_name(&self) -> &str {
        self.who.desktop_entry
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn icon_pixmap(&self) -> Pixmap {
        Vec::new()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn overlay_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn attention_icon_name(&self) -> &'static str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Pixmap, String, String) {
        let song = self.hands.song().unwrap_or_default();
        (String::new(), Vec::new(), self.who.name.to_owned(), song)
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn menu(&self) -> ObjectPath<'static> {
        ObjectPath::from_static_str_unchecked(MENU)
    }

    fn provide_xdg_activation_token(&mut self, token: String) {
        // One is a few dozen letters.
        self.token = Some(token).filter(|token| token.len() <= 256);
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        (self.hands.wish)(Wish::Open(self.token.take()));
    }

    /// The middle button.
    fn secondary_activate(&self, _x: i32, _y: i32) {
        self.hands.give(Order::Toggle);
    }

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn scroll(&self, delta: i32, orientation: &str) {
        if orientation.eq_ignore_ascii_case("vertical") {
            let notches = f64::from(delta.clamp(-1200, 1200)) / 120.0;
            self.hands.give(Order::Volume(Step::By(notches * NOTCH)));
        }
    }

    #[zbus(signal)]
    async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// The lines of the menu, by the number each has on the bus. 0 is the menu itself.
const SONG: i32 = 1;
const PLAY: i32 = 3;
const NEXT: i32 = 4;
const PREVIOUS: i32 = 5;
const OPEN: i32 = 7;
const QUIT: i32 = 8;
const LAST: i32 = QUIT;

/// Its menu.
struct Menu {
    who: Identity,
    hands: Arc<Hands>,
    /// Goes up when a line says something else.
    revision: u32,
}

type Properties = HashMap<&'static str, Variant<'static>>;

impl Menu {
    fn line(&self, id: i32) -> Option<Properties> {
        let (song, plays, playable) = self.hands.said();
        let there = song.is_some();
        let (label, enabled) = match id {
            0 => return Some(HashMap::from([("children-display", "submenu".into())])),
            SONG => (
                song.unwrap_or_else(|| "Nothing is playing".to_owned()),
                there,
            ),
            PLAY if plays => ("Pause".to_owned(), there),
            PLAY => ("Play".to_owned(), playable),
            NEXT => ("Next song".to_owned(), there),
            PREVIOUS => ("Previous song".to_owned(), there),
            OPEN => (format!("Open {}", self.who.name), true),
            QUIT => ("Quit".to_owned(), true),
            _ if (1..=LAST).contains(&id) => {
                return Some(HashMap::from([("type", "separator".into())]));
            }
            _ => return None,
        };
        // A line under a letter is drawn for one of these.
        let label = label.replace('_', "__");
        Some(HashMap::from([
            ("label", Variant::from(Str::from(label))),
            ("enabled", enabled.into()),
        ]))
    }

    fn press(&self, id: i32) {
        match id {
            SONG | OPEN => (self.hands.wish)(Wish::Open(None)),
            PLAY => self.hands.give(Order::Toggle),
            NEXT => self.hands.give(Order::Next),
            PREVIOUS => self.hands.give(Order::Previous),
            QUIT => (self.hands.wish)(Wish::Quit),
            _ => {}
        }
    }
}

type Layout = (i32, Properties, Vec<Variant<'static>>);

#[interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property(emits_changed_signal = "const"))]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn text_direction(&self) -> &'static str {
        "ltr"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn status(&self) -> &'static str {
        "normal"
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    /// Everything is told whatever is asked for: there are eight lines.
    fn get_layout(
        &self,
        parent: i32,
        depth: i32,
        _names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, Layout)> {
        let line = self.line(parent);
        let line = line.ok_or_else(|| zbus::fdo::Error::InvalidArgs("no such line".into()))?;
        let mut children = Vec::new();
        if parent == 0 && depth != 0 {
            for id in 1..=LAST {
                let none: Vec<Variant<'static>> = Vec::new();
                let line = Structure::from((id, self.line(id).unwrap_or_default(), none));
                children.push(Variant::from(line));
            }
        }
        Ok((self.revision, (parent, line, children)))
    }

    fn get_group_properties(&self, ids: Vec<i32>, _names: Vec<String>) -> Vec<(i32, Properties)> {
        let all = if ids.is_empty() {
            (0..=LAST).collect()
        } else {
            ids
        };
        let lines = all.into_iter().take(100);
        lines.filter_map(|id| Some((id, self.line(id)?))).collect()
    }

    fn get_property(&self, id: i32, name: &str) -> zbus::fdo::Result<Variant<'static>> {
        let line = self.line(id);
        let found = line.and_then(|mut line| line.remove(name));
        found.ok_or_else(|| zbus::fdo::Error::InvalidArgs("no such property".into()))
    }

    fn event(&self, id: i32, event: &str, _data: Variant<'_>, _time: u32) {
        if event == "clicked" {
            self.press(id);
        }
    }

    fn event_group(&self, events: Vec<(i32, String, Variant<'_>, u32)>) -> Vec<i32> {
        for (id, event, ..) in events.iter().take(100) {
            if event == "clicked" {
                self.press(*id);
            }
        }
        Vec::new()
    }

    /// Whether it has changed since it was read, which is told when it happens.
    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;
}

/// The sign while it is there. Dropping it takes it away and joins its thread.
pub(crate) struct Tray {
    connection: Connection,
    item: InterfaceRef<Item>,
    menu: InterfaceRef<Menu>,
    hands: Arc<Hands>,
    /// What it said last.
    said: (Option<String>, bool, bool),
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// Puts it up on the session bus, or on the bus at `address`. Where there is no tray it waits
    /// for one.
    pub(crate) fn start(who: Identity, address: Option<&str>, hands: Hands) -> zbus::Result<Self> {
        let hands = Arc::new(hands);
        let item = Item {
            who,
            hands: Arc::clone(&hands),
            token: None,
        };
        let menu = Menu {
            who,
            hands: Arc::clone(&hands),
            revision: 1,
        };
        let (connection, item, menu, stream) = block_on(async {
            let connection = join(address)
                .serve_at(ITEM, item)
                .serve_at(MENU, menu)
                .method_timeout(ANSWER)
                .build()
                .await?;
            let objects = connection.object_server();
            let item = objects.interface(ITEM).await?;
            let menu = objects.interface(MENU).await?;
            let rule = format!(
                "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',\
                 arg0='{WATCHER}'"
            );
            let daemon = "org.freedesktop.DBus";
            connection
                .call_method(
                    Some(daemon),
                    "/org/freedesktop/DBus",
                    Some(daemon),
                    "AddMatch",
                    &(rule,),
                )
                .await?;
            let stream = MessageStream::from(&connection);
            Ok::<_, zbus::Error>((connection, item, menu, stream))
        })?;
        let bus = connection.clone();
        let thread = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || block_on(wait(&bus, stream)))
            .map_err(|error| zbus::Error::InputOutput(Arc::new(error)))?;
        let said = hands.said();
        Ok(Self {
            connection,
            item,
            menu,
            hands,
            said,
            thread: Some(thread),
        })
    }

    /// Says what it shows if that is something else now.
    pub(crate) fn look(&mut self) {
        let now = self.hands.said();
        if now == self.said {
            return;
        }
        self.said = now;
        // An error here means that the bus went away, and the tray with it.
        let _: zbus::Result<()> = block_on(async {
            Item::new_tool_tip(self.item.signal_emitter()).await?;
            let mut menu = self.menu.get_mut().await;
            menu.revision = menu.revision.wrapping_add(1);
            let revision = menu.revision;
            drop(menu);
            Menu::layout_updated(self.menu.signal_emitter(), revision, 0).await
        });
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = block_on(self.connection.clone().close());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Shows it to the tray there is, and to each that begins later. Ends with the connection.
async fn wait(bus: &Connection, mut stream: MessageStream) {
    let name = bus
        .unique_name()
        .map_or_else(String::new, ToString::to_string);
    let show = async || {
        // Without a tray nobody answers, and it is shown to the one that comes.
        let _ = bus
            .call_method(
                Some(WATCHER),
                "/StatusNotifierWatcher",
                Some(WATCHER),
                "RegisterStatusNotifierItem",
                &(name.as_str(),),
            )
            .await;
    };
    show().await;
    while let Some(Ok(message)) = next(&mut stream).await {
        let header = message.header();
        if header
            .member()
            .is_none_or(|member| member != "NameOwnerChanged")
        {
            continue;
        }
        let owners = message.body().deserialize::<(String, String, String)>();
        if owners.is_ok_and(|(_, _, new)| !new.is_empty()) {
            show().await;
        }
    }
}
