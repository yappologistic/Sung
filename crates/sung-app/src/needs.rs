//! What Sung cannot do without and does not find on this computer, told at the first start:
//! before the first song that would not play, and in words that say what to install.

use rune::El;
use sung_language::tr;
use sung_model::{Command, Fact, Loadable, Need, Question};
use sung_ui::{Button, Look, segments, setting};

use crate::App;
use crate::renewing;

/// Remembers the answer while it is being asked for again, so that nothing jumps.
pub(crate) fn keep(app: &mut App) {
    if let Some(Fact::Needs(missing)) = app.fact(&Question::Needs)
        && app.missing != **missing
    {
        app.missing = missing.to_vec();
    }
}

/// What to install, and what does not work until then.
fn words(missing: &[Need]) -> (String, &'static str) {
    let names: Vec<&str> = missing.iter().map(|need| need.name()).collect();
    let names = match names.as_slice() {
        [first @ .., last] if !first.is_empty() => {
            tr!("{others} and {last}", others = first.join(", "), last)
        }
        one => one.concat(),
    };
    let lost = match (missing.contains(&Need::Ffmpeg), missing.len()) {
        (true, 1) => tr!("No song plays without it"),
        (true, _) => tr!("No song plays without them"),
        (false, 1) => tr!("Songs on the web need it"),
        (false, _) => tr!("Songs on the web need them"),
    };
    (tr!("Install {names}", names), lost)
}

/// Whether Sung can fetch these itself: libraries for a Python that is there.
fn can_be_fetched(missing: &[Need]) -> bool {
    let library = |need: &Need| matches!(need, Need::Catalogue | Need::Addresses);
    missing.iter().all(library)
}

/// The row that says so, if something is missing.
pub(crate) fn told(app: &App) -> Option<El> {
    if app.missing.is_empty() {
        return None;
    }
    let t = &app.theme();
    let (install, lost) = words(&app.missing);
    let row = |button| {
        let row = setting(t, &install, Some(lost), Some(button));
        Some(segments(t, vec![row]))
    };
    if can_be_fetched(&app.missing) {
        return row(renewing::button(app, "fetch missing", tr!("Install")));
    }
    let looks = matches!(app.now.fact(&Question::Needs), Some(Loadable::Loading));
    let label = if looks {
        tr!("Looking")
    } else {
        tr!("Look again")
    };
    let again = Button::new(t, "look again", label, Look::Tonal)
        .build()
        .on_press(|app: &mut App| {
            app.send(Command::Unask(Question::Needs));
            app.send(Command::Ask(Question::Needs));
        });
    row(again)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_names_what_to_install_and_what_waits_for_it() {
        let said = |missing: &[Need]| {
            let (install, lost) = words(missing);
            format!("{install}. {lost}.")
        };
        let all = [Need::Ffmpeg, Need::Python, Need::Catalogue, Need::Addresses];
        assert_eq!(
            said(&all),
            "Install ffmpeg, python, ytmusicapi and yt-dlp. No song plays without them."
        );
        assert_eq!(
            said(&all[2..]),
            "Install ytmusicapi and yt-dlp. Songs on the web need them."
        );
        assert!(can_be_fetched(&all[2..]) && !can_be_fetched(&all[1..]));
        assert_eq!(said(&all[..1]), "Install ffmpeg. No song plays without it.");
        assert_eq!(said(&all[3..]), "Install yt-dlp. Songs on the web need it.");
    }
}
