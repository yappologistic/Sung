//! The licences of everything that becomes a part of the program: the crates it is linked from,
//! the font and the icons. Most of them ask that their text goes along with every copy.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, bail};
use serde_json::Value;

/// What is built into the program besides code: whose it is and the files that say so.
const BUNDLED: [(&str, &[&str]); 3] = [
    (
        "Google Sans Flex, the font (SIL Open Font License 1.1)",
        &[
            "crates/sung-assets/fonts/GoogleSansFlex-AUTHORS.txt",
            "crates/sung-assets/fonts/GoogleSansFlex-TRADEMARKS.txt",
            "crates/sung-assets/fonts/GoogleSansFlex-OFL.txt",
        ],
    ),
    (
        "Lucide, the icons (ISC License, some of them MIT License)",
        &["crates/sung-assets/icons/Lucide-LICENSE.txt"],
    ),
    (
        "material-color-utilities, whose rules the colours follow (Apache License 2.0)",
        &[
            "crates/rusty-glass/THIRD_PARTY_NOTICES.md",
            "crates/rusty-glass/LICENSES/Apache-2.0.txt",
        ],
    ),
];
/// How files with a licence or a notice begin.
const NAMES: [&str; 6] = [
    "LICENSE",
    "LICENCE",
    "COPYING",
    "COPYRIGHT",
    "NOTICE",
    "UNLICENSE",
];

/// What Cargo knows about the workspace and all it is built from on this kind of computer.
pub(crate) fn metadata(root: &Path) -> anyhow::Result<Value> {
    let system = if cfg!(windows) {
        "pc-windows-msvc"
    } else if cfg!(target_os = "macos") {
        "apple-darwin"
    } else {
        "unknown-linux-gnu"
    };
    let platform = format!("{}-{system}", std::env::consts::ARCH);
    let program = option_env!("CARGO").unwrap_or("cargo");
    let answer = Command::new(program)
        .current_dir(root)
        .args(["metadata", "--format-version=1", "--locked"])
        .args(["--filter-platform", &platform])
        .output()
        .context("cargo did not start")?;
    if !answer.status.success() {
        bail!("{}", String::from_utf8_lossy(&answer.stderr));
    }
    Ok(serde_json::from_slice(&answer.stdout)?)
}

fn text_of<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value
        .get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The packages that `first` is linked from, itself included. What only runs while it is built
/// or tested is not a part of it.
fn linked<'a>(about: &'a Value, first: &str) -> Vec<&'a Value> {
    let packages: BTreeMap<&str, &Value> = list(about, "packages")
        .iter()
        .map(|package| (text_of(package, "id"), package))
        .collect();
    let nodes: BTreeMap<&str, &Value> = about
        .get("resolve")
        .map_or(&[][..], |resolve| list(resolve, "nodes"))
        .iter()
        .map(|node| (text_of(node, "id"), node))
        .collect();
    let mut open: Vec<&str> = packages
        .iter()
        .filter(|(_, package)| text_of(package, "name") == first)
        .map(|(id, _)| *id)
        .collect();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    while let Some(id) = open.pop() {
        let (true, Some(package)) = (seen.insert(id), packages.get(id)) else {
            continue;
        };
        let runs_in_the_compiler = list(package, "targets")
            .iter()
            .any(|target| list(target, "kind").iter().any(|kind| kind == "proc-macro"));
        if runs_in_the_compiler {
            continue;
        }
        found.push(*package);
        let needs = nodes.get(id).map_or(&[][..], |node| list(node, "deps"));
        open.extend(needs.iter().filter_map(|need| {
            let is_linked = list(need, "dep_kinds")
                .iter()
                .any(|kind| kind.get("kind").is_none_or(Value::is_null));
            is_linked.then(|| text_of(need, "pkg"))
        }));
    }
    found.sort_by_key(|package| (text_of(package, "name"), text_of(package, "version")));
    found
}

/// The files with the licence of the package whose manifest this is. One of several packages in a
/// repository often leaves them to the top of it.
fn files(manifest: &Path) -> Vec<PathBuf> {
    for folder in manifest.ancestors().skip(1) {
        let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let name = name.to_ascii_uppercase();
                path.is_file()
                    && (NAMES.iter().any(|begins| name.starts_with(begins))
                        || name == "THIRD_PARTY_NOTICES.MD")
            })
            .collect();
        // Above the folder that Cargo unpacked there is nothing of this package.
        let is_top = folder.join(".git").exists() || folder.join(".cargo-ok").exists();
        if !found.is_empty() || is_top {
            found.sort();
            return found;
        }
    }
    Vec::new()
}

