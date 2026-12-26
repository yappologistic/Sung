//! Talking to the site as its own page does: one question is one request, answered in JSON.

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

use parking_lot::Mutex;
use serde_json::{Value, json};
use sung_net::{Cancel, Client, Limits, Method, Question};

use crate::Error;
use crate::lean::{self, text};

/// Where the site is.
pub const SITE: &str = "https://music.youtube.com";
/// Where nearly all pictures it names are, except for those of videos.
pub const PICTURES: &str = "https://yt3.googleusercontent.com";

/// A question for one kind of result takes 0.4 s. A list of 100 songs is 1 MB.
const LIMITS: Limits = Limits {
    bytes: 32 * 1024 * 1024,
    time: Duration::from_secs(15),
};
/// As many questions as a search asks at the same time, and one of the letter after it.
pub(crate) const CONNECTIONS: usize = 6;
/// The site closes an idle connection after four minutes. This is before that, and after a pause
/// in which somebody listens to a song.
const IDLE: Duration = Duration::from_secs(200);
/// A connection that breaks sooner than this after a question was closed before it.
const AT_ONCE: Duration = Duration::from_secs(2);
/// What the site is told is asking. It answers its own page with less, or not at all, when it does
/// not know the browser.
const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
/// "No" to the question about cookies, which would come instead of an answer in some countries.
const REFUSAL: &str = "SOCS=CAI";
/// The version of the site's app for telephones, which alone gives lyrics with their times.
const PHONE: (&str, &str) = ("ANDROID_MUSIC", "7.21.50");

/// Why the site's answer is of no use.
#[derive(Debug)]
pub(crate) enum Trouble {
    /// The answer has a shape that is not known here.
    Shape,
    /// It says that there is no such thing.
    Unavailable,
    /// There was no answer, or it was a no.
    Net(sung_net::Error),
}

impl From<sung_net::Error> for Trouble {
    fn from(error: sung_net::Error) -> Self {
        Self::Net(error)
    }
}

impl Trouble {
    /// What to say, or `None` if the helper may know better.
    pub(crate) fn settled(&self) -> Option<Error> {
        match self {
            Self::Unavailable => Some(Error::Unavailable),
            Self::Net(sung_net::Error::Offline(_)) => Some(Error::Offline),
            // It wants to be left alone, by the helper as well.
            Self::Net(sung_net::Error::Status {
                code: 403 | 429 | 500..,
                ..
            }) => Some(Error::Busy),
            Self::Shape | Self::Net(_) => None,
        }
    }
}

/// The site, and the connections to it.
#[derive(Debug)]
pub(crate) struct Site {
    /// What ends the questions under way.
    asked: Mutex<Asked>,
    /// When it was asked many things at once last, for whether those connections may still be open.
    last: Mutex<Option<Instant>>,
    client: Client,
    address: String,
    /// The number the site gave us with its first answer. Without one it takes every question for
    /// a new visitor's. It means nothing beyond this run of the program.
    visitor: Mutex<Option<String>>,
}

#[derive(Debug, Default)]
struct Asked {
    is_over: bool,
    last_number: u64,
    cancels: HashMap<u64, Cancel>,
}

impl Site {
    pub(crate) fn new(address: String) -> Self {
        Self {
            asked: Mutex::default(),
            last: Mutex::default(),
            client: Client::keeping(BROWSER, CONNECTIONS, IDLE),
            address,
            visitor: Mutex::default(),
        }
    }

    /// Withdraws everything, now and from now on.
    pub(crate) fn close(&self) {
        let mut asked = self.asked.lock();
        asked.is_over = true;
        for cancel in asked.cancels.values() {
            cancel.cancel();
        }
    }

    /// Does what `cancel` or [`Site::close`] may end.
    fn during<T>(&self, cancel: &Cancel, act: impl FnOnce() -> T) -> T {
        let number = {
            let mut asked = self.asked.lock();
            if asked.is_over {
                cancel.cancel();
            }
            asked.last_number += 1;
            let number = asked.last_number;
            asked.cancels.insert(number, cancel.clone());
            number
        };
        let done = act();
        self.asked.lock().cancels.remove(&number);
        done
    }

    /// Waits, and returns whether that was ended before its time.
    pub(crate) fn wait(&self, cancel: &Cancel, time: Duration) -> bool {
        self.during(cancel, || cancel.wait(time))
    }

    /// Asked before many questions at once. Whether the connections for them are closed by now, or
    /// were never open. Whoever is told so opens new ones, and the next to ask need not.
    pub(crate) fn is_cold(&self) -> bool {
        let last = self.last.lock().replace(Instant::now());
        last.is_none_or(|last| last.elapsed() > IDLE)
    }

