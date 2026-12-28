//! Notifications of macOS. It shows them only for a program in a bundle, and asks the person once
//! whether it may.

use std::io;
use std::path::Path;
use std::time::Duration;

use rune_notify::{Notification, NotificationImage};

/// Shows one at a time, without a sound. Dropping it takes away what is shown.
#[derive(Debug)]
pub(super) struct Toasts {
    /// By which the next one takes the place of the last.
    id: String,
}

impl Toasts {
    /// For the program that goes by `id`. `pressed` is called on a thread of the system when
    /// somebody presses one.
    pub(super) fn new(id: &str, pressed: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        if !rune_notify::available() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        rune_notify::on_click(move |_| pressed());
        Ok(Self {
            id: format!("{id}.song"),
        })
    }

    /// Shows one in place of the last. After `stays` it is not kept either.
    pub(super) fn show(
        &mut self,
        title: &str,
        body: &str,
        cover: Option<&Path>,
        stays: Duration,
    ) -> io::Result<()> {
        let mut notice = Notification::new(&*self.id, title)
            .body(body)
            .expires_after(stays);
        if let Some(cover) = cover {
            notice = notice.image(NotificationImage::path(cover));
        }
        if rune_notify::post(&notice) {
            Ok(())
        } else {
            Err(io::ErrorKind::PermissionDenied.into())
        }
    }
}

impl Drop for Toasts {
    fn drop(&mut self) {
        rune_notify::remove(&[&self.id]);
    }
}
