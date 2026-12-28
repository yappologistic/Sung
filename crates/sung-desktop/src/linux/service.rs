//! The two objects on the bus. Methods turn into [`Command`]s, properties are read from the
//! shared [`View`].

#![expect(
    clippy::unused_self,
    clippy::needless_pass_by_value,
    clippy::used_underscore_binding,
    reason = "the bus sets the shape of a method, whether or not its body needs every part"
)]

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use sung_model::{Command, Repeat, Setting};
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::{ObjectPath, Variant};

use super::metadata::{self, micros};
use crate::identity::Identity;
use crate::view::View;

/// `org.mpris.MediaPlayer2`: which program this is.
pub(crate) struct Application(pub(crate) Identity);

#[interface(name = "org.mpris.MediaPlayer2")]
impl Application {
    /// Another window cannot take the focus on Wayland without a token that MPRIS has no way to
    /// pass, so this says so instead of doing nothing.
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_raise(&self) -> bool {
        false
    }

    fn raise(&self) {}

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_quit(&self) -> bool {
        false
    }

    fn quit(&self) {}

    #[zbus(property(emits_changed_signal = "const"))]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn identity(&self) -> &str {
        self.0.name
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn desktop_entry(&self) -> &str {
        self.0.desktop_entry
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

/// `org.mpris.MediaPlayer2.Player`: what plays.
pub(crate) struct Player {
    pub(crate) view: Arc<RwLock<View>>,
    pub(crate) send: Arc<dyn Fn(Command) + Send + Sync>,
}

impl Player {
    fn seek_to(&self, target: Duration) {
        (self.send)(Command::Seek(target));
    }
}

#[interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        (self.send)(Command::Next);
    }

    fn previous(&self) {
        (self.send)(Command::Previous);
    }

    fn play_pause(&self) {
        (self.send)(Command::Toggle);
    }

    fn play(&self) {
        (self.send)(Command::Resume);
    }

    fn pause(&self) {
        (self.send)(Command::Pause);
    }

    /// Sung keeps its place in the song, which is what stopping means here.
    fn stop(&self) {
        (self.send)(Command::Pause);
    }

    /// "If the value would mean seeking beyond the end of the track, act like a call to Next."
    /// Before the beginning is the beginning.
    fn seek(&self, offset: i64) {
        let (now, length) = {
            let view = self.view.read();
            (view.position(Instant::now()), view.length())
        };
        let Some(length) = length else { return };
        let by = Duration::from_micros(offset.unsigned_abs());
        if offset < 0 {
            self.seek_to(now.saturating_sub(by));
        } else if now + by >= length {
            (self.send)(Command::Next);
        } else {
            self.seek_to(now + by);
        }
    }

    /// A position for another track, or outside this one, is ignored, as the specification asks.
    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let (current, length) = {
            let view = self.view.read();
            (metadata::track_id(&view), view.length())
        };
        if let (Ok(position), Some(length)) = (u64::try_from(position), length) {
            let position = Duration::from_micros(position);
            if track_id.as_str() == current && position <= length {
                self.seek_to(position);
            }
        }
    }

    fn open_uri(&self, _uri: &str) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::NotSupported(
            "Sung opens no addresses".into(),
        ))
    }

    #[zbus(signal)]
    pub(crate) async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &'static str {
        self.view.read().status()
    }

    #[zbus(property)]
    fn loop_status(&self) -> &'static str {
        self.view.read().repeat()
    }

    #[zbus(property)]
    fn set_loop_status(&self, status: &str) -> zbus::fdo::Result<()> {
        let repeat = match status {
            "None" => Repeat::Off,
            "Playlist" => Repeat::All,
            "Track" => Repeat::One,
            other => return Err(zbus::fdo::Error::InvalidArgs(other.into())),
        };
        (self.send)(Command::Repeat(repeat));
        Ok(())
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        self.view.read().snapshot.player.shuffle
    }

    #[zbus(property)]
    fn set_shuffle(&self, on: bool) {
        (self.send)(Command::Shuffle(on));
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        let view = self.view.read();
        if view.snapshot.player.muted {
            0.0
        } else {
            f64::from(view.snapshot.player.volume)
        }
    }

    #[zbus(property)]
    fn set_volume(&self, volume: f64) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a volume needs no more than seven digits"
        )]
        (self.send)(Command::Volume(volume.clamp(0.0, 1.0) as f32));
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Variant<'static>> {
        metadata::metadata(&self.view.read())
    }

    /// Changes all the time, so it is never announced: whoever shows it counts along and
    /// listens for `Seeked`.
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        micros(self.view.read().position(Instant::now()))
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        f64::from(self.view.read().snapshot.speed) / 100.0
    }

    /// "If the value would be 0, act like a call to Pause." Beyond the limits is the limit.
    #[zbus(property)]
    fn set_rate(&self, rate: f64) {
        if rate == 0.0 {
            return (self.send)(Command::Pause);
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it is between 50 and 200, and no number at all becomes 0, which is 50 there"
        )]
        let percent = (rate.clamp(0.5, 2.0) * 100.0).round() as u16;
        (self.send)(Command::Set(Setting::Speed(percent)));
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn minimum_rate(&self) -> f64 {
        0.5
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn maximum_rate(&self) -> f64 {
        2.0
    }

    #[zbus(property)]
    pub(crate) fn can_go_next(&self) -> bool {
        self.view.read().has_track()
    }

    #[zbus(property)]
    pub(crate) fn can_go_previous(&self) -> bool {
        self.view.read().has_track()
    }

    #[zbus(property)]
    pub(crate) fn can_play(&self) -> bool {
        self.view.read().snapshot.playable
    }

    #[zbus(property)]
    pub(crate) fn can_pause(&self) -> bool {
        self.view.read().has_track()
    }

    #[zbus(property)]
    pub(crate) fn can_seek(&self) -> bool {
        self.view.read().can_seek()
    }

    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
}
