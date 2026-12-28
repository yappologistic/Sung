//! A window nobody sees, for what Windows ties to one.

use std::io;
use std::sync::mpsc::sync_channel;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GetMessageW, MSG, PostThreadMessageW,
    WM_QUIT, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::w;

/// It has a thread of its own, which sleeps until a message comes. Dropping this takes the window
/// away and joins the thread.
#[derive(Debug)]
pub(super) struct Hidden {
    /// The number of the window. The type for it may not go to another thread.
    window: isize,
    number: u32,
    thread: Option<JoinHandle<()>>,
}

impl Hidden {
    pub(super) fn open() -> io::Result<Self> {
        let (ready, opened) = sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("hidden window".into())
            .spawn(move || {
                #[expect(unsafe_code, reason = "a call of the system without pointers")]
                // SAFETY: it has no conditions.
                let number = unsafe { GetCurrentThreadId() };
                let window = create();
                let opened = window.as_ref().map(|window| (window.0 as isize, number));
                let _ = ready.send(opened.map_err(|error| io::Error::other(error.message())));
                if let Ok(window) = window {
                    run(window);
                }
            })?;
        let (window, number) = opened.recv().map_err(io::Error::other)??;
        Ok(Self {
            window,
            number,
            thread: Some(thread),
        })
    }

    pub(super) fn handle(&self) -> HWND {
        HWND(self.window as *mut _)
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system without pointers")]
        // SAFETY: it has no conditions. The thread is there until it is joined below, so the number
        // is still its own.
        let sent = unsafe { PostThreadMessageW(self.number, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if sent.is_ok()
            && let Some(thread) = self.thread.take()
        {
            let _ = thread.join();
        }
    }
}

/// A window at the top level, as the controls ask for one, of a kind that every program has.
fn create() -> windows::core::Result<HWND> {
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the texts are constants, and what is not given may be left out.
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )
    }
}

/// Answers what is sent to the window until its thread is told to end.
fn run(window: HWND) {
    let mut message = MSG::default();
    #[expect(unsafe_code, reason = "the usual loop")]
    // SAFETY: `message` outlives each call, and what is dispatched is what was got. The window was
    // made on this thread, which is the one that may take it away.
    unsafe {
        while GetMessageW(&raw mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&raw const message);
        }
        let _ = DestroyWindow(window);
    }
}
