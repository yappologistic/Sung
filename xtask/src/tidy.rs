//! `cargo xtask tidy`: repository rules the compiler and Clippy cannot check.
//!
//! 1. Every member inherits the workspace lints (`[lints] workspace = true` and nothing else).
//! 2. Every dependency is taken from `[workspace.dependencies]` (`foo.workspace = true`).
//! 3. Internal dependencies follow the crate graph in [`ALLOWED`]. `sung-testkit` is only ever
//!    a dev-dependency, and `rusty-glass` depends on nothing of ours, so it can move to a
//!    repository of its own.
//! 4. Literal colours and literal sizes appear only in `sung-theme` and `rusty-glass`, outside
//!    tests and examples. Zero is not a size.
//! 5. Only `sung-process` starts programs, outside tests and examples, because it is what ends
//!    them when their owner goes away.
//! 6. Every source file is named by a `mod` line in the file above it. The compiler never sees one
//!    that is not, and the tests in it never run.
//! 7. Nothing is made soft by the graphics card. What it needs for that is made the first time it is
//!    drawn, and the window stands still for more than a second meanwhile. Soft pictures come from
//!    `sung-theme`, soft light is a gradient.
//! 8. No shader keeps an array of its own. Read by a changing index it lies in the card's memory and
//!    not in its registers, and one in the glass took longer than all else in a picture together.
//!
//! Each rule is a function over file contents, so the tests can feed it violations.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use toml::{Table, Value};

/// Our own crates each member may depend on.
const ALLOWED: &[(&str, &[&str])] = &[
    ("rusty-glass", &[]),
    ("sung-model", &[]),
    ("sung-process", &[]),
    ("sung-net", &[]),
    ("sung-store", &["sung-model"]),
    ("sung-catalog", &["sung-model", "sung-net", "sung-process"]),
    ("sung-audio", &["sung-process"]),
    ("sung-lyrics", &["sung-model", "sung-net"]),
    ("sung-cider", &["sung-model", "sung-net"]),
    ("sung-server", &["sung-model", "sung-net"]),
    ("sung-files", &["sung-model", "sung-process", "sung-audio"]),
    ("sung-covers", &["sung-model", "sung-net", "sung-process"]),
    (
        "sung-state",
        &[
            "sung-model",
            "sung-process",
            "sung-net",
            "sung-store",
            "sung-catalog",
            "sung-audio",
            "sung-lyrics",
            "sung-cider",
            "sung-server",
            "sung-covers",
            "sung-files",
        ],
    ),
    ("sung-desktop", &["sung-model"]),
    ("sung-assets", &[]),
    ("sung-theme", &["sung-assets"]),
    ("sung-ui", &["sung-theme", "sung-assets", "rusty-glass"]),
    (
        "sung-app",
        &[
            "sung-model",
            "sung-state",
            "sung-desktop",
            "sung-ui",
            "sung-theme",
            "sung-assets",
            "rusty-glass",
        ],
    ),
    ("sung-testkit", &["sung-model"]),
    ("xtask", &[]),
];

const TESTKIT: &str = "sung-testkit";
/// Crates that define tokens, and so may write numbers and colours.
const TOKEN_CRATES: &[&str] = &["crates/sung-theme/", "crates/rusty-glass/"];
/// Crates that may start programs. The testkit only runs in tests, and starts one of them again by
/// itself to measure it.
const PROCESS_CRATES: &[&str] = &["crates/sung-process/", "crates/sung-testkit/"];
/// Element builders whose arguments are lengths in points.
const LENGTHS: &[&str] = &[
    ".w(",
    ".h(",
    ".size(",
    ".gap(",
    ".padding(",
    ".px(",
    ".py(",
    ".pt(",
    ".pb(",
    ".pl(",
    ".pr(",
    ".radius(",
    ".min_w(",
    ".max_w(",
    ".min_h(",
    ".max_h(",
];
const COLOURS: &[&str] = &["oklch(", "oklcha(", "hex(\"", "rgb(0x", "rgba(0x"];