    /// Opens a connection for a question that is likely soon.
    pub(crate) fn greet(&self) {
        let url = format!("{}/generate_204", self.address);
        let question = Question {
            url: &url,
            headers: &[],
            method: Method::Get,
        };
        let cancel = Cancel::new();
        // If it does not work, the question will say so.
        let _ = self.during(&cancel, || self.client.ask(&question, LIMITS, &cancel));
    }

    /// Asks. `body` is what the question has beside the description of who asks.
    pub(crate) fn ask(&self, end: &str, body: Value, cancel: &Cancel) -> Result<Value, Trouble> {
        self.ask_as(("WEB_REMIX", &version()), end, body, cancel)
    }

    /// The same as the app for telephones.
    pub(crate) fn ask_as_phone(
        &self,
        end: &str,
        body: Value,
        cancel: &Cancel,
    ) -> Result<Value, Trouble> {
        self.ask_as(PHONE, end, body, cancel)
    }

    fn ask_as(
        &self,
        (name, version): (&str, &str),
        end: &str,
        mut body: Value,
        cancel: &Cancel,
    ) -> Result<Value, Trouble> {
        let url = format!(
            "{}/youtubei/v1/{end}?alt=json&prettyPrint=false",
            self.address
        );
        // The words for kinds of things are read in English, see `rows`.
        let client = json!({"clientName": name, "clientVersion": version, "hl": "en"});
        if let Value::Object(fields) = &mut body {
            let who = json!({"client": client, "user": {}});
            fields.insert("context".to_owned(), who);
        }
        let body = body.to_string();
        let visitor = self.visitor.lock().clone();
        let mut headers = vec![
            ("Content-Type", "application/json"),
            ("Origin", SITE),
            ("Cookie", REFUSAL),
        ];
        if let Some(visitor) = &visitor {
            headers.push(("X-Goog-Visitor-Id", visitor));
        }
        let question = Question {
            url: &url,
            headers: &headers,
            method: Method::Post(body.as_bytes()),
        };
        let begun = Instant::now();
        let answer = self.during(cancel, || {
            match self.client.ask(&question, LIMITS, cancel) {
                // An idle connection may have been closed in this very moment, which shows at once.
                // The question only asks, so it can be put again.
                Err(sung_net::Error::Offline(_)) if begun.elapsed() < AT_ONCE => {
                    self.client.ask(&question, LIMITS, cancel)
                }
                other => other,
            }
        })?;
        let answer = lean::read(&answer).map_err(|_| Trouble::Shape)?;
        if visitor.is_none()
            && let Some(visitor) = text(&answer, "responseContext/visitorData")
        {
            *self.visitor.lock() = Some(visitor.to_owned());
        }
        Ok(answer)
    }
}

/// The version of the site's page, which has a new one every day and answers to them all.
fn version() -> String {
    let days = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / (24 * 60 * 60));
    let (year, month, day) = date(days);
    format!("1.{year}{month:02}{day:02}.01.00")
}

/// The date so many days after the first of January 1970 (Howard Hinnant, "chrono-Compatible
/// Low-Level Date Algorithms", `civil_from_days`).
fn date(days: u64) -> (u64, u64, u64) {
    let days = days + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    // March is the first month, so that the odd one is the last.
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    (year + era * 400 + u64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_dates() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(11_016), (2000, 2, 29));
        assert_eq!(date(11_017), (2000, 3, 1));
        assert_eq!(date(20_453), (2025, 12, 31));
        assert_eq!(date(20_454), (2026, 1, 1));
        // Every day follows the one before.
        let mut before = date(0);
        for days in 1..60_000 {
            let now = date(days);
            let next = |(year, month, day)| {
                now == (year, month, day + 1)
                    || (now.2 == 1 && day >= 28)
                        && (now == (year, month + 1, 1) || (month, now) == (12, (year + 1, 1, 1)))
            };
            assert!(next(before), "{before:?} {now:?}");
            before = now;
        }
    }

    #[test]
    fn a_no_is_not_asked_again_elsewhere() {
        let status = |code| {
            let retry_after = None;
            Trouble::Net(sung_net::Error::Status { code, retry_after }).settled()
        };
        assert_eq!(
            [403, 429, 503].map(status),
            [(); 3].map(|()| Some(Error::Busy))
        );
        assert_eq!([400, 404].map(status), [None, None]);
        let offline = Trouble::Net(sung_net::Error::Offline(String::new()));
        assert_eq!(offline.settled(), Some(Error::Offline));
        assert_eq!(Trouble::Shape.settled(), None);
    }
}
