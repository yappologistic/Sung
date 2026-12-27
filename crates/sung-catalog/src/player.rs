//! Where a song's sound is, and the pictures of a video, asked of the site itself.
//!
//! Two requests, the same that `yt-dlp` sends on its quick way: the page of the song, and then what
//! the site tells one of its own players about it, the one that is given plain addresses. The page
//! comes first because without it the site takes us for a robot, and it hands out the name under
//! which the site knows a visitor. In `yt-dlp` most of the time goes into starting Python, into what
//! this program does not need, and into the page: it is 1.3 MB that the site makes while it sends
//! them, half a second from the first byte to the last. The name is in the first 70 kB, so the
//! second question is asked then, and the rest of the page comes meanwhile. What is sent,
//! what the answer looks like and how `yt-dlp` orders the offers were read in its source
//! (`extractor/youtube` and `FormatSorter`, version 2026.08.19).
//!
//! It takes what it is given. A no, a riddle or an answer of another shape is a [`Miss`], and then
//! the helper is asked, which knows more ways and is kept up to date by others.
//!
//! One [`Site`] is used by any number of threads. A visit has cookies and ends after
//! [`Session::MOST`] songs, or when the site no longer keeps to what it said.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};
use sung_net::{Arriving, Cancel, Client, Limits, Method, Question};

use crate::threads::Threads;
use crate::{Pictures, Sound, Want, wire};

/// Where the site is.
pub const SITE: &str = "https://www.youtube.com";

/// The page is 1.5 MB and the answer 0.1 MB.
const LIMITS: Limits = Limits {
    bytes: 16 * 1024 * 1024,
    time: Duration::from_secs(15),
};
/// Songs that are looked up at the same time: the one somebody waits for and one ahead of time.
const LANES: usize = 2;
/// Pages whose rest may be on its way at the same time.
const RESTS: usize = 4;
/// How soon a place that became free is noticed.
const LOOK: Duration = Duration::from_millis(10);

/// This player is told how many decibels a song is above this many LUFS. The one the helper asks for
/// it is told the same songs above -7, and what both say agrees.
const LOUDNESS_OF_ZERO: f32 = -14.0;

/// What the page is asked for with, and later the sound: a browser that many have.
const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                       (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36";
/// The rest of what a browser says of itself.
const MANNERS: [(&str, &str); 3] = [
    (
        "Accept",
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
    ),
    ("Accept-Language", "en-us,en;q=0.5"),
    ("Sec-Fetch-Mode", "navigate"),
];
/// The player that is told plain addresses, its number at the site and its version.
const PLAYER: (&str, &str) = ("101", "1.02");
const PLAYER_BROWSER: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) \
                              AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 \
                              Safari/605.1.15";

/// Why the site gave no address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// Nobody wants it any more.
    Withdrawn,
    /// There is no connection.
    Offline,
    /// The site said no, to this player or to this song.
    Refused,
    /// The answer is not what is known here.
    Strange,
}

impl From<sung_net::Error> for Miss {
    fn from(error: sung_net::Error) -> Self {
        match error {
            sung_net::Error::Cancelled => Self::Withdrawn,
            sung_net::Error::Offline(_) => Self::Offline,
            sung_net::Error::Status { .. } => Self::Refused,
            _ => Self::Strange,
        }
    }
}

/// The site and what it knows us by.
#[derive(Debug)]
pub(crate) struct Site {
    client: Client,
    address: String,
    session: Mutex<Session>,
    /// How many are being looked up.
    busy: Mutex<usize>,
    /// Pages that are still coming although what was looked for in them is known.
    rests: Threads,
}

/// One visit to the site.
#[derive(Debug)]
struct Session {
    cookies: BTreeMap<String, String>,
    songs: u32,
    /// Counts visits, so that what is said to an old one does not get into the next.
    number: u64,
}

impl Session {
    /// The songs of one visit.
    const MOST: u32 = 50;

    fn new(number: u64) -> Self {
        // English, so that an answer says what this file knows, and no question about cookies in
        // place of the page.
        let cookies = [("PREF", "hl=en&tz=UTC"), ("SOCS", "CAI")];
        Self {
            cookies: cookies
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .into(),
            songs: 0,
            number,
        }
    }

