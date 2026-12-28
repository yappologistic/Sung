//! The computer's sleep and its battery.

use std::io;
use std::sync::Arc;

use objc2_core_foundation::CFString;

use super::notice::Notice;

/// Sent when the computer goes from the mains to its battery or back, in `IOPowerSources.h`.
const SOURCE: &str = "com.apple.system.powersources.source";
/// What there is left on the mains, in the same place.
const UNLIMITED: f64 = -2.0;
/// `kIOPMAssertPreventUserIdleSystemSleep`
const SLEEP: &str = "PreventUserIdleSystemSleep";
/// `kIOPMAssertionLevelOn`
const ON: u32 = 255;

#[expect(
    unsafe_code,
    reason = "functions of the system no library here declares"
)]
// SAFETY: these are as `IOPMLib.h` and `IOPowerSources.h` have them.
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        kind: &CFString,
        level: u32,
        name: &CFString,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
    fn IOPSGetTimeRemainingEstimate() -> f64;
}

/// Keeps the computer from going to sleep by itself until it is dropped. The screen may still go
/// dark. <https://developer.apple.com/library/archive/qa/qa1340/_index.html>
#[derive(Debug)]
pub struct Awake(u32);

impl Awake {
    /// `why` is for whoever looks what keeps the computer awake.
    pub fn hold(why: &str) -> io::Result<Self> {
        let mut id = 0;
        let (kind, why) = (CFString::from_str(SLEEP), CFString::from_str(why));
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the texts and `id` outlive the call.
        let status = unsafe { IOPMAssertionCreateWithName(&kind, ON, &why, &raw mut id) };
        if status == 0 {
            Ok(Self(id))
        } else {
            Err(io::Error::other(format!("not kept awake: {status:#x}")))
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: it is there and is given up only here.
        unsafe {
            IOPMAssertionRelease(self.0)
        };
    }
}

/// Tells whether the computer runs on its battery, at once and whenever that changes, until it is
/// dropped.
#[derive(Debug)]
pub struct Battery {
    _notice: Notice,
}

impl Battery {
    /// `tell` is called on a thread of the system.
    pub fn watch(tell: impl Fn(bool) + Send + Sync + 'static) -> io::Result<Self> {
        let tell = Arc::new(move || tell(is_on_battery()));
        let now = Arc::clone(&tell);
        let notice = Notice::of(SOURCE, move || tell())?;
        notice.first(move || now());
        Ok(Self { _notice: notice })
    }
}

/// A computer without a battery is always on the mains.
fn is_on_battery() -> bool {
    #[expect(unsafe_code, reason = "a call of the system without pointers")]
    // SAFETY: it has no conditions.
    let left = unsafe { IOPSGetTimeRemainingEstimate() };
    left > UNLIMITED
}
