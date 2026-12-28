//! A message in a window of the system, for a program that has none.

use objc2_core_foundation::{CFString, CFUserNotification, kCFUserNotificationStopAlertLevel};

/// Says that something went wrong. The message stays until somebody has read it, also when the
/// program is gone.
pub fn say(title: &str, body: &str) {
    let (title, body) = (CFString::from_str(title), CFString::from_str(body));
    CFUserNotification::display_notice(
        0.0,
        kCFUserNotificationStopAlertLevel,
        None,
        None,
        None,
        Some(&title),
        Some(&body),
        None,
    );
}