/// Runs every check over the tree at `root` and returns the problems found, one line each.
pub(crate) fn check(root: &Path) -> anyhow::Result<Vec<String>> {
    let mut problems = Vec::new();
    let crates = root.join("crates");
    let mut manifests = vec![root.join("xtask/Cargo.toml")];
    for entry in
        std::fs::read_dir(&crates).with_context(|| format!("reading {}", crates.display()))?
    {
        let manifest = entry?.path().join("Cargo.toml");
        if manifest.exists() {
            manifests.push(manifest);
        }
    }
    manifests.sort();
    for manifest in manifests {
        let text = std::fs::read_to_string(&manifest)
            .with_context(|| format!("reading {}", manifest.display()))?;
        check_manifest(&shown(root, &manifest), &text, &mut problems)?;
    }
    let mut files = Vec::new();
    files_with("rs", &crates, &mut files)?;
    files.sort();
    for file in &files {
        let name = shown(root, file);
        if let Some(module) = module(file) {
            let above = module.above.iter().filter(|above| above.exists());
            let above: Result<Vec<String>, _> = above.map(std::fs::read_to_string).collect();
            let above = above.with_context(|| format!("reading what is above {name}"))?;
            if !above.iter().any(|text| names(text, &module.name)) {
                problems.push(format!(
                    "{name}: no `mod` line names it, so it is never built"
                ));
            }
        }
        let exempt = name
            .split('/')
            .any(|part| part == "tests" || part == "examples");
        if !exempt {
            let text = std::fs::read_to_string(file)
                .with_context(|| format!("reading {}", file.display()))?;
            check_source(&name, &text, &mut problems);
        }
    }
    let mut shaders = Vec::new();
    files_with("wgsl", &crates, &mut shaders)?;
    shaders.sort();
    for file in &shaders {
        let text =
            std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        check_shader(&shown(root, file), &text, &mut problems);
    }
    Ok(problems)
}

fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn files_with(extension: &str, dir: &Path, found: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            files_with(extension, &path, found)?;
        } else if path.extension().is_some_and(|ext| ext == extension) {
            found.push(path);
        }
    }
    Ok(())
}

/// A file that is a part of another one.
struct Module {
    name: String,
    /// The files that can name it.
    above: Vec<PathBuf>,
}

/// What `file` is a part of. `None` for one that Cargo finds by itself: the root of a crate, a
/// program, or a file directly in `tests` or `examples`.
fn module(file: &Path) -> Option<Module> {
    let folder = file.parent()?;
    let holder = folder.file_name()?.to_str()?;
    let name = file.file_stem()?.to_str()?;
    let root = matches!(name, "main" | "lib" | "build");
    if root || matches!(holder, "tests" | "examples" | "benches" | "bin") {
        return None;
    }
    // `a/mod.rs` is the module `a` of the folder above.
    if name == "mod" {
        let above = folder.parent()?;
        return Some(Module {
            name: holder.to_owned(),
            above: over(above),
        });
    }
    Some(Module {
        name: name.to_owned(),
        above: over(folder),
    })
}

/// The files whose modules lie in `folder`.
fn over(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = ["main.rs", "lib.rs", "mod.rs"]
        .iter()
        .map(|name| folder.join(name))
        .collect();
    all.push(folder.with_extension("rs"));
    all
}

/// Whether a line of `text` says `mod name;`, public or not.
fn names(text: &str, name: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_start();
        let line = line.strip_prefix("pub").map_or(line, |rest| {
            // `pub(crate)` and the like.
            let rest = rest.trim_start();
            match rest.strip_prefix('(').and_then(|rest| rest.split_once(')')) {
                Some((_, rest)) => rest.trim_start(),
                None => rest,
            }
        });
        let named = line
            .strip_prefix("mod ")
            .and_then(|rest| rest.split_once(';'));
        named.is_some_and(|(named, _)| named.trim() == name)
    })
}

