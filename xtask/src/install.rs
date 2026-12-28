//! `cargo xtask install` and `cargo xtask uninstall`: the program and what the desktop reads
//! about it, put in place and taken away again.
//!
//! The places are those of the [Desktop Entry], [Icon Theme] and [AppStream] specifications,
//! under one prefix. Every file has `sung-next` in its path, as the program's settings and
//! library do, so the older program of the same name can stay installed beside this one. Only
//! what [`files`] lists is ever written or removed.
//!
//! [Desktop Entry]: https://specifications.freedesktop.org/desktop-entry/latest/
//! [Icon Theme]: https://specifications.freedesktop.org/icon-theme/latest/
//! [AppStream]: https://www.freedesktop.org/software/appstream/docs/

use std::ffi::OsStr;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context as _, bail};
use serde_json::Value;

use crate::{licences, packaging, report};

/// The name of the program once it is installed.
pub(crate) const PROGRAM: &str = "sung-next";
/// What Cargo builds it as.
const BUILT: &str = "sung-rs";
/// The sizes the icon is there in as a picture. The Icon Theme Specification asks for 48 at
/// least, and shells show 256 in their lists of programs.
const SIZES: [u16; 2] = [48, 256];
/// The one folder that is ours alone, and goes with the last file in it.
const OWN_FOLDER: &str = "share/licenses/sung-next";

/// Where everything goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    /// Where the files will be when the program runs.
    prefix: PathBuf,
    /// Put before it for now, by whoever makes a package.
    staging: Option<PathBuf>,
}

impl Target {
    /// Reads `[--prefix DIR] [--destdir DIR]`. The prefix is `~/.local` unless it is given.
    pub(crate) fn read(arguments: &[String], home: Option<PathBuf>) -> anyhow::Result<Self> {
        let (mut prefix, mut staging) = (None, None);
        let mut rest = arguments.iter();
        while let Some(argument) = rest.next() {
            let (name, value) = match argument.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (argument.as_str(), None),
            };
            let place = match name {
                "--prefix" => &mut prefix,
                "--destdir" => &mut staging,
                _ => bail!("`{argument}` means nothing here: only --prefix and --destdir do"),
            };
            let value = value.or_else(|| rest.next().map(String::as_str));
            let folder = PathBuf::from(value.with_context(|| format!("{name} needs a folder"))?);
            // Anything else would depend on where this is run, or not be what a shell makes of it.
            let is_plain = |part| matches!(part, Component::RootDir | Component::Normal(_));
            if !folder.is_absolute() || !folder.components().all(is_plain) {
                bail!("{name} needs a full path, not `{}`", folder.display());
            }
            *place = Some(folder);
        }
        let prefix = match prefix {
            Some(prefix) => prefix,
            None => home
                .context("there is no home directory, so --prefix is needed")?
                .join(".local"),
        };
        Ok(Self { prefix, staging })
    }

    /// Where a file of the prefix is written to now.
    fn place(&self, file: &str) -> PathBuf {
        let there = self.prefix.join(file);
        match &self.staging {
            Some(staging) => staging.join(there.strip_prefix("/").unwrap_or(&there)),
            None => there,
        }
    }
}

/// One file of the installed program.
struct File {
    /// Its path under the prefix.
    to: String,
    /// What is in it.
    from: Contents,
}

/// Where the contents of a file come from.
enum Contents {
    /// The program as it was built.
    Program,
    /// A file of the repository.
    Copy(String),
    /// The desktop entry, which has to say where the program is.
    Entry,
    /// The licences of everything that is part of the program.
    Licences,
}

