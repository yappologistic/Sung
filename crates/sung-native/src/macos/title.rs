//! The title bar.

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSWindowStyleMask, NSWindowTitleVisibility};

/// Lets the title bars take the colour of their windows, and leaves out the name. A window that is
/// drawn under its title bar has seen to that itself. Does nothing on another thread than the first.
pub fn blend() {
    let Some(first) = MainThreadMarker::new() else {
        return;
    };
    for window in &NSApplication::sharedApplication(first).windows() {
        let style = window.styleMask();
        let has_own = style.contains(NSWindowStyleMask::FullSizeContentView);
        if style.contains(NSWindowStyleMask::Titled) && !has_own {
            window.setTitlebarAppearsTransparent(true);
            window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        }
    }
}
