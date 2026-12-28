//! Handles of the system, in the form that closes them.

use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

use windows::Win32::Foundation::HANDLE;
use windows::core::Result;

/// Gives a handle an owner. Only for what a call of the system has just returned, which nobody
/// else has.
pub(crate) fn own(handle: Result<HANDLE>) -> Result<OwnedHandle> {
    #[expect(unsafe_code, reason = "the handle gets an owner")]
    // SAFETY: it is open and nobody else's, as asked for above.
    handle.map(|handle| unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

pub(crate) fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}
