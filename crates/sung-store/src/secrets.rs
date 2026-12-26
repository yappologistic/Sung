//! What lets us in elsewhere: tokens and passwords.

use std::fs::{DirBuilder, Permissions};
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::{StoreError, whole};

/// Small files that only their owner can read, one for each place that wants a secret. They are
/// apart from the library and the settings, so that a copy of those gives nothing away.
#[derive(Clone, Debug)]
pub struct Secrets {
    directory: PathBuf,
}

impl Secrets {
    /// Those under a data directory. Nothing is made before there is a secret.
    pub fn under(data: &Path) -> Self {
        let directory = data.join("secrets");
        Self { directory }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name).with_extension("json")
    }

    /// Where [`Self::keep`] puts something, for a program that reads it itself. There may be
    /// nothing.
    pub fn file(&self, name: &str) -> PathBuf {
        self.directory.join(name).with_extension("txt")
    }

    /// What is kept under a name. A file that cannot be read or understood counts as none: the
    /// secret has to be typed again.
    pub fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = std::fs::read(self.path(name)).ok()?;
        serde_json::from_slice(&text).ok()
    }

    /// Keeps something in place of what was there. Nobody else can read it at any moment, and
    /// there is never half a file.
    pub fn write<T: Serialize>(&self, name: &str, secret: &T) -> Result<(), StoreError> {
        self.put(&self.path(name), &serde_json::to_vec(secret)?)
    }

    /// Keeps a text as it is, in the way of [`Self::write`].
    pub fn keep(&self, name: &str, text: &str) -> Result<(), StoreError> {
        self.put(&self.file(name), text.as_bytes())
    }

    /// Forgets what [`Self::keep`] put there, if anything.
    pub fn lose(&self, name: &str) -> Result<(), StoreError> {
        Ok(whole::forget(&self.file(name))?)
    }

    fn put(&self, path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.directory)?;
        // It may be from before, or from a copy that lost this.
        std::fs::set_permissions(&self.directory, Permissions::from_mode(0o700))?;
        Ok(whole::replace(path, bytes, whole::PRIVATE)?)
    }

    /// Forgets what is kept under a name, if anything.
    pub fn forget(&self, name: &str) -> Result<(), StoreError> {
        Ok(whole::forget(&self.path(name))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn only_the_owner_can_read_a_secret() {
        let home = tempfile::tempdir().unwrap();
        let secrets = Secrets::under(home.path());
        assert_eq!(secrets.read::<String>("a"), None);
        // Both were left there open to everybody.
        let directory = home.path().join("secrets");
        std::fs::create_dir(&directory).unwrap();
        std::fs::set_permissions(&directory, Permissions::from_mode(0o755)).unwrap();
        std::fs::write(directory.join(".a.json.sung-part"), "half").unwrap();
        std::fs::write(directory.join("a.json"), "\"old\"").unwrap();
        secrets.write("a", &"new").unwrap();
        assert_eq!(secrets.read::<String>("a").as_deref(), Some("new"));
        assert_eq!(mode(&directory), 0o700);
        assert_eq!(mode(&directory.join("a.json")), 0o600);
        let left = std::fs::read_dir(&directory).unwrap().count();
        assert_eq!(left, 1);
        secrets.keep("a", "as it is").unwrap();
        assert_eq!(
            std::fs::read_to_string(secrets.file("a")).unwrap(),
            "as it is"
        );
        assert_eq!(mode(&secrets.file("a")), 0o600);
        let half = directory.join(".a.txt.sung-part");
        std::fs::write(&half, "half").unwrap();
        secrets.lose("a").unwrap();
        assert!(!half.exists(), "a part of the secret is left");
        assert!(!secrets.file("a").exists() && directory.join("a.json").exists());
    }

    #[test]
    fn a_secret_that_makes_no_sense_is_none() {
        let home = tempfile::tempdir().unwrap();
        let secrets = Secrets::under(home.path());
        secrets.write("a", &[1, 2]).unwrap();
        assert_eq!(secrets.read::<String>("a"), None);
        secrets.forget("a").unwrap();
        secrets.forget("a").unwrap();
        assert_eq!(secrets.read::<Vec<u8>>("a"), None);
    }
}