    fn line(&self) -> String {
        let cookies = self.cookies.iter();
        let cookies: Vec<_> = cookies
            .map(|(name, value)| [name, "=", value].concat())
            .collect();
        cookies.join("; ")
    }
}

/// A place among those who may ask, given back when dropped.
struct Lane<'a>(&'a Mutex<usize>);

impl Drop for Lane<'_> {
    fn drop(&mut self) {
        *self.0.lock() -= 1;
    }
}

impl Site {
    pub(crate) fn new(client: Client, address: String) -> Self {
        Self {
            client,
            address,
            session: Mutex::new(Session::new(0)),
            busy: Mutex::new(0),
            rests: Threads::default(),
        }
    }

    /// Finds the sound of a song. Blocks for as long as the site takes, or until `cancel`.
    pub(crate) fn find(&self, video: &str, want: Want, cancel: &Cancel) -> Result<Sound, Miss> {
        let _lane = self.lane(cancel)?;
        let (answer, how) = self.look_up(video, cancel)?;
        let mut sound = read(&answer, video, want)?;
        sound.how = how;
        Ok(sound)
    }

    /// Finds the pictures of a video, `None` if it has none that are of use. It takes no place among
    /// those who look for songs: nobody should wait for one because of a video.
    pub(crate) fn pictures(
        &self,
        video: &str,
        tall: u32,
        cancel: &Cancel,
    ) -> Result<Option<Pictures>, Miss> {
        let (answer, _) = self.look_up(video, cancel)?;
        let (length, offers) = offers(&answer, video)?;
        Ok(choose_pictures(&offers, tall).and_then(|offer| offer.pictures(length)))
    }

    /// Asks the site about a video. Returns what it told the player, and how that went.
    fn look_up(&self, video: &str, cancel: &Cancel) -> Result<(Vec<u8>, String), Miss> {
        let is_name = |byte: u8| byte.is_ascii_alphanumeric() || b"-_".contains(&byte);
        if video.is_empty() || !video.bytes().all(is_name) {
            return Err(Miss::Strange);
        }
        let begun = Instant::now();
        let page = format!(
            "{}/watch?v={video}&bpctr=9999999999&has_verified=1",
            self.address
        );
        let mut headers = vec![("User-Agent", BROWSER)];
        headers.extend(MANNERS);
        let (session, mut page) = self.ask(&page, &headers, Method::Get, cancel)?;
        let mut searched = 0;
        let visitor = loop {
            let goes_on = page.goes_on(cancel)?;
            if let Some(visitor) = visitor(&page.reply.body, &mut searched) {
                break visitor;
            }
            if !goes_on {
                return Err(Miss::Strange);
            }
        };
        self.finish(page);
        let paged = begun.elapsed();
        let mut headers = vec![
            ("User-Agent", PLAYER_BROWSER),
            ("Content-Type", "application/json"),
            ("X-YouTube-Client-Name", PLAYER.0),
            ("X-YouTube-Client-Version", PLAYER.1),
            ("Origin", self.address.as_str()),
            ("X-Goog-Visitor-Id", &visitor),
        ];
        headers.extend(MANNERS);
        let url = format!("{}/youtubei/v1/player?prettyPrint=false", self.address);
        let question = question(video).to_string();
        let question = Method::Post(question.as_bytes());
        let (_, mut answer) = self.ask(&url, &headers, question, cancel)?;
        while answer.goes_on(cancel)? {}
        let how = format!(
            "page by {:.2} s, found by {:.2} s",
            paged.as_secs_f32(),
            begun.elapsed().as_secs_f32()
        );
        let mut now = self.session.lock();
        if now.number == session {
            now.songs += 1;
            if now.songs >= Session::MOST {
                *now = Session::new(session + 1);
            }
        }
        Ok((answer.reply.body, how))
    }

    /// The next song is asked for as somebody the site has not seen.
    pub(crate) fn begin_anew(&self) {
        let mut session = self.session.lock();
        *session = Session::new(session.number + 1);
    }

