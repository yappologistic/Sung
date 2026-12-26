//! The colour of the desktop, out of the palette that Noctalia writes for other programs.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};

use sung_files::Watch;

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

/// Follows the file.
#[derive(Debug)]
pub(crate) struct Palette {
    file: PathBuf,
    /// `None` if the system has no room for one. Then the next start sees what changed.
    watch: Option<Watch>,
    /// The folder that is watched.
    watched: PathBuf,
    colour: Option<u32>,
}

impl Palette {
    pub(crate) fn new(file: PathBuf, inbox: Sender<Message>) -> Self {
        let name = file.file_name().map(ToOwned::to_owned);
        let watch = Watch::over(
            QUIET,
            move |changed| Some(changed.as_os_str()) == name.as_deref(),
            move || {
                let _ = inbox.send(Message::Palette);
            },
        );
        let mut palette = Self {
            file,
            watch: watch.ok(),
            watched: PathBuf::new(),
            colour: None,
        };
        palette.look();
        palette
    }

    /// As `0xRRGGBB`.
    pub(crate) fn colour(&self) -> Option<u32> {
        self.colour
    }

    /// Reads the file, because it may have changed.
    pub(crate) fn look(&mut self) {
        let since = SystemTime::now();
        match read(&self.file) {
            Ok(text) => {
                // What is only half written is written on.
                if let Some(colour) = colour(&text) {
                    self.colour = Some(colour);
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => self.colour = None,
            Err(_) => {}
        }
        // The folder of the file, or the one in which that will be made.
        let folder = self.file.parent().and_then(|folder| {
            let mut folders = folder.ancestors().take(2);
            folders.find(|folder| folder.is_dir())
        });
        let folder = folder.unwrap_or(Path::new(""));
        if let Some(watch) = &self.watch
            && folder != self.watched
        {
            folder.clone_into(&mut self.watched);
            watch.set(vec![folder.to_owned()], since);
        }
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
