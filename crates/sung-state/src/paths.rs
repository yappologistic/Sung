//! Where the engine keeps its files.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The directory under each of the desktop's base directories. Not the C++ version's `Sung`, so
/// both can be installed.
const NAME: &str = "sung-next";

/// The three directories the engine writes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// For `settings.toml`.
    pub config: PathBuf,
    /// For the library: what cannot be fetched again.
    pub data: PathBuf,
    /// For what can.
    pub cache: PathBuf,
}

impl Paths {
    /// Finds them as the XDG Base Directory Specification says, or all three under
    /// `SUNG_NEXT_HOME` when that is set, for tests and trial runs. `var` looks up an environment
    /// variable. `None` when there is no home directory either.
    pub fn find(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let set = |name: &str| {
            var(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        if let Some(home) = set("SUNG_NEXT_HOME") {
            return Some(Self::under(&home));
        }
        let base = |name: &str, fallback: &str| {
            // The specification: a relative path is invalid and to be ignored.
            set(name)
                .filter(|path| path.is_absolute())
                .or_else(|| Some(set("HOME")?.join(fallback)))
                .map(|path| path.join(NAME))
        };
        Some(Self {
            config: base("XDG_CONFIG_HOME", ".config")?,
            data: base("XDG_DATA_HOME", ".local/share")?,
            cache: base("XDG_CACHE_HOME", ".cache")?,
        })
    }

    /// All three under one directory.
    pub fn under(home: &Path) -> Self {
        let place = |kind: &str| home.join(kind).join(NAME);
        Self {
            config: place("config"),
            data: place("data"),
            cache: place("cache"),
        }
    }

    /// Where the C++ version keeps its library: `Sung/sung` in the same base directory.
    pub(crate) fn old_library(&self) -> PathBuf {
        self.data.with_file_name("Sung").join("sung")
    }

    /// Where Noctalia writes its palette for other programs.
    pub(crate) fn palette(&self) -> PathBuf {
        let schemes = self.data.with_file_name("color-schemes");
        schemes.join("noctalia.colors")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(vars: &[(&str, &str)]) -> Option<Paths> {
        Paths::find(|name| {
            let (_, value) = vars.iter().find(|(key, _)| *key == name)?;
            Some(value.into())
        })
    }

    #[test]
    fn the_desktop_decides() {
        let paths = find(&[
            ("HOME", "/home/a"),
            ("XDG_DATA_HOME", "/data"),
            ("XDG_CACHE_HOME", "relative"),
            ("XDG_CONFIG_HOME", ""),
        ])
        .unwrap();
        assert_eq!(paths.config, Path::new("/home/a/.config/sung-next"));
        assert_eq!(paths.data, Path::new("/data/sung-next"));
        assert_eq!(paths.cache, Path::new("/home/a/.cache/sung-next"));
        assert_eq!(paths.old_library(), Path::new("/data/Sung/sung"));
        assert_eq!(find(&[]), None);
    }

    #[test]
    fn one_directory_can_hold_all() {
        let paths = find(&[("HOME", "/home/a"), ("SUNG_NEXT_HOME", "/try")]).unwrap();
        assert_eq!(paths, Paths::under(Path::new("/try")));
        assert_eq!(paths.cache, Path::new("/try/cache/sung-next"));
    }
}
