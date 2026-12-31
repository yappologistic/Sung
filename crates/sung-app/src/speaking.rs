//! The language of the interface: the setting, and the words that Rune puts on the screen itself.

use rune::Label;
use sung_language::{Language, mark, tr};
use sung_model::Setting;

use crate::App;
use crate::settings::{Entry, choice};

/// What the setting is called.
pub(crate) const NAME: &str = mark!("Language");

/// Speaks this from now on. What is on the screen says it when it is drawn next.
pub(crate) fn speak(language: Language) {
    sung_language::choose(language);
    rune::set_labels(named);
}

/// The row in Settings. A language is offered by its own name: whoever looks for it reads that.
pub(crate) fn row_of(app: &App) -> Entry {
    let name = |language: &Language| match language {
        Language::System => tr!("System default"; "a language"),
        language => language.name(),
    };
    let names: Vec<&str> = Language::ALL.iter().map(name).collect();
    let now = app.now.settings.language;
    let chosen = Language::ALL.iter().position(|one| *one == now);
    choice(app, NAME, &names, chosen.unwrap_or_default(), |i| {
        Setting::Language(Language::ALL.get(i).copied().unwrap_or_default())
    })
}

/// The words of the menu of a field, of the buttons of a window and of a Mac's menu bar. In English
/// they are Rune's own.
fn named(label: Label<'_>) -> Option<String> {
    if sung_language::now() == Language::English {
        return None;
    }
    let words = match label {
        Label::Cut => tr!("Cut"),
        Label::Copy => tr!("Copy"),
        Label::Paste => tr!("Paste"),
        Label::SelectAll => tr!("Select All"),
        Label::Undo => tr!("Undo"),
        Label::Redo => tr!("Redo"),
        // Ours are in `bar`.
        Label::Menu("Edit") => tr!("Edit"),
        Label::Menu("Window") => tr!("Window"),
        Label::Menu(name) => tr(name),
        Label::Minimize => tr!("Minimize"),
        Label::Maximize => tr!("Maximize"),
        Label::Restore => tr!("Restore"),
        Label::Zoom => tr!("Zoom"; "a window"),
        Label::Close => tr!("Close"),
        Label::BringAllToFront => tr!("Bring All to Front"),
        Label::StartDictation => tr!("Start Dictation…"),
        Label::EmojiAndSymbols => tr!("Emoji & Symbols"),
        Label::SpellingAndGrammar => tr!("Spelling and Grammar"),
        Label::CheckSpellingWhileTyping => tr!("Check Spelling While Typing"),
        Label::Substitutions => tr!("Substitutions"),
        Label::SmartQuotes => tr!("Smart Quotes"),
        Label::SmartDashes => tr!("Smart Dashes"),
        Label::TextReplacement => tr!("Text Replacement"),
        Label::About(name) => return Some(tr!("About {name}", name)),
        Label::Services => tr!("Services"),
        Label::Hide(name) => return Some(tr!("Hide {name}", name)),
        Label::HideOthers => tr!("Hide Others"),
        Label::ShowAll => tr!("Show All"),
        Label::Quit(name) => return Some(tr!("Quit {name}", name)),
        Label::Clear => tr!("Clear"),
        Label::Loading => tr!("Loading"),
        // Nothing of Sung has the others.
        _ => return None,
    };
    Some(words.to_owned())
}
