//! The place Sung has in the desktop: what happens when its window is closed, and what of it is
//! chosen in Settings.
//!
//! A closed window takes its device, its pictures and everything else it drew with along. What
//! stays is the engine, which never needed it, and the state of the window, so that it comes back
//! as it was.

use rune::{CloseResponse, El, Transition, Tx, el};
use sung_language::{mark, tr};
use sung_model::{DeskChoice, Setting, Status};
use sung_theme::type_scale;
use sung_ui::{Button, Look, dialog, paragraph};

use crate::App;
use crate::app::Overlay;
use crate::settings::{Group, toggle};
use crate::{proxy, rebinding};

const BACKGROUND: &str = mark!("Keep playing when the window is closed");
const BACK: &str = if cfg!(target_os = "macos") {
    mark!("The menu bar brings the window back, or the Dock")
} else {
    mark!("The tray brings the window back, or starting Sung again")
};
const ASK: &str = mark!("Ask before closing while music plays");
const AWAKE: &str = mark!("Keep the computer awake while playing");
const SAVE_POWER: &str = mark!("Save power on battery");
/// Shown only when a Discord application was given at the start.
pub(crate) const DISCORD: &str = mark!("Show the song on Discord");
const DISCORD_DETAIL: &str = mark!(
    "Your Discord profile shows the song and artist while music plays, unless private listening is on"
);

/// The names of the settings here, for quick actions. `DISCORD` is beside these only when the
/// program was started with a Discord application.
pub(crate) const TITLES: [&str; 6] = [
    BACKGROUND,
    ASK,
    AWAKE,
    SAVE_POWER,
    mark!("Keys"),
    proxy::TITLE,
];

/// How many elements [`App::returned`] has. A window that rests closes the gaps in its list of
/// elements where that is more than twice as long as it has to be (`needs_compact_at_rest` in
/// `rune-layout`), so there are never more gaps than elements. The fullest page has some 1200.
const PLACES: usize = 2048;

/// Where the window is on its way out of sight and back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hidden {
    /// It is seen.
    #[default]
    No,
    /// It was asked to go.
    Asked,
    /// It went, and has not been drawn since.
    Gone,
}

/// The settings for it.
pub(crate) fn settings(app: &App) -> Group {
    let desk = &app.now.settings.desk;
    let mut rows = vec![
        toggle(app, BACKGROUND, Some(tr(BACK)), desk.background, |on| {
            Setting::Desk(DeskChoice::Background(on))
        }),
        toggle(app, ASK, None, desk.ask_closing, |on| {
            Setting::Desk(DeskChoice::AskClosing(on))
        }),
        toggle(
            app,
            AWAKE,
            Some(tr!("The screen may still turn off")),
            desk.awake,
            |on| Setting::Desk(DeskChoice::Awake(on)),
        ),
        toggle(
            app,
            SAVE_POWER,
            Some(tr!(
                "Covers, stages, the weather and the bar do not move for show"
            )),
            desk.save_power,
            |on| Setting::Desk(DeskChoice::SavePower(on)),
        ),
    ];
    if app.engine.has_discord() {
        rows.push(toggle(
            app,
            DISCORD,
            Some(tr(DISCORD_DETAIL)),
            desk.discord,
            |on| Setting::Desk(DeskChoice::Discord(on)),
        ));
    }
    rows.push(rebinding::setting(app));
    rows.push(proxy::setting(app));
    Group {
        title: mark!("Desktop"),
        rows,
    }
}

impl App {
    fn plays(&self) -> bool {
        matches!(self.now.player.status, Status::Playing | Status::Loading)
    }

    /// Whether what only moves for show rests now: where less movement is wanted, and on a battery
    /// that is to be spared. What moves because a person did something still does then.
    pub(crate) fn rests(&self) -> bool {
        self.still() || self.now.saves_power()
    }

    /// Whether Sung goes on without a window: for the music, and on a Mac in any case, where
    /// closing a window does not end a program and the Dock brings it back.
    pub fn stays(&self) -> bool {
        self.now.settings.desk.background && (self.plays() || cfg!(target_os = "macos"))
    }

