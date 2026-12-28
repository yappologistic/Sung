//! Newer editions of the libraries that read the catalogue, from an index of the test's own.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command as System;
use std::sync::Arc;
use std::thread;

use parking_lot::Mutex;
use serde_json::json;
use sha2::{Digest as _, Sha256};
use sung_model::{Command, Problem, Snapshot, Status};

use crate::rig::{Rig, texts};

/// A version later than any that this computer may have.
const VERSION: &str = "2999.01.02";
/// As the index writes it.
const SHORT: &str = "2999.1.2";

/// An index of packages. Everything in it is as it should be, unless a test spoils something.
struct Index {
    address: String,
    /// What is answered, by its path.
    pages: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl Index {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let pages: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
        let served = Arc::clone(&pages);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let first = lines.next().unwrap_or_default();
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let path = first.split(' ').nth(1).unwrap_or_default();
                let page = served.lock().get(path).cloned();
                let code = if page.is_some() { 200 } else { 404 };
                let page = page.unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    page.len()
                );
                // A client that hangs up is part of the game.
                let _ = stream.write_all(&[head.into_bytes(), page].concat());
            }
        });
        Self { address, pages }
    }

    /// Has what the engine asks for. The new `yt-dlp` finds the songs that the installed one calls
    /// gone, and begins with this line.
    fn with(rig: &Rig, line: &str) -> Self {
        let index = Self::new();
        let modules = rig.home.join("modules");
        let read = |name: &str| fs::read_to_string(modules.join(name)).unwrap();
        let sound = read("yt_dlp/__init__.py").replace("\"gone\"", "\"never such a name\"");
        let sound = format!("{line}\n{sound}");
        let needs = json!([
            "certifi; extra == \"default\"",
            "yt-dlp-ejs==0.9.0; extra == \"default\"",
        ]);
        let files = [
            ("yt_dlp/__init__.py", &*sound),
            ("yt_dlp/extractor/__init__.py", ""),
            ("yt_dlp/extractor/youtube.py", ""),
        ];
        index.add(rig, "yt-dlp", SHORT, &needs, &files);
        let scripts = [("yt_dlp_ejs/__init__.py", "")];
        index.add(rig, "yt-dlp-ejs/0.9.0", "0.9.0", &json!(null), &scripts);
        let pages = read("ytmusicapi/__init__.py");
        let pages = [("ytmusicapi/__init__.py", &*pages)];
        index.add(rig, "ytmusicapi", "9.8.7", &json!(null), &pages);
        // Whichever of them this computer does not have.
        for name in [
            "requests",
            "urllib3",
            "certifi",
            "idna",
            "charset-normalizer",
            "PySocks",
        ] {
            let module = format!("{}/__init__.py", name.replace('-', "_"));
            let text = if name == "requests" {
                read("requests/__init__.py")
            } else {
                String::new()
            };
            index.add(rig, name, "9.9", &json!(null), &[(&module, &text)]);
        }
        index
    }

    fn add(
        &self,
        rig: &Rig,
        path: &str,
        version: &str,
        needs: &serde_json::Value,
        files: &[(&str, &str)],
    ) {
        let name = path.split('/').next().unwrap();
        let folder = rig.home.join("packages").join(name);
        let packed = rig.home.join("packages").join(format!("{name}.zip"));
        let about = format!("{}-{version}.dist-info/METADATA", name.replace('-', "_"));
        let long = version.replace(SHORT, VERSION);
        let told = format!("Metadata-Version: 2.1\nName: {name}\nVersion: {long}\n");
        for (file, text) in files.iter().chain([&(&*about, &*told)]) {
            let file = folder.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let parts = fs::read_dir(&folder).unwrap();
        let made = System::new(sung_process::python())
            .args(["-m", "zipfile", "-c"])
            .arg(&packed)
            .args(parts.map(|part| part.unwrap().path()))
            .status()
            .unwrap();
        assert!(made.success());
        let packed = fs::read(packed).unwrap();
        let digest = Sha256::digest(&packed);
        let digest = digest.iter().fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").unwrap();
            text
        });
        let file = |ending: &str, digest: &str| {
            json!({
                "filename": format!("{name}-{version}{ending}"),
                "url": format!("{}/{name}{ending}", self.address),
                "digests": {"sha256": digest},
            })
        };
        let page = json!({
            "info": {"version": version, "requires_dist": needs},
            "urls": [file(".tar.gz", "0"), file("-py3-none-any.whl", &digest)],
        });
        let mut pages = self.pages.lock();
        pages.insert(format!("/{path}/json"), page.to_string().into_bytes());
        pages.insert(format!("/{name}-py3-none-any.whl"), packed);
    }
}

