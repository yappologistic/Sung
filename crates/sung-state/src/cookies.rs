//! The cookies of the person's browser, for songs that the online catalogue only gives to somebody
//! who is signed in.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use sung_catalog::Catalog;
use sung_language::tr;
use sung_store::Secrets;

use crate::reading;

/// The name of the file among the secrets.
const NAME: &str = "cookies";
/// The most a file may hold. Those of a whole browser are a tenth of it.
const LARGEST: u64 = 2 << 20;
/// Whose cookies are needed. Those of all other sites are not kept.
const SITES: [&str; 2] = ["youtube.com", "google.com"];
/// What a browser writes before the name of the site when scripts may not read a cookie.
const HIDDEN: &str = "#HttpOnly_";

/// The copy that is kept.
#[derive(Debug)]
pub(crate) struct Cookies {
    secrets: Secrets,
    catalog: Arc<Catalog>,
    since: Option<SystemTime>,
}

impl Cookies {
    pub(crate) fn new(secrets: Secrets, catalog: Arc<Catalog>) -> Self {
        let mut cookies = Self {
            secrets,
            catalog,
            since: None,
        };
        cookies.look();
        cookies
    }

    /// When they were brought here, if there are any.
    pub(crate) fn since(&self) -> Option<SystemTime> {
        self.since
    }

    fn look(&mut self) {
        let file = self.secrets.file(NAME);
        self.since = std::fs::metadata(&file)
            .and_then(|about| about.modified())
            .ok();
        self.catalog.use_cookies(self.since.map(|at| (file, at)));
    }

    /// Keeps what [`read`] returned, in place of what was there.
    pub(crate) fn take(&mut self, text: &str) -> Result<(), String> {
        let done = self.secrets.keep(NAME, text);
        self.look();
        done.map_err(|error| tr!("The cookies cannot be saved: {error}", error))
    }

    pub(crate) fn forget(&mut self) -> Result<(), String> {
        let done = self.secrets.lose(NAME);
        self.look();
        done.map_err(|error| tr!("The cookies cannot be removed: {error}", error))
    }
}

/// The cookies in a file that are needed, or why there are none, as the end of a sentence.
pub(crate) fn read(path: &Path) -> Result<String, String> {
    let bytes = reading::read(path, LARGEST).map_err(|error| error.to_string())?;
    let bytes = bytes.ok_or(tr!("the file is larger than 2 MB"))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut out = "# Netscape HTTP Cookie File\n".to_owned();
    let (mut is_known, mut is_any) = (false, false);
    for line in text.lines() {
        let Some(site) = site(line) else {
            continue;
        };
        is_known = true;
        let is_it = |name: &&str| {
            let before = site.strip_suffix(*name);
            before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
        };
        if SITES.iter().any(is_it) {
            is_any = true;
            out.push_str(line);
            out.push('\n');
        }
    }
    if is_any {
        Ok(out)
    } else if is_known {
        Err(tr!("there are none of YouTube in the file").to_owned())
    } else {
        Err(tr!("the file is not in the format of Netscape, often called cookies.txt").to_owned())
    }
}

/// The site a line has a cookie of, if it is one: seven parts with a tab between them.
fn site(line: &str) -> Option<&str> {
    let line = line.strip_prefix(HIDDEN).unwrap_or(line);
    let parts: Vec<_> = line.split('\t').collect();
    let [site, wide, path, secure, until, name, _] = *parts else {
        return None;
    };
    let is_choice = |part: &str| matches!(part, "TRUE" | "FALSE");
    let is_time = until.split('.').count() <= 2
        && until
            .bytes()
            .all(|letter| letter.is_ascii_digit() || letter == b'.');
    let is_one = !site.starts_with('#')
        && is_choice(wide)
        && is_choice(secure)
        && path.starts_with('/')
        && is_time
        && !name.is_empty();
    is_one.then_some(site)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &[u8]) -> Result<String, String> {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("file");
        std::fs::write(&file, text).unwrap();
        read(&file)
    }

    #[test]
    fn only_the_cookies_that_are_needed_are_taken() {
        let ours = [
            ".youtube.com\tTRUE\t/\tTRUE\t1800000000\tSID\tword",
            "#HttpOnly_.google.com\tTRUE\t/\tFALSE\t0\tHSID\tword two",
            "music.youtube.com\tFALSE\t/\tTRUE\t1800000000.5\tA\t",
        ];
        let others = [
            "# a remark",
            "",
            ".bank.example\tTRUE\t/\tTRUE\t1800000000\tSID\tword",
            ".notyoutube.com\tTRUE\t/\tTRUE\t1800000000\tSID\tword",
            ".youtube.com.example\tTRUE\t/\tTRUE\t1800000000\tSID\tword",
            ".youtube.com\tTRUE\t/\tTRUE\tsoon\tSID\tword",
            ".youtube.com TRUE / TRUE 1800000000 SID word",
        ];
        let text = [others.as_slice(), &ours, &others].concat().join("\r\n");
        let wanted = format!("# Netscape HTTP Cookie File\n{}\n", ours.join("\n"));
        assert_eq!(of(text.as_bytes()).unwrap(), wanted);
        let why = of(others.join("\n").as_bytes()).unwrap_err();
        assert!(why.contains("none of YouTube"), "{why}");
    }

    #[test]
    fn what_is_no_such_file_is_refused() {
        for text in [
            &b"[{\"domain\": \".youtube.com\"}]"[..],
            b"",
            b"\xff\xfe\0\t\t\t\t\t\t",
        ] {
            let why = of(text).unwrap_err();
            assert!(why.contains("Netscape"), "{why}");
        }
        let line = b".youtube.com\tTRUE\t/\tTRUE\t1800000000\tSID\tword\n";
        let why = of(&line.repeat((2 << 20) / line.len() + 1)).unwrap_err();
        assert!(why.contains("2 MB"), "{why}");
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(read(folder).unwrap_err().contains("not a file"));
        assert!(read(Path::new("/no/such")).is_err());
    }
}
