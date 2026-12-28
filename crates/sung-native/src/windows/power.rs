//! The computer's sleep and its battery.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use parking_lot::Mutex;
use windows::Win32::Foundation::{HANDLE, WIN32_ERROR};
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetSystemPowerStatus, HPOWERNOTIFY, PowerCreateRequest,
    PowerRequestSystemRequired, PowerSetRequest, PowerSettingRegisterNotification,
    PowerSettingUnregisterNotification, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, POWER_REQUEST_CONTEXT_VERSION,
};
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK;
use windows::core::{HSTRING, PWSTR};

/// Keeps the computer from going to sleep by itself until it is dropped. The screen may still go
/// dark. <https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-powersetrequest>
#[derive(Debug)]
pub struct Awake {
    /// Windows lets go when it is closed.
    _request: OwnedHandle,
}

impl Awake {
    /// `why` is for whoever looks what keeps the computer awake.
    pub fn hold(why: &str) -> io::Result<Self> {
        let why = HSTRING::from(why);
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(why.as_ptr().cast_mut()),
            },
        };
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the flags say which part of the union is there. The text ends with a zero and
        // outlives the call, which copies it and does not write to it.
        let request = unsafe { PowerCreateRequest(&raw const context) }?;
        #[expect(unsafe_code, reason = "the handle gets an owner")]
        // SAFETY: the handle was just made and nobody else has it.
        let request = unsafe { OwnedHandle::from_raw_handle(request.0) };
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the handle is open.
        unsafe { PowerSetRequest(HANDLE(request.as_raw_handle()), PowerRequestSystemRequired) }?;
        Ok(Self { _request: request })
    }
}

type Tell = Arc<dyn Fn(bool) + Send + Sync>;

/// Who is told, each with a number. The system is given the number and not the place, because it
/// does not say whether a call may still come while the listening ends.
static LISTENERS: Mutex<Vec<(usize, Tell)>> = Mutex::new(Vec::new());
static NEXT: AtomicUsize = AtomicUsize::new(1);

/// Tells whether the computer runs on its battery, at once and whenever that changes, until it is
/// dropped. The system does both by itself:
/// <https://learn.microsoft.com/windows/win32/api/powersetting/nf-powersetting-powersettingregisternotification>
#[derive(Debug)]
pub struct Battery {
    number: usize,
    registration: isize,
}

impl Battery {
    /// `tell` is called on a thread of the system.
    pub fn watch(tell: impl Fn(bool) + Send + Sync + 'static) -> io::Result<Self> {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        LISTENERS.lock().push((number, Arc::new(tell)));
        let recipient = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(changed),
            Context: std::ptr::without_provenance_mut(number),
        };
        let (source, mut registration) = (GUID_ACDC_POWER_SOURCE, std::ptr::null_mut());
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: with this flag the recipient is such a structure, which is copied. `changed` is
        // there as long as the program, and takes the number for a number.
        let result = unsafe {
            PowerSettingRegisterNotification(
                &raw const source,
                DEVICE_NOTIFY_CALLBACK,
                HANDLE((&raw const recipient).cast_mut().cast()),
                &raw mut registration,
            )
        };
        let watch = Self {
            number,
            registration: registration as isize,
        };
        result.ok()?;
        Ok(watch)
    }
}

impl Drop for Battery {
    fn drop(&mut self) {
        if self.registration != 0 {
            #[expect(unsafe_code, reason = "a call of the system without pointers")]
            // SAFETY: the registration is there and is given up only here.
            let _: WIN32_ERROR =
                unsafe { PowerSettingUnregisterNotification(HPOWERNOTIFY(self.registration)) };
        }
        LISTENERS
            .lock()
            .retain(|(number, _)| *number != self.number);
    }
}

#[expect(unsafe_code, reason = "the system asks for a function of this kind")]
// SAFETY: it follows none of what it is given.
unsafe extern "system" fn changed(context: *const c_void, _: u32, _: *const c_void) -> u32 {
    told(context.addr());
    0
}

fn told(number: usize) {
    let tell = LISTENERS
        .lock()
        .iter()
        .find_map(|(other, tell)| (*other == number).then(|| Arc::clone(tell)));
    if let Some(tell) = tell {
        tell(is_on_battery());
    }
}

/// Without an answer there is no battery to spare.
fn is_on_battery() -> bool {
    let mut status = SYSTEM_POWER_STATUS::default();
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: `status` is what the call fills, and outlives it.
    let asked = unsafe { GetSystemPowerStatus(&raw mut status) };
    // 0 is off the mains, 1 is on them and 255 is not known.
    asked.is_ok() && status.ACLineStatus == 0
}
