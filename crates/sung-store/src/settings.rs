//! `settings.toml`, which a person may also edit by hand.

use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sung_language::tr;
use sung_model::{Settings, proxy_address};
use toml_edit::{DocumentMut, Item, Table, TableLike};

use crate::{StoreError, schema, whole};

/// The file, in the directory of the settings.
pub(crate) const NAME: &str = "settings.toml";
/// Beside it, those of earlier.
pub(crate) const EARLIER: &str = "settings-earlier";
/// How many earlier files are kept.
const KEPT: usize = 7;

/// The way out of this network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// No other than usual.
    Straight,
    /// Through the proxy with this address.
    Through(Arc<str>),
    /// None: a proxy is meant, and which one cannot be told.
    Blocked,
}

impl Way {
    fn of(settings: &Settings) -> Self {
        settings.desk.proxy.as_deref().map_or(Self::Straight, |it| {
            proxy_address(it).map_or(Self::Blocked, Self::Through)
        })
    }
}

/// What every request is to go through, for the very start of the program: nothing is changed. It
/// is the same that the settings hold once they are open.
pub fn proxy(config: &Path) -> Way {
    let text = match fs::read(config.join(NAME)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Way::Straight,
        Err(_) => Vec::new(),
    };
    let text = String::from_utf8_lossy(&text);
    let settings = match understood(&text) {
        Ok((settings, _)) => settings,
        Err(_) => rescued(&text, &Earlier(config.join(EARLIER))).0,
    };
    Way::of(&settings)
}

/// The settings in a file, and the file.
fn understood(text: &str) -> Result<(Settings, DocumentMut), toml_edit::de::Error> {
    let document = parsed(text)?;
    let settings: Settings = toml_edit::de::from_document(document.clone())?;
    Ok((settings.bounded(), document))
}

fn parsed(text: &str) -> Result<DocumentMut, toml_edit::TomlError> {
    let mut document = text.parse::<DocumentMut>()?;
    // Before there was more than one colour this was a switch.
    if let Some(old) = document.remove("cover_colour")
        && old.as_bool() == Some(true)
        && !document.contains_key("colour")
    {
        document.insert("colour", toml_edit::value("cover"));
    }
    Ok(document)
}

/// What there is to save of a file that cannot be understood: every setting in it that can, if its
/// form is whole, and the usual ones in place of the others. One thing would do harm if it was lost
/// without a word, the proxy. If the file does not name one any more, the one of the latest
/// settings of earlier counts.
fn rescued(text: &str, earlier: &Earlier) -> (Settings, Option<DocumentMut>) {
    let mut document = parsed(text).ok();
    if let Some(document) = &mut document {
        drop_strange(document.as_table_mut(), &|table| {
            toml_edit::de::from_document::<Settings>(DocumentMut::from(table)).is_ok()
        });
    }
    let read = document.clone().map(toml_edit::de::from_document);
    let mut settings: Settings = read.and_then(Result::ok).unwrap_or_default();
    if settings.desk.proxy.is_none() {
        settings.desk.proxy = named_in(text).map(Into::into).or_else(|| {
            let mut all = earlier.all().unwrap_or_default().into_iter();
            all.find_map(|at| earlier.read(at).ok())?.desk.proxy
        });
    }
    (settings.bounded(), document)
}

/// Takes out of a table what does not fit, and nothing beside it. `fits` is asked about a table
/// with a single entry.
fn drop_strange(table: &mut dyn TableLike, fits: &dyn Fn(Table) -> bool) {
    let alone = |name: &str, item: Item| Table::from_iter([(name, item)]);
    let names: Vec<_> = table.iter().map(|(name, _)| name.to_owned()).collect();
    for name in names {
        let Some(item) = table.get_mut(&name) else {
            continue;
        };
        if fits(alone(&name, item.clone())) {
            continue;
        }
        if let Some(inner) = item.as_table_like_mut() {
            drop_strange(inner, &|inner| fits(alone(&name, Item::Table(inner))));
        }
        if !fits(alone(&name, item.clone())) {
            table.remove(&name);
        }
    }
}

/// What stands behind `proxy =` in a file that is not whole.
fn named_in(text: &str) -> Option<&str> {
    let lines = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'));
    lines
        .flat_map(|line| line.split("proxy").skip(1))
        .find_map(|rest| {
            let value = rest.trim_start().strip_prefix('=')?.trim();
            let quote = value.chars().next().filter(|one| "\"'".contains(*one));
            let end: &[char] = if quote.is_some() {
                &['"', '\'']
            } else {
                &['#', ',', '}']
            };
            let value = quote.map_or(value, |_| &value[1..]);
            Some(value.split(end).next().unwrap_or_default().trim())
        })
}