/// Every file there is.
fn files() -> Vec<File> {
    let id = packaging::ID;
    let copy = |from: String, to: String| File {
        to,
        from: Contents::Copy(from),
    };
    let ours = |name: &str| format!("packaging/{name}");
    let icon = |size: &str, name: &str| {
        copy(
            ours(name),
            format!("share/icons/hicolor/{size}/apps/{name}"),
        )
    };
    let mut files = vec![
        File {
            to: format!("bin/{PROGRAM}"),
            from: Contents::Program,
        },
        File {
            to: format!("share/applications/{id}.desktop"),
            from: Contents::Entry,
        },
        copy(
            ours(&format!("{id}.metainfo.xml")),
            format!("share/metainfo/{id}.metainfo.xml"),
        ),
        icon("scalable", &format!("{id}.svg")),
        icon("symbolic", &format!("{id}-symbolic.svg")),
        copy("LICENSE".to_owned(), format!("{OWN_FOLDER}/LICENSE")),
        File {
            to: format!("{OWN_FOLDER}/THIRD-PARTY.txt"),
            from: Contents::Licences,
        },
    ];
    // Panels that cannot draw the other kind take these.
    for size in SIZES {
        files.push(copy(
            ours(&format!("{id}-{size}.png")),
            format!("share/icons/hicolor/{size}x{size}/apps/{id}.png"),
        ));
    }
    files
}

/// Builds the program and puts everything in place. Says what it wrote.
pub(crate) fn install(root: &Path, target: &Target) -> anyhow::Result<()> {
    if !crate::cargo(
        root,
        &["build", "--release", "--locked"],
        &["-p", "sung-app"],
        &[],
        None,
    )? {
        bail!("the program was not built");
    }
    let about = licences::metadata(root)?;
    let built = about.get("target_directory").and_then(Value::as_str);
    let built = built.context("cargo does not say where it builds")?;
    let built = Path::new(built).join("release").join(BUILT);
    let licences = licences::text(root, &about, [])?;
    write_all(root, target, &built, &licences)
}

/// Everything after the build.
fn write_all(root: &Path, target: &Target, built: &Path, licences: &str) -> anyhow::Result<()> {
    let read =
        |file: &Path| std::fs::read(file).with_context(|| format!("reading {}", file.display()));
    // All of it is read before anything is written, so that nothing is half installed because a
    // file is missing.
    let mut ready = Vec::new();
    for file in files() {
        let contents = match &file.from {
            Contents::Program => read(built)?,
            Contents::Copy(from) => read(&root.join(from))?,
            Contents::Entry => {
                let entry = root.join(format!("packaging/{}.desktop", packaging::ID));
                let entry = String::from_utf8(read(&entry)?)?;
                located(&entry, &target.prefix.join("bin").join(PROGRAM))?.into_bytes()
            }
            Contents::Licences => licences.as_bytes().to_vec(),
        };
        let mode = if matches!(file.from, Contents::Program) {
            0o755
        } else {
            0o644
        };
        ready.push((target.place(&file.to), contents, mode));
    }
    for (place, contents, mode) in ready {
        write(&place, &contents, mode).with_context(|| format!("writing {}", place.display()))?;
        report(&format!("wrote {}", place.display()));
    }
    Ok(())
}

/// Replaces a file in one step: the program may be running from it.
fn write(place: &Path, contents: &[u8], mode: u32) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let folder = place.parent().context("no folder")?;
    std::fs::create_dir_all(folder)?;
    let (part, mut file) = beside(folder, place.file_name().context("no name")?)?;
    let written = (|| {
        file.write_all(contents)?;
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        std::fs::rename(&part, place)
    })();
    if written.is_err() {
        // Nothing else would ever take it away.
        let _ = std::fs::remove_file(&part);
    }
    Ok(written?)
}

