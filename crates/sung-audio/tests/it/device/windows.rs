//! VB-CABLE, which gives back what is played into it. Needs that and the rights to switch outputs
//! off and on.

use std::path::Path;
use std::process::{Command, Output};

use super::Recorder;

pub(super) const NAME: &str = "VB-Audio Virtual Cable";
/// Whether it gives back every sample as it was.
pub(super) const EXACT: bool = false;

/// Switches the outputs of the cable on or off, as a person does in the settings. The settings use
/// this interface, which is not documented. A property of an output holds the name of its device.
const SWITCH: &str = r#"
Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
[ComImport, Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9")]
class Settings {}
[ComImport, Guid("f8679f50-850a-41cf-9c72-430f290290c8")]
[InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISettings {
    void A(); void B(); void C(); void D(); void E(); void F(); void G(); void H(); void I();
    void J(); void K();
    void Show([MarshalAs(UnmanagedType.LPWStr)] string output, int visible);
}
public static class Outputs {
    public static void Show(string output, int visible) {
        ((ISettings)new Settings()).Show(output, visible);
    }
}
'@
$all = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render'
foreach ($output in Get-ChildItem $all) {
    $about = Get-ItemProperty "$($output.PSPath)\Properties"
    if ($about.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6' -eq 'VB-Audio Virtual Cable') {
        [Outputs]::Show('{0.0.0.00000000}.' + $output.PSChildName, $visible)
        $output.PSChildName
    }
}
"#;

fn shell(script: &str) -> Output {
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .unwrap()
}

/// The device, switched on for as long as this lives.
pub(super) struct Sink;

impl Sink {
    pub(super) fn new() -> Self {
        let done = shell(&format!("$visible = 1\n{SWITCH}"));
        assert!(done.status.success() && !done.stdout.is_empty(), "{done:?}");
        Self
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        shell(&format!("$visible = 0\n{SWITCH}"));
    }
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
    let said = String::from_utf8(said.stdout).unwrap();
    said.trim().parse().unwrap()
}