/// The settings of earlier, one file for each time they were kept, named after it.
#[derive(Clone, Debug)]
pub(crate) struct Earlier(pub(crate) PathBuf);

impl Earlier {
    /// Keeps these settings unless they are those that were kept last, and says when any were,
    /// the latest first.
    pub(crate) fn keep(&self, settings: &Settings, now: u64) -> Result<Vec<u64>, StoreError> {
        whole::make_private(&self.0)?;
        let mut all = self.all()?;
        let last = all.first().and_then(|at| self.read(*at).ok());
        if last.as_ref() != Some(settings) {
            // Two of one moment, or a clock that was put back, are still one after the other.
            let now = all.first().map_or(now, |last| now.max(last + 1));
            whole::replace_private(&self.path(now), written(settings)?.to_string().as_bytes())?;
            all.insert(0, now);
        }
        for old in all.drain(KEPT.min(all.len())..) {
            fs::remove_file(self.path(old))?;
        }
        Ok(all)
    }

    /// Those that were kept at a time.
    pub(crate) fn read(&self, at: u64) -> Result<Settings, StoreError> {
        let text = fs::read_to_string(self.path(at))?;
        let settings: Settings = toml_edit::de::from_str(&text)
            .map_err(|error| std::io::Error::other(error.message().to_owned()))?;
        Ok(settings.bounded())
    }

    /// Nothing else in the folder is looked at or removed.
    fn all(&self) -> Result<Vec<u64>, StoreError> {
        let mut all = Vec::new();
        for entry in fs::read_dir(&self.0)? {
            let name = entry?.file_name();
            let digits = name.to_str().and_then(|name| name.strip_suffix(".toml"));
            all.extend(digits.and_then(|digits| digits.parse::<u64>().ok()));
        }
        all.sort_unstable_by(|a, b| b.cmp(a));
        Ok(all)
    }

    fn path(&self, at: u64) -> PathBuf {
        self.0.join(format!("{at}.toml"))
    }
}

fn written(settings: &Settings) -> Result<DocumentMut, StoreError> {
    Ok(toml_edit::ser::to_document(settings)
        .map_err(|error| std::io::Error::other(error.to_string()))?)
}

/// The file as it was read, comments and unknown entries included, so saving changes only the
/// lines whose value changed.
#[derive(Debug)]
pub(crate) struct SettingsFile {
    path: PathBuf,
    document: DocumentMut,
}

impl SettingsFile {
    /// Reads the settings. A file that cannot be understood is renamed, and what can be of it is
    /// used, with the proxy that was meant.
    pub(crate) fn open(
        path: PathBuf,
        earlier: &Earlier,
        trouble: &mut Vec<String>,
    ) -> Result<(Settings, Self), StoreError> {
        let text = match fs::read(&path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error.into()),
        };
        let (settings, file) = match understood(&text) {
            Ok((settings, document)) => (settings, Self { path, document }),
            Err(error) => {
                let aside = schema::set_aside(&path)?;
                let mut said = tr!(
                    "Unreadable settings are kept as {file}.",
                    file = schema::name_of(&aside)
                );
                let (settings, rest) = rescued(&text, earlier);
                let is_whole = rest.is_some();
                let document = rest.unwrap_or_default();
                let mut file = Self { path, document };
                if is_whole || settings.desk.proxy.is_some() {
                    // Kept at once: the next start would find no file.
                    if let Err(error) = file.save(&settings) {
                        let _ = fs::rename(&aside, &file.path);
                        return Err(error);
                    }
                    said.push(' ');
                    said.push_str(if is_whole {
                        tr!("All others stay.")
                    } else {
                        tr!("The proxy stays.")
                    });
                }
                // Last, for a notice shows two lines and cuts the rest.
                let _ = write!(said, " ({})", error.message());
                trouble.push(said);
                (settings, file)
            }
        };
        if Way::of(&settings) == Way::Blocked {
            trouble.push(
                tr!(
                    "The proxy in the settings is no address, so nothing is asked of the internet. Put it right in Settings under Desktop, and start Sung again."
                )
                .to_owned(),
            );
        }
        Ok((settings, file))
    }

    /// Writes what differs. The new file replaces the old one in one step, so there is never
    /// half a file.
    pub(crate) fn save(&mut self, settings: &Settings) -> Result<(), StoreError> {
        let wanted = written(settings)?;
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
        // The way out of this network may hold a password.
        Ok(whole::replace_private(
            &self.path,
            self.document.to_string().as_bytes(),
        )?)
    }
}