/// All of them in one text. Packages with the same words share them. What goes along with the
/// program has each licence in a file with its name, in these directories.
pub(crate) fn text<'a>(
    root: &Path,
    about: &Value,
    along: impl IntoIterator<Item = &'a Path>,
) -> anyhow::Result<String> {
    let mut out =
        String::from("Sung is made of the works listed here. Their licences follow, each once.\n");
    let read = |file: &Path| {
        let bytes = std::fs::read(file).with_context(|| format!("reading {}", file.display()))?;
        anyhow::Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
    };
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut bare = Vec::new();
    for package in linked(about, "sung-app") {
        // One without a source is ours.
        if package.get("source").is_none_or(Value::is_null) {
            continue;
        }
        let (name, version) = (text_of(package, "name"), text_of(package, "version"));
        let licence = text_of(package, "license");
        let title = format!("{name} {version}");
        let own = files(Path::new(text_of(package, "manifest_path")));
        if own.is_empty() {
            let from = text_of(package, "repository");
            bare.push(format!("{title} ({licence}), {from}"));
        }
        for file in own {
            texts.entry(read(&file)?).or_default().push(title.clone());
        }
    }
    if texts.is_empty() {
        bail!("no licences were found, although the program is made of many crates");
    }
    if !bare.is_empty() {
        let _ = write!(
            out,
            "\nThese come without a text of their own:\n  {}\n",
            bare.join("\n  ")
        );
    }
    let mut section = |title: &str, words: &str| {
        let line = "=".repeat(78);
        let _ = write!(out, "\n{line}\n{title}\n{line}\n\n{words}\n");
    };
    for (title, sources) in BUNDLED {
        let mut words = Vec::new();
        for source in sources {
            words.push(read(&root.join(source))?);
        }
        section(title, &words.join("\n\n"));
    }
    for (words, titles) in &texts {
        section(&titles.join(", "), words);
    }
    for folder in along {
        let entries = std::fs::read_dir(folder)
            .with_context(|| format!("looking into {}", folder.display()))?;
        let mut files = Vec::new();
        for entry in entries {
            files.push(entry?.path());
        }
        files.sort();
        for file in files {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            section(&format!("{name}, which goes along"), &read(&file)?);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_linked_counts_and_what_only_builds_or_tests_does_not() {
        let package = |name: &str, kind: &str| json!({ "id": name, "name": name, "version": "1", "targets": [{ "kind": [kind] }] });
        let need =
            |name: &str, kind: Value| json!({ "pkg": name, "dep_kinds": [{ "kind": kind }] });
        let about = json!({
            "packages": [
                package("sung-app", "lib"), package("used", "lib"), package("deep", "lib"),
                package("macro", "proc-macro"), package("in-macro", "lib"),
                package("tested", "lib"), package("building", "lib"), package("alone", "lib"),
            ],
            "resolve": { "nodes": [
                { "id": "sung-app", "deps": [
                    need("used", Value::Null), need("macro", Value::Null),
                    need("tested", json!("dev")), need("building", json!("build")),
                ] },
                // A circle, as crates that test each other make one.
                { "id": "used", "deps": [need("deep", Value::Null), need("sung-app", Value::Null)] },
                { "id": "macro", "deps": [need("in-macro", Value::Null)] },
            ] },
        });
        let names: Vec<&str> = linked(&about, "sung-app")
            .iter()
            .map(|package| text_of(package, "name"))
            .collect();
        assert_eq!(names, ["deep", "sung-app", "used"]);
    }

    /// The real thing: what the program is made of right now.
    #[test]
    fn every_part_of_the_program_brings_its_licence() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let about = metadata(root).unwrap();
        let along = tempfile::tempdir().unwrap();
        std::fs::write(along.path().join("ffmpeg"), "Theirs").unwrap();
        let text = text(root, &about, [along.path()]).unwrap();
        assert!(text.contains("ffmpeg, which goes along") && text.ends_with("Theirs\n"));
        let of_system = if cfg!(target_os = "linux") {
            "zbus "
        } else if cfg!(windows) {
            "windows-core "
        } else {
            "objc2-core-audio "
        };
        for part in [
            "rune ",
            of_system,
            "rusqlite ",
            "aws-lc-sys ",
            "Google Sans Flex",
            "Lucide",
            "Copyright 2021, 2022, 2023, 2025 Google LLC",
            "Apache License",
        ] {
            assert!(text.contains(part), "{part} is missing");
        }
        // Tools of the build and of the tests are not in the program.
        for tool in ["bindgen ", "tempfile "] {
            assert!(!text.contains(&format!("\n{tool}")), "{tool} is there");
        }
        // Somebody's own folder has no business in it.
        assert!(!text.contains(env!("CARGO_MANIFEST_DIR")));
    }
}
