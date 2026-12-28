//! The colours that others write down for Sung: the desktop's, out of the palette that Noctalia
//! makes for other programs, and the person's own. One thread watches the folders of both.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};

use sung_files::Watch;
use sung_model::OwnColours;

use crate::colours::Written;
use crate::core::Message;
use crate::reading;

/// Where the colour is that Noctalia gives to active buttons: its main colour. The file is in the
/// format of KDE's colour schemes.
const SECTION: &str = "[Colors:Button]";
const KEY: &str = "ForegroundActive";
/// It is written in a few steps.
const QUIET: Duration = Duration::from_millis(100);
/// More than any palette holds. The real one has 4 KB.
const LARGEST: u64 = 64 << 10;

/// Follows the files.
#[derive(Debug)]
pub(crate) struct Palette {
    /// The desktop's, where there may be one.
    file: Option<PathBuf>,
    /// `None` if the system has no room for one. Then the next start sees what changed.
    watch: Option<Watch>,
    /// The folders that are watched.
    watched: Vec<PathBuf>,
    colour: Option<u32>,
    written: Written,
}

impl Palette {
    /// Nothing is read before the first [`Palette::look`].
    pub(crate) fn new(file: Option<PathBuf>, written: Written, inbox: Sender<Message>) -> Self {
        let names = [file.as_deref(), Some(written.file())]
            .map(|file| file.and_then(Path::file_name).map(ToOwned::to_owned));
        let watch = Watch::over(
            QUIET,
            move |changed| {
                let mut names = names.iter().flatten();
                names.any(|name| changed.file_name() == Some(name))
            },
            move || {
                let _ = inbox.send(Message::Palette);
            },
        );
        Self {
            file,
            watch: watch.ok(),
            watched: Vec::new(),
            colour: None,
            written,
        }
    }

    /// As `0xRRGGBB`.
    pub(crate) fn colour(&self) -> Option<u32> {
        self.colour
    }

    /// What the person wrote down.
    pub(crate) fn written(&self) -> Option<OwnColours> {
        self.written.colours()
    }

    /// Reads the files, because one may have changed. Returns what to tell the person about theirs.
    pub(crate) fn look(&mut self) -> Option<String> {
        let since = SystemTime::now();
        match self.file.as_deref().map(read) {
            Some(Ok(text)) => {
                // What is only half written is written on.
                if let Some(colour) = colour(&text) {
                    self.colour = Some(colour);
                }
            }
            Some(Err(error)) if error.kind() == ErrorKind::NotFound => self.colour = None,
            Some(Err(_)) | None => {}
        }
        let trouble = self.written.look();
        // The folder of each file, or the one in which that will be made.
        let folders = [self.file.as_deref(), Some(self.written.file())]
            .into_iter()
            .flatten()
            .filter_map(|file| {
                let mut folders = file.parent()?.ancestors().take(2);
                folders.find(|folder| folder.is_dir()).map(Path::to_owned)
            });
        let folders: Vec<_> = folders.collect();
        if let Some(watch) = &self.watch
            && folders != self.watched
        {
            self.watched.clone_from(&folders);
            watch.set(folders, since);
        }
        trouble
    }
}

fn read(file: &Path) -> std::io::Result<String> {
    let bytes = reading::read(file, LARGEST)?.unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn colour(text: &str) -> Option<u32> {
    let mut lines = text.lines().map(str::trim);
    lines.find(|line| *line == SECTION)?;
    let mut keys = lines
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='));
    let (_, value) = keys.find(|(key, _)| key.trim() == KEY)?;
    let mut parts = value.split(',').map(|part| part.trim().parse::<u8>());
    let (red, green, blue) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    parts
        .next()
        .is_none()
        .then(|| u32::from_be_bytes([0, red, green, blue]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_colour_counts() {
        let file = |value: &str| {
            format!(
                "[Colors:View]\nForegroundActive=1,2,3\n\n[Colors:Button]\nBackgroundNormal=9,9,9\nForegroundActive={value}\n"
            )
        };
        assert_eq!(colour(&file("255, 180,0")), Some(0x00ff_b400));
        for half in [
            "",
            "255",
            "255,180",
            "255,180,",
            "255,180,300",
            "1,2,3,4",
            "#ffb400",
        ] {
            assert_eq!(colour(&file(half)), None, "{half}");
        }
        assert_eq!(
            colour("[Colors:Button]\n[Other]\nForegroundActive=1,2,3"),
            None
        );
        assert_eq!(colour(""), None);
    }
}
