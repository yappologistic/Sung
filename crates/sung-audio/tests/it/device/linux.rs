//! A sink of `PipeWire` that leads nowhere. Needs `pactl`.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use super::Recorder;

pub(super) const NAME: &str = "sung_test_null";
/// Whether it gives back every sample as it was.
pub(super) const EXACT: bool = true;

/// A device that leads nowhere, for as long as this lives.
pub(super) struct Sink(String);

impl Sink {
    pub(super) fn new() -> Self {
        Self::with_rate(48_000)
    }

    pub(super) fn with_rate(rate: u32) -> Self {
        let output = Command::new("pactl")
            .args(["load-module", "module-null-sink"])
            .arg(format!("sink_name={NAME}"))
            .arg(format!("rate={rate}"))
            .args(["format=float32le", "channels=2"])
            .arg("sink_properties=priority.session=0")
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        Self(String::from_utf8(output.stdout).unwrap().trim().to_owned())
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        Command::new("pactl")
            .args(["unload-module", &self.0])
            .status()
            .ok();
    }
}

/// Records what the device is given.
pub(super) fn record(to: &Path) -> Recorder {
    let child = Command::new("parec")
        .arg(format!("--device={NAME}.monitor"))
        .args([
            "--format=float32le",
            "--rate=48000",
            "--channels=2",
            "--raw",
            // Or it is killed with the last second still in its hands.
            "--latency-msec=20",
        ])
        .stdout(Stdio::from(fs::File::create(to).unwrap()))
        .spawn();
    Recorder(child.unwrap())
}

/// How often the threads of this process were woken so far.
pub(super) fn wakes() -> u64 {
    let tasks = fs::read_dir("/proc/self/task").unwrap();
    tasks
        .filter_map(|task| fs::read_to_string(task.unwrap().path().join("status")).ok())
        .filter_map(|status| {
            let line = status
                .lines()
                .find_map(|line| line.strip_prefix("voluntary_ctxt_switches:"))?;
            line.trim().parse::<u64>().ok()
        })
        .sum()
}