/// A new file next to where `name` will be. What is there already is somebody else's, or was left
/// by a run that was cut off, and stays.
fn beside(folder: &Path, name: &OsStr) -> std::io::Result<(PathBuf, std::fs::File)> {
    let mut last = std::io::ErrorKind::AlreadyExists.into();
    for i in 0..100 {
        let mut part = name.to_owned();
        part.push(format!(".part{i}"));
        let part = folder.join(part);
        match std::fs::File::create_new(&part) {
            Ok(file) => return Ok((part, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => last = error,
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

/// Takes away what [`install`] wrote. The library, the settings and the kept songs stay.
pub(crate) fn uninstall(target: &Target) -> anyhow::Result<()> {
    for file in files() {
        let place = target.place(&file.to);
        match std::fs::remove_file(&place) {
            Ok(()) => report(&format!("removed {}", place.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| format!("removing {}", place.display()));
            }
        }
    }
    // Fails when somebody else has put something there, and then it stays.
    let _ = std::fs::remove_dir(target.place(OWN_FOLDER));
    Ok(())
}

/// The desktop entry with the full path of the program: `~/.local/bin` is often missing from the
/// `PATH` a desktop starts programs with.
fn located(entry: &str, program: &Path) -> anyhow::Result<String> {
    let program = quoted(program)?;
    let mut out = String::with_capacity(entry.len() + 128);
    for line in entry.lines() {
        match line
            .strip_prefix("Exec=")
            .and_then(|exec| exec.strip_prefix(PROGRAM))
        {
            Some(arguments) => {
                out.push_str("Exec=");
                out.push_str(&program);
                out.push_str(arguments);
            }
            None => out.push_str(line),
        }
        out.push('\n');
    }
    Ok(out)
}

/// A path as the first word of `Exec`, after the specification's section on that key.
fn quoted(program: &Path) -> anyhow::Result<String> {
    /// "Reserved characters": with one of these the word has to be in quotes.
    const RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";
    let path = program.to_str().context("the path is not valid UTF-8")?;
    // "may not contain the equal sign", and a line of the file has no room for the others.
    if path.contains(|c: char| c == '=' || c.is_control()) {
        bail!("a desktop entry cannot name `{path}`");
    }
    // A percent sign would begin a field code.
    let path = path.replace('%', "%%");
    if !path.contains(|c| RESERVED.contains(c)) {
        return Ok(path);
    }
    let mut word = String::from("\"");
    for c in path.chars() {
        // Two rules one after the other: that of the quotes, and that of strings, for which a
        // backslash is written twice.
        match c {
            '\\' => word.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                word.push_str("\\\\");
                word.push(c);
            }
            _ => word.push(c),
        }
    }
    word.push('"');
    Ok(word)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
    }

    fn target(arguments: &[&str]) -> anyhow::Result<Target> {
        let arguments: Vec<String> = arguments.iter().map(ToString::to_string).collect();
        Target::read(&arguments, Some("/home/a".into()))
    }

    /// Every file under `folder`, with what is in it.
    fn tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![folder.to_path_buf()];
        while let Some(at) = folders.pop() {
            for entry in std::fs::read_dir(at).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    found.insert(path.clone(), std::fs::read(path).unwrap());
                }
            }
        }
        found
    }

    #[test]
    fn it_goes_where_it_is_told_and_nowhere_unclear() {
        let plain = target(&[]).unwrap();
        assert_eq!(plain.place("bin/a"), Path::new("/home/a/.local/bin/a"));
        for arguments in [
            ["--prefix", "/usr", "--destdir", "/tmp/package"].as_slice(),
            &["--destdir=/tmp/package", "--prefix=/usr"],
        ] {
            let staged = target(arguments).unwrap();
            assert_eq!(staged.place("bin/a"), Path::new("/tmp/package/usr/bin/a"));
            assert_eq!(staged.prefix, Path::new("/usr"));
        }
        for wrong in [
            ["--prefix"].as_slice(),
            &["--prefix", "usr"],
            &["--prefix=~/.local"],
            &["--prefix", "/usr/../etc"],
            &["--force"],
            &["/usr"],
        ] {
            assert!(target(wrong).is_err(), "{wrong:?}");
        }
        assert!(Target::read(&[], None).is_err());
    }

    /// The older program has the public name, so not one path may be without the new one.
    #[test]
    fn nothing_it_writes_could_belong_to_the_older_program() {
        let files = files();
        for file in &files {
            assert!(file.to.contains(PROGRAM), "{}", file.to);
        }
        let mut places: Vec<_> = files.iter().map(|file| &file.to).collect();
        places.sort();
        places.dedup();
        assert_eq!(places.len(), files.len(), "two files in one place");
    }

    #[test]
    fn what_is_installed_is_all_there_and_all_goes_and_nothing_else_does() {
        let folder = tempfile::tempdir().unwrap();
        let prefix = folder.path().join("a b/$pre%fix");
        let target = Target {
            prefix: prefix.clone(),
            staging: None,
        };
        // Somebody else's, in the same folders.
        let others = [
            "bin/sung",
            "share/applications/sung.desktop",
            "share/icons/hicolor/scalable/apps/sung.svg",
            // Named as a file is while it is written.
            "bin/sung-next.part",
            "bin/sung-next.part0",
            "bin/sung-next.part1",
        ];
        for other in others {
            let other = prefix.join(other);
            std::fs::create_dir_all(other.parent().unwrap()).unwrap();
            std::fs::write(other, "theirs").unwrap();
        }
        let before = tree(folder.path());
        let built = folder.path().join("built");
        std::fs::write(&built, "program").unwrap();
        // Twice: the second time over the first.
        for _ in 0..2 {
            write_all(root(), &target, &built, "all of them").unwrap();
        }
        std::fs::remove_file(&built).unwrap();
        let after = tree(folder.path());
        let wanted: Vec<PathBuf> = files().iter().map(|file| prefix.join(&file.to)).collect();
        for (path, contents) in &after {
            assert!(!contents.is_empty(), "{}", path.display());
            let known = wanted.contains(path) || before.get(path) == Some(contents);
            assert!(known, "{} was not listed", path.display());
        }
        assert_eq!(after.len(), before.len() + wanted.len());
        let mode = |file: &Path| {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::metadata(file).unwrap().permissions().mode() & 0o777
        };
        for file in &wanted {
            let wanted = if file.ends_with("bin/sung-next") {
                0o755
            } else {
                0o644
            };
            assert_eq!(mode(file), wanted, "{}", file.display());
        }

        uninstall(&target).unwrap();
        assert_eq!(tree(folder.path()), before);
        assert!(!prefix.join(OWN_FOLDER).exists());
        uninstall(&target).unwrap();
    }

    #[test]
    fn nothing_is_written_when_something_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        let target = Target {
            prefix: folder.path().to_path_buf(),
            staging: None,
        };
        assert!(write_all(root(), &target, Path::new("/none"), "").is_err());
        assert!(tree(folder.path()).is_empty());
    }

    /// Undoes what a launcher undoes: the rule for strings, then that of the quotes, then that of
    /// field codes.
    fn launched(word: &str) -> String {
        let halves = |text: &str| {
            let mut out = String::new();
            let mut letters = text.chars();
            while let Some(c) = letters.next() {
                out.push(if c == '\\' {
                    letters.next().unwrap()
                } else {
                    c
                });
            }
            out
        };
        let word = halves(word);
        let word = match word.strip_prefix('"') {
            Some(inside) => halves(inside.strip_suffix('"').unwrap()),
            None => word,
        };
        word.replace("%%", "%")
    }

    #[test]
    fn a_launcher_finds_the_program_wherever_it_is() {
        for path in [
            "/usr/bin/sung-next",
            "/home/a b/bin/sung-next",
            "/home/$HOME`x`/\"quoted\"/bin/sung-next",
            "/home/back\\slash/50%/bin/sung-next",
            "/home/it's (mine) & yours/bin/sung-next",
        ] {
            let word = quoted(Path::new(path)).unwrap();
            assert_eq!(launched(&word), path, "{word}");
        }
        assert_eq!(quoted(Path::new("/usr/bin/a")).unwrap(), "/usr/bin/a");
        // The example of the specification: a dollar sign in quotes is `\\$` in the file.
        assert_eq!(quoted(Path::new("/$a")).unwrap(), r#""/\\$a""#);
        assert!(quoted(Path::new("/a=b")).is_err());
        assert!(quoted(Path::new("/a\nb")).is_err());
        let entry = "Name=sung-next\nExec=sung-next %u\nExec=sung-next --next\n";
        assert_eq!(
            located(entry, Path::new("/x/sung-next")).unwrap(),
            "Name=sung-next\nExec=/x/sung-next %u\nExec=/x/sung-next --next\n"
        );
    }
}