/// Rules 1 to 3 for one manifest.
fn check_manifest(shown: &str, text: &str, problems: &mut Vec<String>) -> anyhow::Result<()> {
    let table: Table = text.parse().with_context(|| format!("parsing {shown}"))?;
    let name = table
        .get("package")
        .and_then(|package| package.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("?");
    let inherits_lints = table
        .get("lints")
        .and_then(Value::as_table)
        .is_some_and(|lints| {
            lints.len() == 1 && lints.get("workspace").and_then(Value::as_bool) == Some(true)
        });
    if !inherits_lints {
        problems.push(format!("{shown}: needs exactly `[lints] workspace = true`"));
    }
    let Some((_, allowed)) = ALLOWED.iter().find(|(member, _)| *member == name) else {
        problems.push(format!(
            "{shown}: `{name}` is missing from the crate graph in xtask/src/tidy.rs"
        ));
        return Ok(());
    };
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(deps) = table.get(section).and_then(Value::as_table) else {
            continue;
        };
        for (dep, spec) in deps {
            let from_workspace = spec
                .get("workspace")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !from_workspace {
                problems.push(format!(
                    "{shown}: [{section}] `{dep}` must be `{dep}.workspace = true`"
                ));
            }
            let ours = ALLOWED.iter().any(|(member, _)| member == dep);
            let dev_testkit = dep == TESTKIT && section == "dev-dependencies";
            if ours && !dev_testkit && !allowed.contains(&dep.as_str()) {
                problems.push(format!(
                    "{shown}: `{name}` may not depend on `{dep}` (crate graph)"
                ));
            }
        }
    }
    Ok(())
}

/// Rules 4, 5 and 7 for one file. A `#[cfg(test)]` module sits at the end of a file here, so everything
/// from that line on is a test.
fn check_source(shown: &str, text: &str, problems: &mut Vec<String>) {
    let within = |crates: &[&str]| crates.iter().any(|prefix| shown.starts_with(prefix));
    let (tokens, processes) = (within(TOKEN_CRATES), within(PROCESS_CRATES));
    for (index, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if code == "#[cfg(test)]" {
            return;
        }
        if code.starts_with("//") {
            continue;
        }
        if !processes && code.contains("Command::new(") {
            problems.push(format!(
                "{shown}:{}: starts a program (go through sung-process)",
                index + 1
            ));
        }
        if tokens {
            continue;
        }
        if code.contains(".blur(") {
            problems.push(format!(
                "{shown}:{}: made soft by the graphics card (draw it from sung-theme's fields)",
                index + 1
            ));
        }
        if COLOURS.iter().any(|pattern| code.contains(pattern)) {
            problems.push(format!(
                "{shown}:{}: literal colour (add it to sung-theme)",
                index + 1
            ));
        }
        if LENGTHS.iter().any(|call| has_literal(code, call)) {
            problems.push(format!(
                "{shown}:{}: literal size (add it to sung-theme)",
                index + 1
            ));
        }
    }
}

/// Rule 8 for one shader. What it is given in a uniform (`var<uniform>`) may be an array.
fn check_shader(shown: &str, text: &str, problems: &mut Vec<String>) {
    for (index, line) in text.lines().enumerate() {
        let code = line.trim_start();
        if ["var ", "let "].iter().any(|own| code.starts_with(own)) && code.contains("array<") {
            problems.push(format!(
                "{shown}:{}: an array of its own (work the value out again where it is needed)",
                index + 1
            ));
        }
    }
}