    /// Waits for a place among those who ask.
    fn lane(&self, cancel: &Cancel) -> Result<Lane<'_>, Miss> {
        while !cancel.is_cancelled() {
            let mut busy = self.busy.lock();
            if *busy < LANES {
                *busy += 1;
                return Ok(Lane(&self.busy));
            }
            drop(busy);
            cancel.wait(LOOK);
        }
        Err(Miss::Withdrawn)
    }

    /// Has the rest of a page come on a thread of its own, as any browser does, after which its
    /// connection can be used again.
    fn finish(&self, mut page: Arriving) {
        if self.rests.running() >= RESTS {
            return;
        }
        let cancel = Cancel::new();
        let theirs = cancel.clone();
        // Without a thread for it the connection is closed.
        let _ = self.rests.start("rest", cancel, move || {
            while page.goes_on(&theirs).unwrap_or(false) {
                page.reply.body.clear();
            }
        });
    }

    /// Asks with the cookies of the visit and keeps those that come back. Returns the number of the
    /// visit and the beginning of the answer. Once more if the connection broke: one that was kept since the last
    /// song may just have been closed.
    fn ask(
        &self,
        url: &str,
        headers: &[(&str, &str)],
        method: Method<'_>,
        cancel: &Cancel,
    ) -> Result<(u64, Arriving), Miss> {
        let (number, cookies) = {
            let session = self.session.lock();
            (session.number, session.line())
        };
        let mut headers = headers.to_vec();
        headers.push(("Cookie", &cookies));
        let question = Question {
            url,
            headers: &headers,
            method,
        };
        let once = || self.client.begin(&question, LIMITS, cancel);
        let answer = match once() {
            Err(sung_net::Error::Offline(_)) => once(),
            other => other,
        }?;
        let mut session = self.session.lock();
        if session.number == number {
            for cookie in &answer.reply.cookies {
                if let Some((name, value)) = cookie.split_once('=') {
                    session.cookies.insert(name.to_owned(), value.to_owned());
                }
            }
        }
        Ok((number, answer))
    }
}

/// What the player asks about a song.
fn question(video: &str) -> Value {
    json!({
        "context": {"client": {
            "clientName": "VISIONOS",
            "clientVersion": PLAYER.1,
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "userAgent": PLAYER_BROWSER,
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "hl": "en",
            "timeZone": "UTC",
            "utcOffsetMinutes": 0,
        }},
        "videoId": video,
        "playbackContext": {"contentPlaybackContext": {"html5Preference": "HTML5_PREF_WANTS"}},
        "contentCheckOk": true,
        "racyCheckOk": true,
    })
}

/// The name that a page gives its visitor, which may still be coming. It was looked for up to
/// `searched` before.
fn visitor(page: &[u8], searched: &mut usize) -> Option<String> {
    const NAME: &[u8] = b"\"VISITOR_DATA\":";
    let new = page.get(*searched..)?;
    let Some(at) = new.windows(NAME.len()).position(|part| part == NAME) else {
        *searched = page.len().saturating_sub(NAME.len());
        return None;
    };
    *searched += at;
    let rest = new.get(at + NAME.len()..)?;
    let mut values = serde_json::Deserializer::from_slice(rest).into_iter::<String>();
    // It goes into a header.
    let is_plain = |name: &String| !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic());
    values.next()?.ok().filter(is_plain)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    playability_status: Playability,
    video_details: Option<Details>,
    streaming_data: Option<Streams>,
}

#[derive(Debug, Deserialize)]
struct Playability {
    status: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    video_id: String,
    length_seconds: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Streams {
    #[serde(default)]
    adaptive_formats: Vec<Value>,
}

/// One form in which the site has a song.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Offer {
    url: Option<String>,
    mime_type: String,
    bitrate: Option<f64>,
    average_bitrate: Option<f64>,
    content_length: Option<String>,
    approx_duration_ms: Option<String>,
    audio_quality: String,
    audio_channels: u32,
    is_drc: bool,
    audio_track: Option<Voice>,
    /// Of something that is still going on.
    target_duration_sec: Option<f64>,
    #[serde(rename = "type")]
    kind: Option<String>,
    drm_families: Option<Value>,
    loudness_db: Option<f32>,
    width: u32,
    height: u32,
    fps: u32,
    init_range: Option<Bytes>,
    index_range: Option<Bytes>,
}

