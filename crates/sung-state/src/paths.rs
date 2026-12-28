//! Where the engine keeps its files.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The directory under each of the desktop's base directories on Linux. Not the C++ version's
/// `Sung`, so both can be installed.
const NAME: &str = "sung-next";
/// The same elsewhere, where there never was another.
#[cfg(not(target_os = "linux"))]
const PLAIN_NAME: &str = "Sung";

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
    /// Finds them where the system wants them, or all three under `SUNG_NEXT_HOME` when that is set,
    /// for tests and trial runs. `var` looks up an environment variable. `None` when there is no
    /// home directory either.
    pub fn find(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let set = |name: &str| {
            var(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        if let Some(home) = set("SUNG_NEXT_HOME") {
            return Some(Self::under(&home));
        }
        Self::of_system(set)
    }

    /// As the XDG Base Directory Specification says.
    #[cfg(target_os = "linux")]
    fn of_system(set: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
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

    /// As Apple's File System Programming Guide says.
    #[cfg(target_os = "macos")]
    fn of_system(set: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        let library = set("HOME")?.join("Library");
        let support = library.join("Application Support").join(PLAIN_NAME);
        Some(Self {
            config: support.clone(),
            data: support,
            cache: library.join("Caches").join(PLAIN_NAME),
        })
    }

    /// What belongs to the person goes from one computer of a company to the next with them, and
    /// what can be fetched again stays where it is.
    #[cfg(windows)]
    fn of_system(set: impl Fn(&str) -> Option<PathBuf>) -> Option<Self> {
        let roaming = set("APPDATA")?.join(PLAIN_NAME);
        Some(Self {
            config: roaming.clone(),
            data: roaming,
            cache: set("LOCALAPPDATA")?.join(PLAIN_NAME),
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

    /// Where the C++ version keeps its library: `Sung/sung` in the same base directory. It was for
    /// Linux.
    pub(crate) fn old_library(&self) -> Option<PathBuf> {
        cfg!(target_os = "linux").then(|| self.data.with_file_name("Sung").join("sung"))
    }

    /// Where Noctalia, a desktop for Linux, writes its palette for other programs.
    pub(crate) fn palette(&self) -> Option<PathBuf> {
        cfg!(target_os = "linux").then(|| {
            let schemes = self.data.with_file_name("color-schemes");
            schemes.join("noctalia.colors")
        })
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

    #[cfg(target_os = "linux")]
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
        let old = paths.old_library().unwrap();
        assert_eq!(old, Path::new("/data/Sung/sung"));
        assert_eq!(find(&[]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_library_folder_has_all() {
        let paths = find(&[("HOME", "/Users/a"), ("XDG_DATA_HOME", "/data")]).unwrap();
        let support = Path::new("/Users/a/Library/Application Support/Sung");
        assert_eq!(paths.config, support);
        assert_eq!(paths.data, support);
        assert_eq!(paths.cache, Path::new("/Users/a/Library/Caches/Sung"));
        assert_eq!((paths.old_library(), paths.palette()), (None, None));
        assert_eq!(find(&[]), None);
    }

    #[cfg(windows)]
    #[test]
    fn what_can_be_fetched_again_stays_on_this_computer() {
        let roaming = r"C:\Users\a\AppData\Roaming";
        let local = r"C:\Users\a\AppData\Local";
        let paths = find(&[("APPDATA", roaming), ("LOCALAPPDATA", local)]).unwrap();
        assert_eq!(paths.config, Path::new(roaming).join("Sung"));
        assert_eq!(paths.data, paths.config);
        assert_eq!(paths.cache, Path::new(local).join("Sung"));
        assert_eq!((paths.old_library(), paths.palette()), (None, None));
        assert_eq!(find(&[("HOME", "/home/a")]), None);
    }

    #[test]
    fn one_directory_can_hold_all() {
        let paths = find(&[("HOME", "/home/a"), ("SUNG_NEXT_HOME", "/try")]).unwrap();
        assert_eq!(paths, Paths::under(Path::new("/try")));
        assert_eq!(paths.cache, Path::new("/try/cache").join("sung-next"));
    }
}
