//! Files that the person chooses: the library in one file, and playlists for other players.

use std::path::PathBuf;
use std::sync::Arc;

use rune::{FileDialogFilesResult, FileDialogOptions, FileDialogResult, Tx};
use sung_language::{mark, tr};
use sung_model::{CollectionId, Command, MovingChoice, Setting, Staged, Track, TrackId};
use sung_ui::{Button, Look};

use crate::App;
use crate::app::Overlay;
use crate::settings::{Entry, entry};

/// What a file is chosen for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Purpose {
    /// Write the library into it.
    Export,
    /// Add what it holds to the library.
    Import,
    /// Write a playlist into it. With the name it has here.
    ExportPlaylist(CollectionId, String),
    /// Read a playlist.
    ImportPlaylist,
    /// Look through a folder for music.
    Folder,
    /// Add single songs.
    Songs,
    /// Say where the file of a song is now.
    Locate(TrackId),
    /// Let it move the cover of a song.
    Film(Arc<Track>),
    /// Take the cookies of a browser from it.
    Cookies,
    /// Take the words of a song from it.
    Words(Arc<Track>),
    /// Lay it behind the now playing page.
    Backdrop,
}

impl Purpose {
    fn command(self, file: PathBuf) -> Command {
        match self {
            Self::Export => Command::Export(file),
            Self::Import => Command::Import(file),
            Self::ExportPlaylist(id, _) => Command::ExportPlaylist { id, file },
            Self::ImportPlaylist => Command::ImportPlaylist(file),
            Self::Folder => Command::AddFolder(file),
            Self::Songs => Command::AddFiles(vec![file]),
            Self::Locate(id) => Command::Locate { id, file },
            Self::Film(track) => Command::MoveCover(track, MovingChoice::File(file)),
            Self::Cookies => Command::UseCookies(file),
            Self::Words(track) => Command::UseLyrics { track, file },
            Self::Backdrop => {
                let file = file.to_string_lossy().into_owned();
                Command::Set(Setting::Stage(Staged::Picture(Some(file.into()))))
            }
        }
    }

    /// The commands for all that were chosen.
    fn commands(self, files: Vec<PathBuf>) -> Vec<Command> {
        match self {
            Self::Songs if files.is_empty() => Vec::new(),
            Self::Songs => vec![Command::AddFiles(files)],
            one => {
                let each = files.into_iter();
                each.map(|file| one.clone().command(file)).collect()
            }
        }
    }

    /// The desktop's dialog for it: its title, the name to begin with, and which files it lists.
    fn dialog(&self) -> FileDialogOptions {
        let (title, name) = match self {
            Self::Export => (tr!("Export library"), Some("Sung library.json".to_owned())),
            Self::Import => (tr!("Import library"), None),
            Self::ExportPlaylist(_, title) => (
                tr!("Export playlist"),
                Some(format!("{}.m3u8", plain(title))),
            ),
            Self::ImportPlaylist => (tr!("Import playlist"), None),
            Self::Folder => (tr!("Add a music folder"), None),
            Self::Songs => (tr!("Add songs"), None),
            Self::Locate(_) => (tr!("Where is this song?"), None),
            Self::Film(_) => (tr!("Choose a cover that moves"), None),
            Self::Cookies => (tr!("Choose a cookies.txt"), None),
            Self::Words(_) => (tr!("Choose lyrics"), None),
            Self::Backdrop => (tr!("Choose a picture"), None),
        };
        let options = FileDialogOptions {
            title: title.to_owned(),
            file_name: name,
            ..FileDialogOptions::default()
        };
        match self {
            Self::Export | Self::Import => options.filter(tr!("Sung library"), &["json"]),
            Self::ExportPlaylist(..) | Self::ImportPlaylist => {
                options.filter(tr!("Playlist"), &["m3u8", "m3u"])
            }
            // Where most people have it, under every system.
            Self::Folder => FileDialogOptions {
                directory: std::env::home_dir()
                    .map(|home| home.join("Music"))
                    .filter(|music| music.is_dir()),
                ..options
            },
            Self::Film(_) => options.filter(tr!("Film"), &FILM),
            Self::Cookies => options.filter(tr!("Cookies"), &["txt"]),
            Self::Words(_) => options.filter(tr!("Lyrics"), &["lrc"]),
            Self::Backdrop => options.filter(tr!("Picture"), &PICTURE),
            Self::Songs | Self::Locate(_) => options.filter(tr!("Music"), &MUSIC),
        }
    }
}