    fn asks_first(&self) -> bool {
        self.now.settings.desk.ask_closing && self.plays()
    }

    /// Somebody wants to close the window. Returns whether it may, or else asks first.
    pub fn may_close(&mut self) -> bool {
        let may = self.stays() || !self.asks_first();
        if !may {
            self.overlay = Some(Overlay::Closing);
        }
        may
    }

    /// Ends the application, after a question if the person wants one.
    pub(crate) fn leave(&mut self, tx: &mut Tx) {
        if self.asks_first() {
            self.leave_mini();
            self.overlay = Some(Overlay::Closing);
        } else {
            tx.quit();
        }
    }

    /// Goes on, asks or ends after the desktop closed the mini player. The large window is hidden
    /// beneath it.
    pub(crate) fn close_mini(&mut self, tx: &mut Tx) {
        if self.stays() {
            self.mini.desk.close();
        } else if self.asks_first() {
            // The small window is gone already, so the large one asks.
            self.mini.desk.come(None);
            self.overlay = Some(Overlay::Closing);
        } else {
            tx.quit();
        }
    }

    /// Shows the window again, from wherever that was asked for.
    pub(crate) fn come_back(&mut self, token: Option<String>) {
        self.leave_mini();
        self.mini.desk.come(token);
    }
}

impl App {
    /// Nothing to see: elements that are there for the first drawing after the window was hidden,
    /// and no longer.
    ///
    /// A hidden window gives its layout back, and Rune numbers its elements anew when it is drawn
    /// again, without the gaps that others left as they went. As many of the old numbers stay
    /// behind and belong to nothing. Rune then finds more elements than it can order, and leaves
    /// out what `paint_order` asks for from then on: the panes lay over the buttons at the top,
    /// which could be clicked and not be seen. These take the numbers over, and give them back.
    pub(crate) fn returned(&self) -> Option<El> {
        (self.hidden == Hidden::Gone).then(|| {
            el().key("returned")
                .absolute(0.0, 0.0)
                .inert()
                .a11y_hidden()
                .transition(Transition::none())
                .children((0..PLACES).map(|_| el().absolute(0.0, 0.0)))
                .on_layout(|app: &mut App, _| app.hidden = Hidden::No)
        })
    }

    /// The window was told to go. One that is gone already stays so until it is drawn again: the
    /// desktop closes it as well when it closes the mini player.
    pub(crate) fn hides(&mut self) {
        if self.hidden == Hidden::No {
            self.hidden = Hidden::Asked;
        }
    }

    /// The window is out of sight, or has drawn nothing for a while. Returns whether that changes
    /// what is on the screen.
    pub fn rested(&mut self) -> bool {
        if self.hidden == Hidden::Asked {
            self.hidden = Hidden::Gone;
        }
        false
    }
}

/// The button of the window, or a key of the desktop.
pub(crate) fn closing(app: &mut App, tx: &mut Tx) -> CloseResponse {
    if app.may_close() {
        return CloseResponse::Close;
    }
    tx.animated();
    CloseResponse::Defer
}

/// It is closed.
pub(crate) fn closed(app: &mut App, tx: &mut Tx) {
    if app.stays() {
        app.hides();
        app.rest();
    } else {
        tx.quit();
    }
}

/// The question whether to stop the music.
pub(crate) fn ask(app: &App) -> El {
    let t = &app.theme();
    let words = paragraph(
        tr!("The music stops then."),
        type_scale::BODY_MEDIUM,
        t.on_surface_variant,
    );
    let leave = |app: &mut App| app.overlay = None;
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .autofocus()
        .on_press(leave);
    let yes = Button::new(t, "yes", tr!("Close"), Look::Filled)
        .build()
        .on_press(|_: &mut App, tx: &mut Tx| tx.quit());
    dialog(t, "dialog", tr!("Close Sung?"), words, vec![cancel, yes]).modal(true, leave)
}
