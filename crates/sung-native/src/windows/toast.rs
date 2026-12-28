//! Notifications of Windows.
//! <https://learn.microsoft.com/windows/apps/design/shell/tiles-and-notifications/toast-schema>

use std::io;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{DateTime, IReference, PropertyValue, TypedEventHandler};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier};
use windows::core::{HSTRING, IInspectable, Interface as _, Ref};

/// From the first of January 1601, where Windows begins to count, to that of 1970.
const EARLIER: Duration = Duration::from_hours(134_774 * 24);
/// By its tag the next one takes the place of the last.
const TAG: &str = "song";

/// Shows one at a time, without a sound. Dropping it takes away what is shown.
pub struct Toasts {
    notifier: ToastNotifier,
    /// The system tells of a press as long as this is there, by the number beside it.
    shown: Option<(ToastNotification, i64)>,
    pressed: Arc<dyn Fn() + Send + Sync>,
}

impl std::fmt::Debug for Toasts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Toasts").finish_non_exhaustive()
    }
}

impl Toasts {
    /// For the program that goes by `id`. `pressed` is called on a thread of the system when
    /// somebody presses one.
    pub fn new(id: &str, pressed: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Ok(Self {
            notifier: ToastNotificationManager::CreateToastNotifierWithId(&id.into())?,
            shown: None,
            pressed: Arc::new(pressed),
        })
    }

    /// Shows one in place of the last. `picture` is the address of a file. After `stays` it is not
    /// kept either.
    pub fn show(
        &mut self,
        title: &str,
        body: &str,
        picture: Option<&str>,
        stays: Duration,
    ) -> io::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml(title, body, picture)))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        toast.SetTag(&TAG.into())?;
        let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        let until = (EARLIER + now + stays).as_nanos() / 100;
        let until = PropertyValue::CreateDateTime(DateTime {
            UniversalTime: i64::try_from(until).unwrap_or(i64::MAX),
        })?;
        toast.SetExpirationTime(&until.cast::<IReference<DateTime>>()?)?;
        let pressed = Arc::clone(&self.pressed);
        let listens = toast.Activated(&TypedEventHandler::new(
            move |_: Ref<'_, ToastNotification>, _: Ref<'_, IInspectable>| {
                pressed();
                Ok(())
            },
        ))?;
        self.notifier.Show(&toast)?;
        // Each keeps the other as long as it listens.
        if let Some((last, listened)) = self.shown.replace((toast, listens)) {
            last.RemoveActivated(listened)?;
        }
        Ok(())
    }
}

impl Drop for Toasts {
    fn drop(&mut self) {
        if let Some((shown, listens)) = &self.shown {
            let _ = self.notifier.Hide(shown);
            let _ = shown.RemoveActivated(*listens);
        }
    }
}

fn xml(title: &str, body: &str, picture: Option<&str>) -> String {
    let picture = picture.map_or_else(String::new, |picture| {
        let picture = plain(picture);
        format!("<image placement=\"appLogoOverride\" src=\"{picture}\"/>")
    });
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{picture}\
         </binding></visual><audio silent=\"true\"/></toast>",
        plain(title),
        plain(body)
    )
}

/// Letters that mean themselves, without those that may not stand in XML at all:
/// <https://www.w3.org/TR/xml/#charsets>
fn plain(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => plain.push_str("&amp;"),
            '<' => plain.push_str("&lt;"),
            '>' => plain.push_str("&gt;"),
            '"' => plain.push_str("&quot;"),
            '\u{fffe}' | '\u{ffff}' => {}
            letter if letter.is_control() => plain.push(' '),
            letter => plain.push(letter),
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows shows nothing at all where it cannot read one.
    #[test]
    fn any_name_can_be_shown() {
        for title in ["<b>R&B</b>", "\"", "a\u{1}b\u{ffff}", "\u{1f3b5}", ""] {
            let document = XmlDocument::new().unwrap();
            let text = xml(title, title, Some(title));
            document.LoadXml(&HSTRING::from(text)).unwrap();
        }
        assert_eq!(plain("a\n<b>"), "a &lt;b&gt;");
    }
}