/// A title as the name of a file: without what a path is made of, or what Windows refuses.
fn plain(title: &str) -> String {
    let refused = |c: char| r#"/\:*?"<>|"#.contains(c) || c.is_control();
    let bare = |c: char| if refused(c) { ' ' } else { c };
    let name: String = title.chars().map(bare).take(100).collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        "Playlist".to_owned()
    } else {
        name.to_owned()
    }
}

/// The endings of the files that can be played.
const MUSIC: [&str; 11] = [
    "mp3", "flac", "ogg", "opus", "m4a", "aac", "wav", "aiff", "aif", "wma", "oga",
];

/// Those of pictures that can be shown.
const PICTURE: [&str; 5] = ["jpg", "jpeg", "png", "webp", "avif"];

/// And of those that can move a cover.
const FILM: [&str; 4] = ["mp4", "webm", "gif", "webp"];

/// Asks the desktop for a file, or for several where that makes sense, and does it. Nothing
/// happens when none was chosen.
pub(crate) fn choose(purpose: Purpose, tx: &mut Tx) {
    let options = purpose.dialog();
    let then = |app: &mut App, purpose: Purpose, answer: FileDialogFilesResult| match answer {
        Ok(files) => {
            for command in purpose.commands(files.unwrap_or_default()) {
                app.send(command);
            }
        }
        // Without a portal for files there is no other way to choose one.
        Err(_) => no_dialog(app),
    };
    let one = |answer: FileDialogResult| answer.map(|file| file.map(|file| vec![file]));
    match purpose {
        Purpose::Export | Purpose::ExportPlaylist(..) => {
            tx.save_file(options, move |app: &mut App, answer, _: &mut Tx| {
                then(app, purpose, one(answer));
            });
        }
        Purpose::Folder => tx.open_folders(options, move |app: &mut App, answer, _: &mut Tx| {
            then(app, purpose, answer);
        }),
        Purpose::Songs => tx.open_files(options, move |app: &mut App, answer, _: &mut Tx| {
            then(app, purpose, answer);
        }),
        Purpose::Import
        | Purpose::ImportPlaylist
        | Purpose::Locate(_)
        | Purpose::Film(_)
        | Purpose::Cookies
        | Purpose::Words(_)
        | Purpose::Backdrop => {
            tx.open_file(options, move |app: &mut App, answer, _: &mut Tx| {
                then(app, purpose, one(answer));
            });
        }
    }
}

/// Says that there is no dialog for files.
pub(crate) fn no_dialog(app: &mut App) {
    let why = if cfg!(target_os = "linux") {
        tr!("The desktop has no portal for files. Install one, for example xdg-desktop-portal-gtk.")
    } else {
        tr!("The system did not open one. Try again.")
    };
    app.overlay = Some(Overlay::Told(tr!("No file dialog"), why));
}

/// The rows in Settings.
pub(crate) fn rows(app: &App) -> Vec<Entry> {
    let t = &app.theme();
    let button = |key: &str, words: &str, purpose: Purpose| {
        Button::new(t, key, words, Look::Tonal)
            .build()
            .on_press(move |_: &mut App, tx: &mut Tx| choose(purpose.clone(), tx))
    };
    let what = if app.now.settings.desk.bare_export {
        tr!("Likes, playlists and pins in one file")
    } else {
        tr!("Likes, playlists, pins and settings in one file")
    };
    vec![
        entry(
            t,
            mark!("Export library"),
            Some(what),
            button("export library", tr!("Export"), Purpose::Export),
        ),
        entry(
            t,
            mark!("Import library"),
            Some(tr!("Adds to what is here, and changes nothing")),
            button("import library", tr!("Import"), Purpose::Import),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_name_that_every_disk_takes() {
        for (title, name) in [
            ("Evening drive", "Evening drive"),
            ("AC/DC", "AC DC"),
            ("../../etc", "etc"),
            ("Who? What: \"This\"", "Who  What   This"),
            ("...", "Playlist"),
            ("a\nb", "a b"),
            ("", "Playlist"),
        ] {
            assert_eq!(plain(title), name, "{title}");
        }
        assert_eq!(plain(&"ü".repeat(500)).chars().count(), 100);
    }
}