/// From a byte of a file to another one, as the site writes it.
#[derive(Debug, Deserialize)]
struct Bytes {
    start: String,
    end: String,
}

impl Bytes {
    fn range(&self) -> Option<RangeInclusive<u64>> {
        let (start, end) = (self.start.parse().ok()?, self.end.parse().ok()?);
        (start <= end).then_some(start..=end)
    }
}

/// The language of an offer, where there are several.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Voice {
    display_name: String,
    audio_is_default: bool,
}

impl Offer {
    /// Whether it can be fetched from its address as one file. An address with the parameter `n`
    /// holds a riddle and is slow until that is solved, which is for `yt-dlp`.
    fn is_plain(&self) -> bool {
        let is_open = |url: &String| {
            let mut parameters = url.split(['?', '&']).skip(1);
            url.starts_with("http") && parameters.all(|one| !one.starts_with("n="))
        };
        self.url.as_ref().is_some_and(is_open)
            && self.target_duration_sec.is_none()
            && self.kind.as_deref() != Some("FORMAT_STREAM_TYPE_OTF")
            && self.drm_families.is_none()
    }

    fn is(&self, container: &str) -> bool {
        let kind = self.mime_type.split(';').next().unwrap_or_default();
        kind.trim_end().strip_prefix("audio/") == Some(container)
    }

    fn is_sound(&self) -> bool {
        self.mime_type.starts_with("audio/")
    }

    /// It as pictures of a video that is so long.
    fn pictures(&self, length: Option<Duration>) -> Option<Pictures> {
        Some(Pictures {
            url: self.url.clone()?,
            headers: headers(),
            duration: length,
            head: self.init_range.as_ref()?.range()?,
            index: self.index_range.as_ref()?.range()?,
            width: self.width,
            height: self.height,
            rate: self.fps,
        })
    }

    /// Bits per second.
    fn rate(&self) -> f64 {
        self.average_bitrate.or(self.bitrate).unwrap_or(f64::MAX)
    }

    /// What is better about it than about another, the most important first, as `yt-dlp` orders
    /// them. `length` is that of the song, to find one that broke while it was made.
    fn worth(&self, length: Option<Duration>) -> impl Ord + use<> {
        let own = self.approx_duration_ms.as_ref();
        let own = own
            .and_then(|ms| ms.parse().ok())
            .map(Duration::from_millis);
        let is_whole = own.zip(length).is_none_or(|(own, all)| own >= all / 2);
        let voice = self.audio_track.as_ref().map_or(-1, |voice| {
            let name = voice.display_name.to_lowercase();
            if name.contains("descriptive") {
                -10
            } else if name.contains("original") {
                10
            } else if voice.audio_is_default {
                5
            } else {
                -1
            }
        });
        let quality = match self.audio_quality.as_str() {
            "AUDIO_QUALITY_HIGH" => 8,
            "AUDIO_QUALITY_MEDIUM" => 6,
            "AUDIO_QUALITY_LOW" => 4,
            "AUDIO_QUALITY_ULTRALOW" => 2,
            _ => 0,
        };
        // The same with its loud and quiet parts pulled together is half a step worse.
        let quality = quality - i32::from(self.is_drc);
        let is_opus = self.mime_type.contains("opus");
        let bytes: u64 = self
            .content_length
            .as_ref()
            .and_then(|bytes| bytes.parse().ok())
            .unwrap_or_default();
        (
            is_whole,
            voice,
            quality,
            self.audio_channels,
            is_opus,
            bytes,
        )
    }
}

/// The best offer of those wanted: in the container that is preferred, else in the other, else in
/// any, and only if there is none that is small enough a larger one.
fn choose(offers: &[Offer], want: Want, length: Option<Duration>) -> Option<&Offer> {
    /// The most that counts as saving, in bits per second.
    const SAVING: f64 = 80_000.0;
    offers
        .iter()
        .filter(|offer| offer.is_sound() && offer.is_plain())
        .min_by_key(|offer| {
            let is_too_large = want.saver && offer.rate() > SAVING;
            let place = match (offer.is("webm"), offer.is("mp4")) {
                // Without one that is small enough the container does not matter either.
                _ if is_too_large => 0,
                (true, _) => u8::from(want.second),
                (_, true) => u8::from(!want.second),
                _ => 2,
            };
            (is_too_large, place, Reverse(offer.worth(length)))
        })
}

