//! A message in a window of the system, for a program that has none.

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::HSTRING;

/// Says that something went wrong, and returns when somebody has read it.
pub fn say(title: &str, body: &str) {
    let (title, body) = (HSTRING::from(title), HSTRING::from(body));
    let style = MB_OK | MB_ICONERROR | MB_SETFOREGROUND;
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: both texts end with a zero and outlive the call.
    unsafe {
        MessageBoxW(None, &body, &title, style)
    };
}
