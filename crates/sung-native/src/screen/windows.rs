//! <https://learn.microsoft.com/windows/win32/gdi/multiple-display-monitors>

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    USER_DEFAULT_SCREEN_DPI, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
};

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "a screen has some thousand pixels"
)]
pub(super) fn room((x, y): (i32, i32), _: f64) -> Option<(f32, f32)> {
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    let (mut across, mut down) = (0, 0);
    let mut frame = RECT::default();
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: a monitor is always found and may go away meanwhile, which the calls tell. Every place
    // that is written to outlives its call, and `cbSize` says how large that one is.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(monitor, &raw mut screen).ok().ok()?;
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut across, &raw mut down).ok()?;
        // What a frame has around nothing.
        AdjustWindowRectExForDpi(
            &raw mut frame,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE(0),
            down,
        )
        .ok()?;
    }
    let free = screen.rcWork;
    let points = |pixels: i32| pixels as f32 * USER_DEFAULT_SCREEN_DPI as f32 / down as f32;
    Some((
        points(free.right - free.left - (frame.right - frame.left)),
        points(free.bottom - free.top - (frame.bottom - frame.top)),
    ))
}
