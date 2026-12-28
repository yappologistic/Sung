//! VB-CABLE, which gives back what is played into it. Needs that and the rights to switch it off
//! and on.

use std::path::Path;
use std::process::Command;

use super::Recorder;

pub(super) const NAME: &str = "CABLE Input";
/// Whether it gives back every sample as it was.
pub(super) const EXACT: bool = false;

fn shell(script: &str) -> String {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// The device, switched on for as long as this lives.
pub(super) struct Sink;

impl Sink {
    pub(super) fn new() -> Self {
        switch("Enable");
        Self
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        switch("Disable");
    }
}

fn switch(how: &str) {
    let cable = "Get-PnpDevice -Class MEDIA -FriendlyName 'VB-Audio Virtual Cable'";
    shell(&format!("{cable} | {how}-PnpDevice -Confirm:$false"));
}

/// Records what the device is given.
pub(super) fn record(to: &Path) -> Recorder {
    let cable = "audio=CABLE Output (VB-Audio Virtual Cable)";
    super::record_with(
        &[
            "-f",
            "dshow",
            "-sample_rate",
            "48000",
            "-audio_buffer_size",
            "50",
            "-i",
            cable,
        ],
        to,
    )
}

/// How often the threads of this process were woken so far.
pub(super) fn wakes() -> u64 {
    let threads = "Get-CimInstance Win32_PerfRawData_PerfProc_Thread";
    let own = format!("-Filter 'IDProcess={}'", std::process::id());
    let sum = "Measure-Object -Sum ContextSwitchesPersec";
    let said = shell(&format!("({threads} {own} | {sum}).Sum"));
    said.trim().parse().unwrap()
}
