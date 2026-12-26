//! `settings.toml`, which a person may also edit by hand.

use std::path::PathBuf;

use sung_model::Settings;
use toml_edit::DocumentMut;

use crate::{StoreError, schema, whole};

/// The file as it was read, comments and unknown entries included, so saving changes only the
/// lines whose value changed.
#[derive(Debug)]
pub(crate) struct SettingsFile {
    path: PathBuf,
    document: DocumentMut,
}

impl SettingsFile {
    /// Reads the settings. A file that cannot be understood is renamed and the defaults are used.
    pub(crate) fn open(
        path: PathBuf,
        trouble: &mut Vec<String>,
    ) -> Result<(Settings, Self), StoreError> {
        let text = match std::fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error.into()),
        };
        let read = text
            .parse::<DocumentMut>()
            .and_then(|mut document| {
                // Before there was more than one colour this was a switch.
                if let Some(old) = document.remove("cover_colour")
                    && old.as_bool() == Some(true)
                    && !document.contains_key("colour")
                {
                    document.insert("colour", toml_edit::value("cover"));
                }
                Ok((toml_edit::de::from_document(document.clone())?, document))
            })
            .map(|(settings, document): (Settings, _)| (settings.bounded(), document));
        match read {
            Ok((settings, document)) => Ok((settings, Self { path, document })),
            Err(error) => {
                let aside = schema::set_aside(&path)?;
                let reason = error.message();
                trouble.push(format!(
                    "The settings could not be read ({reason}). They are kept as {}.",
                    aside.display()
                ));
                let document = DocumentMut::new();
                Ok((Settings::default(), Self { path, document }))
            }
        }
    }

    /// Writes what differs. The new file replaces the old one in one step, so there is never
    /// half a file.
    pub(crate) fn save(&mut self, settings: &Settings) -> Result<(), StoreError> {
        let wanted = toml_edit::ser::to_document(settings)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        // Absent means "the default", so a choice that no longer has a value loses its line.
        for name in ["output", "interface_size"] {
            if !wanted.contains_key(name) {
                self.document.remove(name);
            }
        }
        for (name, value) in wanted.iter() {
            let same = self
                .document
                .get(name)
                .is_some_and(|old| old.to_string().trim() == value.to_string().trim());
            if !same {
                match self
                    .document
                    .get_mut(name)
                    .and_then(|old| old.as_value_mut())
                {
                    // Keep the comment that may follow the value on its line.
                    Some(old) => {
                        if let Some(new) = value.as_value() {
                            let decor = old.decor().clone();
                            *old = new.clone();
                            *old.decor_mut() = decor;
                        }
                    }
                    None => {
                        self.document.insert(name, value.clone());
                    }
                }
            }
        }
        Ok(whole::replace_file(
            &self.path,
            self.document.to_string().as_bytes(),
        )?)
    }
}