/// The best of the pictures with at most `tall` lines: the largest, no more a second than are
/// shown, and in the older of two forms, which has twice the bytes and is read with half the work.
/// Only an MP4 has an index that is read here. A film that stands on its end is as large as one that
/// lies.
fn choose_pictures(offers: &[Offer], tall: u32) -> Option<&Offer> {
    let lines = |offer: &Offer| offer.width.min(offer.height);
    let is_film = |offer: &&Offer| {
        offer.mime_type.starts_with("video/mp4")
            && offer.is_plain()
            && (1..=tall).contains(&lines(offer))
    };
    offers.iter().filter(is_film).max_by_key(|offer| {
        let is_calm = offer.fps <= 30;
        (lines(offer), is_calm, offer.mime_type.contains("avc1"))
    })
}

/// What a file is asked for with.
fn headers() -> Vec<(String, String)> {
    let mut headers = vec![("User-Agent", BROWSER)];
    headers.extend(MANNERS);
    let own = |(name, value): (&str, &str)| (name.to_owned(), value.to_owned());
    headers.into_iter().map(own).collect()
}

/// Reads what the site told the player about a video: how long it is, and all of its forms.
fn offers(answer: &[u8], video: &str) -> Result<(Option<Duration>, Vec<Offer>), Miss> {
    let answer: Answer = serde_json::from_slice(answer).map_err(|_| Miss::Strange)?;
    if answer.playability_status.status != "OK" {
        return Err(Miss::Refused);
    }
    // The site answers with another song when it does not want to be asked.
    let about = answer.video_details.ok_or(Miss::Strange)?;
    if about.video_id != video {
        return Err(Miss::Refused);
    }
    let length = about.length_seconds;
    let length = length.and_then(|seconds| wire::length(seconds.parse().ok()));
    let offers = answer
        .streaming_data
        .into_iter()
        .flat_map(|streams| streams.adaptive_formats)
        // One of another shape costs only itself.
        .filter_map(|offer| serde_json::from_value(offer).ok())
        .collect();
    Ok((length, offers))
}

/// The sound of a song, of what the site told the player about it.
fn read(answer: &[u8], video: &str, want: Want) -> Result<Sound, Miss> {
    let (length, offers) = offers(answer, video)?;
    let chosen = choose(&offers, want, length).ok_or(Miss::Strange)?;
    let above_zero = offers.iter().find_map(|offer| offer.loudness_db);
    Ok(Sound {
        url: chosen.url.clone().unwrap_or_default(),
        headers: headers(),
        duration: length,
        loudness: above_zero
            .map(|above| above + LOUDNESS_OF_ZERO)
            .filter(|loudness| loudness.is_finite()),
        how: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::visitor;

    /// The page comes in pieces that end anywhere, also in the name.
    #[test]
    fn the_visitor_is_found_as_soon_as_their_name_is_whole() {
        let page = br#"{"VISITOR":1,"VISITOR_DATA":"a\u003db","VISITOR_DATA":"other"}"#;
        let whole = page.iter().position(|byte| *byte == b'b').unwrap() + 2;
        for piece in 1..page.len() {
            let mut searched = 0;
            let mut have = 0;
            let found = loop {
                have = page.len().min(have + piece);
                if let Some(name) = visitor(&page[..have], &mut searched) {
                    break name;
                }
                assert!(have < whole, "{have} bytes are enough");
            };
            assert_eq!(found, "a=b");
        }
    }

    #[test]
    fn a_name_that_does_not_fit_a_header_is_none() {
        for page in [
            "",
            "x",
            "\"VISITOR_DATA\":3",
            "\"VISITOR_DATA\":\"\"",
            "\"VISITOR_DATA\":\"a\\nb\"",
        ] {
            assert_eq!(visitor(page.as_bytes(), &mut 0), None);
        }
    }
}
