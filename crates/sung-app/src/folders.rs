//! The folders that are looked through for music.

use rune::{El, Tx, col, row};
use sung_assets::{CLOSE, FOLDER};
use sung_language::{tr, trn};
use sung_model::{Command, Files, MusicFolder, Setting};
use sung_theme::{Theme, metrics, space, state, type_scale};
use sung_ui::{Button, IconButton, Look, dialog, line, paragraph, scrolls, switch};

use crate::App;
use crate::asking::Asking;
use crate::files::{self, Purpose};
use crate::words;

/// What a line in Settings says about them.
pub(crate) fn state_of(files: &Files) -> String {
    if let Some(words) = words::scan(files.scan) {
        return words;
    }
    match (files.folders.len(), files.songs) {
        (0, 0) => tr!("Plays the music on this computer").to_owned(),
        (0, songs) => words::songs(songs),
        (folders, songs) => trn!(
            folders,
            "1 folder, {songs}",
            "{count} folders, {songs}",
            songs = words::songs(songs)
        ),
    }
}

/// The dialog with all of them.
pub(crate) fn dialog_of(app: &App) -> El {
    let t = &app.theme();
    let files = &app.now.sources.files;
    let rows = files.folders.iter().enumerate();
    let rows = rows.map(|(i, folder)| line_of(t, i, folder));
    let most = (app.layout.get().height - metrics::DIALOG_REST).max(metrics::DIALOG_REST);
    let list = if files.folders.is_empty() {
        paragraph(
            tr!("None yet"),
            type_scale::BODY_MEDIUM,
            t.on_surface_variant,
        )
    } else {
        let list = col()
            // To the edges of the dialog, so that nothing is cut off beside them.
            .w(crate::tuning::room(app) + 2.0 * space::XL)
            .mx(-space::XL)
            .shrink()
            .child(
                col()
                    .w_full()
                    .role("list")
                    .label(tr!("Music folders"))
                    .focus_group()
                    .children(rows),
            );
        scrolls(list)
    };
    let watch = app.now.settings.watch_folders;
    let watch = crate::tuning::in_dialog(
        app,
        switch(t, "watch folders", tr!("Notice changes"), None, watch)
            .on_press(move |app: &mut App| app.send(Command::Set(Setting::WatchFolders(!watch)))),
    );
    let body = col()
        .w_full()
        .max_h(most)
        .gap(space::S)
        .child(list)
        .child(watch);
    let room = files.folders.len() < Files::FOLDERS;
    let add = Button::new(t, "add folder", tr!("Add folder"), Look::Text)
        .enabled(room)
        .build();
    let add = if room {
        add.on_press(|_: &mut App, tx: &mut Tx| files::choose(Purpose::Folder, tx))
    } else {
        add
    };
    let done = Button::new(t, "done", tr!("Done"), Look::Text)
        .build()
        .autofocus()
        .on_press(|app: &mut App| app.overlay = None);
    dialog(t, "dialog", tr!("Music folders"), body, vec![add, done])
        .modal(true, |app: &mut App| app.overlay = None)
}

fn line_of(t: &Theme, i: usize, folder: &MusicFolder) -> El {
    let name = folder.path.file_name().map_or_else(
        || folder.path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let detail = if folder.is_there {
        let within = folder.path.parent().unwrap_or(&folder.path);
        format!("{}, {}", words::songs(folder.songs), within.display())
    } else {
        tr!("The folder is missing").to_owned()
    };
    let asked = Asking::folder(folder, &name);
    let away = IconButton::new(
        t,
        format!("folder {i}/remove"),
        &CLOSE,
        tr!("Remove {name}", name),
    )
    .ink(t.on_surface_variant)
    .quiet()
    .build()
    .on_press(move |app: &mut App| app.ask_first(asked.clone()));
    let glyph = rune::icon(FOLDER.at(metrics::GLYPH), metrics::GLYPH)
        .color(t.on_surface_variant)
        .opacity(if folder.is_there {
            1.0
        } else {
            state::DISABLED
        });
    row()
        .w_full()
        .h(metrics::ROW)
        .pl(space::XL)
        // The glyph of the button ends on the margin.
        .pr(space::XL - space::M)
        .gap(space::L)
        .center_y()
        .role("listitem")
        .label(format!("{name}, {detail}"))
        .child(glyph)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(line(name, type_scale::BODY_LARGE, t.on_surface))
                .child(line(detail, type_scale::BODY_MEDIUM, t.on_surface_variant)),
        )
        .child(away)
}
