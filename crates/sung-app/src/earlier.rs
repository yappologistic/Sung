//! The settings of earlier: when they were kept, and the way back to them. And what the export of
//! the library takes along of them.

use rune::{El, HasPopup, LocalTime};
use sung_language::{mark, tr};
use sung_model::{Command, DeskChoice, Setting};
use sung_theme::{metrics, space, type_scale};
use sung_ui::{Button, Look, Row, dialog, paragraph, scrolls};

use crate::App;
use crate::app::Overlay;
use crate::asking::Asking;
use crate::settings::{Entry, entry, toggle};
use crate::{tuning, words};

const EARLIER: &str = mark!("Earlier settings");
const USUAL: &str = mark!("All settings back to the usual");
const WITH_LIBRARY: &str = mark!("Export settings with the library");

/// The names of the settings here, for quick actions.
pub(crate) const TITLES: [&str; 3] = [WITH_LIBRARY, EARLIER, USUAL];

/// The rows in Settings.
pub(crate) fn rows(app: &App) -> [Entry; 3] {
    let there = !app.now.kept_settings.is_empty();
    let show = Button::new(&app.theme(), "show earlier", tr!("Show"), Look::Tonal)
        .enabled(there)
        .build()
        .has_popup(HasPopup::Dialog);
    let show = if there {
        show.on_press(|app: &mut App| app.overlay = Some(Overlay::Earlier))
    } else {
        show
    };
    let differs = app.now.settings.usual() != *app.now.settings;
    let back = Button::new(&app.theme(), "usual settings", tr!("Set back"), Look::Tonal)
        .enabled(differs)
        .build()
        .has_popup(HasPopup::Dialog);
    let back = if differs {
        let ask = |app: &mut App| app.overlay = Some(Overlay::Asking(Asking::usual_settings()));
        back.on_press(ask)
    } else {
        back
    };
    [
        toggle(
            app,
            WITH_LIBRARY,
            None,
            !app.now.settings.desk.bare_export,
            |on| Setting::Desk(DeskChoice::BareExport(!on)),
        ),
        entry(
            &app.theme(),
            EARLIER,
            Some(tr!(
                "Kept at a start of Sung whenever they had changed, the last seven"
            )),
            show,
        ),
        entry(&app.theme(), USUAL, None, back),
    ]
}

/// The dialog that goes back to one of them.
pub(crate) fn draw(app: &App) -> El {
    let t = &app.theme();
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let line = |(at, kept): (usize, &u64)| {
        let kept = *kept;
        let time = LocalTime::at(i64::try_from(kept).unwrap_or(i64::MAX));
        Row::new(t, format!("earlier {at}"), words::day_and_time(time))
            .margin(space::XL)
            .build()
            .on_press(move |app: &mut App| {
                app.overlay = None;
                app.send(Command::SettingsOf(kept));
            })
    };
    let lines = app.now.kept_settings.iter().enumerate().map(line);
    let list = scrolls(
        rune::col()
            // To the edges of the dialog, so that nothing is cut off beside them.
            .w(tuning::room(app) + 2.0 * space::XL)
            .mx(-space::XL)
            .max_h(most)
            .shrink()
            .children(lines),
    );
    let help = paragraph(
        tr!("Goes back to how they were. Those of now are kept as well."),
        type_scale::BODY_MEDIUM,
        t.on_surface_variant,
    );
    let body = rune::col().gap(space::L).child(help).child(list);
    let cancel = Button::new(t, "cancel", tr!("Cancel"), Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr(EARLIER), body, vec![cancel])
        .modal(true, |app: &mut App| app.overlay = None)
}