/// Asks for newer ones and returns what is said about it.
fn renew(rig: &mut Rig) -> String {
    let before = rig.now().notices.last().map(|notice| notice.id);
    rig.send(Command::Renew);
    let now = rig.until(|now| !now.renewing && now.notices.last().map(|notice| notice.id) > before);
    (*texts(&now).last().unwrap()).to_owned()
}

fn open(rig: &mut Rig, index: &Index) {
    let address = index.address.clone();
    rig.open_with(|parts| parts.index = address);
}

fn is_gone(now: &Snapshot) -> bool {
    now.player.status == Status::Failed(Problem::Unavailable)
}

/// What is in the directory of what was fetched.
fn kept(rig: &Rig) -> Vec<String> {
    let entries = fs::read_dir(rig.paths().data.join("modules"));
    let entries = entries.into_iter().flatten();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn newer_ones_are_used_at_once_and_from_then_on() {
    let mut rig = Rig::new();
    let index = Index::with(&rig, "");
    open(&mut rig, &index);
    rig.play(&["gone-1"]);
    rig.until(is_gone);
    assert_eq!(renew(&mut rig), format!("yt-dlp {SHORT} is ready"));
    rig.play(&["gone-1"]);
    rig.until_playing("gone-1");
    assert_eq!(kept(&rig), ["1"]);
    let compiled = rig.paths().data.join("modules/1/yt_dlp/__pycache__");
    assert!(compiled.exists(), "each start would compile them again");
    let again = renew(&mut rig);
    assert_eq!(again, format!("yt-dlp {SHORT} is the newest there is"));

    // What a crash left goes at the next start.
    fs::create_dir(rig.paths().data.join("modules/2.part")).unwrap();
    open(&mut rig, &index);
    assert_eq!(kept(&rig), ["1"]);
    rig.play(&["gone-2"]);
    rig.until_playing("gone-2");

    // An update of Sung brings still newer ones along.
    let about = rig.home.join("modules/yt_dlp-3000.1.1.dist-info");
    fs::create_dir(about).unwrap();
    open(&mut rig, &index);
    rig.play(&["gone-3"]);
    rig.until(is_gone);
}

#[test]
fn what_is_damaged_or_does_not_work_is_never_used() {
    let mut rig = Rig::new();
    let index = Index::with(&rig, "import no_such_module");
    let still_works = |rig: &mut Rig, song: &str| {
        assert_eq!(kept(rig), Vec::<String>::new());
        rig.play(&[song]);
        rig.until_playing(song);
    };
    open(&mut rig, &index);
    let said = renew(&mut rig);
    assert!(said.ends_with("No module named 'no_such_module'"), "{said}");
    still_works(&mut rig, "tone-1");

    let package = "/yt-dlp-py3-none-any.whl".to_owned();
    index.pages.lock().insert(package, b"half".to_vec());
    let said = renew(&mut rig);
    assert!(said.ends_with("yt-dlp arrived damaged"), "{said}");
    still_works(&mut rig, "tone-2");

    index.pages.lock().clear();
    let said = renew(&mut rig);
    assert!(said.ends_with("the server answered 404"), "{said}");
    still_works(&mut rig, "tone-3");
}

#[test]
fn closing_does_not_wait_for_it() {
    let mut rig = Rig::new();
    let index = Index::with(&rig, "import time; time.sleep(60)");
    open(&mut rig, &index);
    rig.send(Command::Renew);
    rig.until(|now| now.renewing);
    let part = rig.paths().data.join("modules/1.part");
    while !Path::new(&part).join("yt_dlp").exists() {
        rig.until(|now| now.renewing);
    }
    let begin = std::time::Instant::now();
    rig.close();
    assert!(begin.elapsed() < crate::rig::PATIENCE / 3);
    assert_eq!(kept(&rig), Vec::<String>::new());
}
