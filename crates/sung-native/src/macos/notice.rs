//! What programs and the system tell each other by a name alone, `notify(3)`.

use std::ffi::{CString, c_char, c_int};
use std::io;

use block2::{DynBlock, RcBlock};
use dispatch2::{DispatchQueue, DispatchRetained};

#[expect(unsafe_code, reason = "functions of the system no library declares")]
// SAFETY: these are as `notify.h` has them.
unsafe extern "C" {
    fn notify_post(name: *const c_char) -> u32;
    fn notify_register_dispatch(
        name: *const c_char,
        token: *mut c_int,
        queue: &DispatchQueue,
        handler: &DynBlock<dyn Fn(c_int)>,
    ) -> u32;
    fn notify_cancel(token: c_int) -> u32;
}

/// Tells everybody who listens for the name.
pub(super) fn post(name: &str) {
    if let Ok(name) = CString::new(name) {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the name ends with a zero and outlives the call.
        unsafe {
            notify_post(name.as_ptr())
        };
    }
}

/// Hears a name until it is dropped.
#[derive(Debug)]
pub(super) struct Notice {
    token: c_int,
    /// One thing at a time and in the right order.
    queue: DispatchRetained<DispatchQueue>,
}

impl Notice {
    /// `told` is called at every one, and never again once this is dropped.
    pub(super) fn of(name: &str, told: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let name = CString::new(name).map_err(io::Error::other)?;
        let queue = DispatchQueue::new("io.github.yappologistic.sung-next.notice", None);
        let handler = RcBlock::new(move |_: c_int| told());
        let mut token = 0;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the name ends with a zero and outlives the call, as `token` does. The system
        // keeps the queue and the block itself, and what the block has may go to its thread.
        let status =
            unsafe { notify_register_dispatch(name.as_ptr(), &raw mut token, &queue, &handler) };
        if status == 0 {
            Ok(Self { token, queue })
        } else {
            Err(io::Error::other(format!("no notices: {status}")))
        }
    }

    /// Does something between two of them.
    pub(super) fn first(&self, work: impl FnOnce() + Send + 'static) {
        self.queue.exec_async(work);
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: the token is that of this one and is given up only here.
        unsafe {
            notify_cancel(self.token)
        };
        // One may be on its way.
        self.queue.exec_sync(|| {});
    }
}