/// Whether some use of `call` in `line` has an argument that is a number other than zero.
fn has_literal(line: &str, call: &str) -> bool {
    line.match_indices(call).any(|(at, _)| {
        let rest = line.get(at + call.len()..).unwrap_or_default();
        let arguments = rest.split(')').next().unwrap_or_default();
        arguments
            .split(',')
            .any(|argument| argument.trim().parse::<f32>().is_ok_and(|n| n != 0.0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(text: &str) -> Vec<String> {
        let mut problems = Vec::new();
        check_manifest("Cargo.toml", text, &mut problems).unwrap();
        problems
    }

    fn source(text: &str) -> usize {
        let mut problems = Vec::new();
        check_source("a.rs", text, &mut problems);
        problems.len()
    }

    #[test]
    fn an_engine_may_not_reach_the_interface() {
        let bad = "[package]\nname = \"sung-audio\"\n[dependencies]\nsung-ui.workspace = true\n[lints]\nworkspace = true\n";
        assert_eq!(
            manifest(bad),
            ["Cargo.toml: `sung-audio` may not depend on `sung-ui` (crate graph)"]
        );
        let good = bad.replace("sung-ui", "sung-process");
        assert_eq!(manifest(&good), Vec::<String>::new());
    }

    #[test]
    fn the_glass_crate_stands_alone() {
        let bad = "[package]\nname = \"rusty-glass\"\n[dependencies]\nsung-theme.workspace = true\n[lints]\nworkspace = true\n";
        assert_eq!(manifest(bad).len(), 1);
    }

    #[test]
    fn a_version_in_a_member_and_missing_lints_are_reported() {
        let bad = "[package]\nname = \"sung-model\"\n[dependencies]\nserde = \"1\"\n";
        assert_eq!(manifest(bad).len(), 2);
    }

    #[test]
    fn programs_are_started_in_one_place() {
        let text = "let child = Command::new(name).spawn();";
        assert_eq!(source(text), 1);
        for (name, expected) in [
            ("crates/sung-process/a.rs", 0),
            ("crates/sung-theme/a.rs", 1),
        ] {
            let mut problems = Vec::new();
            check_source(name, text, &mut problems);
            assert_eq!(problems.len(), expected, "{name}");
        }
    }

    #[test]
    fn nothing_is_made_soft_as_it_is_drawn() {
        assert_eq!(source("el().child(picture.blur(SOFTLY))"), 1);
        assert_eq!(source("el().pixels_fit(&soft, SurfaceFit::Fill)"), 0);
    }

    #[test]
    fn no_shader_keeps_an_array() {
        for (text, expected) in [
            ("fn f() {\n    var each: array<vec3<f32>, 16>;\n}", 1),
            ("    var lines = array<vec2<f32>, 2>(a, b);", 1),
            ("    shapes: array<Shape, 16>,", 0),
            ("@group(0) @binding(0) var<storage> all: array<f32>;", 0),
            ("    // var each: array<f32, 16>;", 0),
        ] {
            let mut problems = Vec::new();
            check_shader("crates/rusty-glass/src/glass.wgsl", text, &mut problems);
            assert_eq!(problems.len(), expected, "{text}");
        }
    }

    #[test]
    fn a_file_that_nothing_names_is_found() {
        let text =
            "//! mod colour;\n// mod colour;\nmod colours;\npub(crate) mod shape;\npub mod b ;";
        assert!(!names(text, "colour"));
        for name in ["colours", "shape", "b"] {
            assert!(names(text, name), "{name}");
        }
        for file in [
            "crates/a/src/lib.rs",
            "crates/a/tests/it/main.rs",
            "crates/a/tests/alone.rs",
            "crates/a/examples/scenes.rs",
        ] {
            assert!(module(Path::new(file)).is_none(), "{file}");
        }
        for (file, name, above) in [
            ("a/tests/it/colour.rs", "colour", "a/tests/it/main.rs"),
            ("a/src/rows/one.rs", "one", "a/src/rows.rs"),
            ("a/src/rows/mod.rs", "rows", "a/src/lib.rs"),
        ] {
            let module = module(Path::new(file)).unwrap();
            assert_eq!(module.name, name);
            assert!(module.above.contains(&PathBuf::from(above)), "{file}");
        }
    }

    #[test]
    fn numbers_and_colours_belong_to_the_theme() {
        assert_eq!(source("el().size(48.0, 48.0)"), 1);
        assert_eq!(source("el().w(side).gap(8.0)"), 1);
        assert_eq!(source("el().fill(oklch(0.5, 0.1, 20.0))"), 1);
        assert_eq!(source("el().w(size::BAR).gap(0.0).grow(1.0)"), 0);
        assert_eq!(source("// .gap(8.0)"), 0);
        assert_eq!(
            source("fn a() {}\n#[cfg(test)]\nmod tests { fn b() { el().w(4.0) } }"),
            0
        );
    }
}
