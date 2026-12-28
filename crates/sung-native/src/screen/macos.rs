//! <https://developer.apple.com/documentation/appkit/nsscreen/visibleframe>

use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWindow, NSWindowStyleMask};

#[expect(
    clippy::cast_possible_truncation,
    reason = "a screen has some thousand points"
)]
pub(super) fn room((x, y): (i32, i32), scale: f64) -> Option<(f32, f32)> {
    let first = MainThreadMarker::new()?;
    let screens = NSScreen::screens(first);
    // Heights count from the lower edge of the screen with the menu bar, which is the first.
    let menu = screens.iter().next()?;
    let top = menu.frame().size.height;
    let (x, y) = (f64::from(x) / scale, top - f64::from(y) / scale);
    let on = screens.iter().find(|screen| {
        let (at, size) = (screen.frame().origin, screen.frame().size);
        (at.x..at.x + size.width).contains(&x) && (at.y..=at.y + size.height).contains(&y)
    });
    let free = on.unwrap_or(menu).visibleFrame();
    let style = NSWindowStyleMask::Titled;
    let content = NSWindow::contentRectForFrameRect_styleMask(free, style, first).size;
    Some((content.width as f32, content.height as f32))
}
