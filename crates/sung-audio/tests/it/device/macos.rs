//! A device made of `BlackHole`, which gives back what is played into it. Needs that and Swift:
//! `brew install --cask blackhole-2ch`.

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use super::Recorder;

pub(super) const NAME: &str = "sung_test_null";
/// Whether it gives back every sample as it was.
pub(super) const EXACT: bool = true;

/// Makes the device, and takes it back once nobody writes to it any more. A line with `default`
/// makes it the system's choice.
const DEVICE: &str = r#"
import CoreAudio
import Foundation
setvbuf(stdout, nil, _IOLBF, 0)
let about: [String: Any] = [
    kAudioAggregateDeviceNameKey: "sung_test_null",
    kAudioAggregateDeviceUIDKey: "sung_test_null",
    kAudioAggregateDeviceMainSubDeviceKey: "BlackHole2ch_UID",
    kAudioAggregateDeviceSubDeviceListKey: [[kAudioSubDeviceUIDKey: "BlackHole2ch_UID"]],
]
var device = AudioObjectID(0)
let made = AudioHardwareCreateAggregateDevice(about as CFDictionary, &device)
print("made \(made)")
while let line = readLine() {
    var choice = AudioObjectPropertyAddress(
        mSelector: kAudioHardwarePropertyDefaultOutputDevice,
        mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
    let size = UInt32(MemoryLayout<AudioObjectID>.size)
    let system = AudioObjectID(kAudioObjectSystemObject)
    print("\(line) \(AudioObjectSetPropertyData(system, &choice, 0, nil, size, &device))")
}
AudioHardwareDestroyAggregateDevice(device)
"#;

/// The device, for as long as this lives.
pub(super) struct Sink(Child);

impl Sink {
    pub(super) fn new() -> Self {
        let mut child = Command::new("swift")
            .args(["-e", DEVICE])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert_eq!(said, "made 0\n");
        Self(child)
    }

    /// Has the system choose it.
    pub(super) fn choose(&self) {
        writeln!(self.0.stdin.as_ref().unwrap(), "default").unwrap();
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        self.0.wait().ok();
    }
}

/// Records what the device is given.
pub(super) fn record(to: &Path) -> Recorder {
    super::record_with(&["-f", "avfoundation", "-i", ":BlackHole 2ch"], to)
}

/// How often the threads of this process were woken so far.
pub(super) fn wakes() -> u64 {
    let id = std::process::id().to_string();
    let output = Command::new("top")
        .args(["-l", "1", "-pid", &id, "-stats", "csw"])
        .output()
        .unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    let last = said
        .lines()
        .last()
        .unwrap()
        .trim_end_matches(['+', '-', ' ']);
    last.trim().parse().unwrap()
}
