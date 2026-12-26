//! Playing every song about equally loud.
//!
//! A song keeps the factor it begins with to its end, so nothing moves while somebody listens.
//! The factor comes from the best that is known at that moment, and the next song is given to the
//! sound engine before that, so what is measured after that follows it there:
//!
//! 1. What was measured. Every song is measured once, right after its download, and remembered.
//!    The next song is fetched well before its turn, so it is measured by then.
//! 2. What the catalogue says. That is for a song that is clicked and was never here. It comes with
//!    the address of the sound. The number is as good as ours;
//!    the peak is not known and taken to be full scale.
//! 3. [`ASSUMED`], when neither is there. Waiting for the measurement would delay the start by a
//!    second, and correcting it later would be heard.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use sung_audio::Gauge;
use sung_model::{QueueItem, Track, TrackId};
use sung_store::{Loudness, Store};

use crate::core::Message;
use crate::kept::Kept;

/// How loud songs should be, in LUFS. It is what the large streaming services use, so Sung is as
/// loud as they are, and most music is louder, so it is turned down and loses nothing.
const TARGET: f32 = -14.0;
/// The highest true peak, in dBTP. EBU R128 allows no more; it leaves room for the converters
/// after us. A quiet song with high peaks therefore stays quieter than the target.
const CEILING: f32 = -1.0;
/// The most a song is raised, in dB. More would mostly raise its noise.
const MOST: f32 = 12.0;
/// What is taken for a song nothing is known about: what recent popular music measures.
const ASSUMED: Loudness = Loudness {
    integrated: -9.0,
    peak: 0.0,
};
/// What is measured for silence.
const SILENCE: f32 = -70.0;
/// Songs of an album further below its mean than this do not count for it, as quiet passages do
/// not count for a song.
const GATE: f32 = 10.0;
/// The most songs waiting to be measured. Beyond that the oldest is left for its next time.
const WAITING: usize = 8;
/// The most songs whose level the person changed. The ones changed longest ago are forgotten.
const TRIMS: usize = 2_000;
/// The furthest a person can change a level, in dB each way.
const FURTHEST: f32 = 12.0;

/// How loud one song is to be played.
#[derive(Debug, Default)]
pub(crate) struct Level {
    loudness: Option<Loudness>,
    /// The gain of its whole album in dB, which keeps the songs' levels to each other.
    album: Option<f32>,
    /// The gain of the song before it on the same album.
    before: Option<f32>,
    /// The gain it began with.
    chosen: Option<f32>,
    /// What the person adds to that, in dB.
    trim: f32,
}

impl Level {
    /// The factor for the samples. The same every time once it was asked for.
    fn factor(&mut self, even: bool) -> f32 {
        let gain = *self.chosen.get_or_insert_with(|| {
            let own = gain(self.loudness.unwrap_or(ASSUMED));
            match (self.album, self.before) {
                _ if !even => 0.0,
                (Some(album), _) => album,
                // Not all songs of the album are known. A quieter song after a louder one keeps
                // its distance; a louder one is turned down on its own account, or a soft
                // opening would make the whole album too loud.
                (None, Some(before)) => own.min(before),
                (None, None) => own,
            }
        });
        10_f32.powf((gain + self.trim) / 20.0)
    }

    /// What the catalogue said, unless better is known.
    pub(crate) fn said(&mut self, integrated: f32) {
        self.loudness.get_or_insert(Loudness {
            integrated,
            peak: 0.0,
        });
    }

    /// The gain it began with stays, and what the person adds changes.
    pub(crate) fn set_trim(&mut self, trim: f32) {
        self.trim = trim;
    }

    pub(crate) fn measured(&mut self, loudness: Loudness) {
        self.loudness = Some(loudness);
    }
}

/// The gain in dB that brings a sound to the target as far as its peak allows.
fn gain(loudness: Loudness) -> f32 {
    if loudness.integrated <= SILENCE {
        return 0.0;
    }
    (TARGET - loudness.integrated)
        .min(CEILING - loudness.peak)
        .min(MOST)
}

/// The loudness of songs as one: the mean of their energy over their length.
fn together(songs: &[(Loudness, f32)]) -> Option<Loudness> {
    let mean = |above: f32| {
        let heard = songs.iter().filter(|(song, _)| song.integrated > above);
        let (energy, time) = heard.fold((0.0, 0.0), |(energy, time), (song, length)| {
            let power = 10_f32.powf(song.integrated / 10.0);
            (energy + power * length, time + length)
        });
        (time > 0.0).then(|| 10.0 * (energy / time).log10())
    };
    let integrated = mean(mean(SILENCE)? - GATE)?;
    let peaks = songs.iter().map(|(song, _)| song.peak);
    Some(Loudness {
        integrated,
        peak: peaks.fold(SILENCE, f32::max),
    })
}

/// Knows or finds out how loud songs are.
#[derive(Debug)]
pub(crate) struct Levels {
    store: Arc<Store>,
    inbox: Sender<Message>,
    even: bool,
    /// One at a time.
    measuring: Option<(TrackId, Gauge)>,
    waiting: VecDeque<(TrackId, PathBuf)>,
    /// What the person adds to the level of some songs, in dB.
    trims: Kept<f32>,
}

impl Levels {
    pub(crate) fn new(
        store: Arc<Store>,
        inbox: Sender<Message>,
        trims: Vec<(TrackId, f32)>,
    ) -> Self {
        Self {
            trims: Kept::new(trims, TRIMS),
            store,
            inbox,
            even: true,
            measuring: None,
            waiting: VecDeque::new(),
        }
    }

    fn known(&self, id: &TrackId) -> Option<Loudness> {
        // A library that cannot be read has said so elsewhere.
        self.store.loudness(id).ok().flatten()
    }

    /// Looks up a song. Where it stands is for [`Self::place`].
    pub(crate) fn open(&self, id: &TrackId) -> Level {
        Level {
            loudness: self.known(id),
            trim: self.trim(id),
            ..Level::default()
        }
    }

    /// Whether the catalogue should say how loud a song is.
    pub(crate) fn asks(&self, level: &Level) -> bool {
        self.even && level.loudness.is_none()
    }

    /// Puts a song where it will be heard. `album` holds the rows of the queue around it that are
    /// of the same album, itself included, and `before` the level of the one that leads to it.
    pub(crate) fn place(&self, level: &mut Level, album: &[QueueItem], before: Option<&Level>) {
        level.album = match before {
            // Decided by its first song, for all of them.
            Some(before) => before.album,
            None => self.album(album),
        };
        level.before = before.and_then(|before| before.chosen);
        level.chosen = None;
    }

    /// The gain for an album, if all its songs were measured.
    fn album(&self, rows: &[QueueItem]) -> Option<f32> {
        if rows.len() < 2 {
            return None;
        }
        let songs: Option<Vec<_>> = rows
            .iter()
            .map(|row| {
                let length = row
                    .track
                    .duration
                    .map_or(1.0, |length| length.as_secs_f32());
                Some((self.known(&row.track.id)?, length))
            })
            .collect();
        Some(gain(together(&songs?)?))
    }

    /// The factor a song is played with.
    pub(crate) fn factor(&self, level: &mut Level) -> f32 {
        level.factor(self.even)
    }

    /// What the person adds to the level of a song, in dB.
    pub(crate) fn trim(&self, id: &TrackId) -> f32 {
        self.trims.get(id).copied().unwrap_or(0.0)
    }

    /// All of them.
    pub(crate) fn trims(&self) -> Vec<(TrackId, f32)> {
        self.trims.rows()
    }

    /// Changes that, in steps of half a decibel, and keeps it. 0 forgets it.
    pub(crate) fn set_trim(&mut self, id: &TrackId, trim: f32) {
        if !trim.is_finite() {
            return;
        }
        let trim = (trim.clamp(-FURTHEST, FURTHEST) * 2.0).round() / 2.0;
        self.trims.put(id, (trim != 0.0).then_some(trim));
        self.store.save_trims(&self.trims.rows());
    }

    /// Turns this on or off. Returns whether that is a change.
    pub(crate) fn set_even(&mut self, even: bool) -> bool {
        if !even {
            self.measuring = None;
            self.waiting.clear();
        }
        std::mem::replace(&mut self.even, even) != even
    }

    /// The factor by what is known now, for a song that has not begun and after a change of the
    /// setting.
    pub(crate) fn factor_again(&self, level: &mut Level) -> f32 {
        level.chosen = None;
        level.factor(self.even)
    }

    /// Measures a song that is on this computer, unless that was done. [`Message::Measured`]
    /// follows.
    pub(crate) fn measure(&mut self, id: &TrackId, path: PathBuf) {
        let queued = |(other, _): &(TrackId, PathBuf)| other == id;
        let busy = self
            .measuring
            .as_ref()
            .is_some_and(|(other, _)| other == id);
        if !self.even || busy || self.waiting.iter().any(queued) || self.known(id).is_some() {
            return;
        }
        if self.waiting.len() == WAITING {
            self.waiting.pop_front();
        }
        self.waiting.push_back((id.clone(), path));
        self.go_on();
    }

    fn go_on(&mut self) {
        while self.measuring.is_none()
            && let Some((id, path)) = self.waiting.pop_front()
        {
            let (inbox, name) = (self.inbox.clone(), id.clone());
            let gauge = Gauge::start(&path, move |answer| {
                let _ = inbox.send(Message::Measured(name, answer));
            });
            // Without a thread for it the song is measured another time.
            self.measuring = gauge.ok().map(|gauge| (id, gauge));
        }
    }

    /// Takes a measurement and keeps it. A song that cannot be measured cannot be played either,
    /// and that is said by the player.
    pub(crate) fn measured(
        &mut self,
        id: &TrackId,
        answer: Result<sung_audio::Loudness, sung_audio::Error>,
    ) -> Option<Loudness> {
        self.measuring.take_if(|(measured, _)| measured == id);
        self.go_on();
        let answer = answer.ok()?;
        let loudness = Loudness {
            integrated: answer.integrated,
            peak: answer.peak,
        };
        self.store.keep_loudness(id.clone(), loudness);
        Some(loudness)
    }
}

/// Whether two songs are of one album.
pub(crate) fn same_album(a: &Track, b: &Track) -> bool {
    let (Some(first), Some(second)) = (&a.album, &b.album) else {
        return false;
    };
    if let (Some(first), Some(second)) = (&first.id, &second.id) {
        return first == second;
    }
    let artist = |track: &Track| track.artists.first().map(|artist| artist.name.clone());
    first.title == second.title && artist(a) == artist(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(integrated: f32, peak: f32) -> Loudness {
        Loudness { integrated, peak }
    }

    fn near(value: f32, wanted: f32) {
        assert!((value - wanted).abs() < 0.01, "{value} and not {wanted}");
    }

    #[test]
    fn a_song_comes_to_the_target_but_never_over_the_ceiling() {
        near(gain(at(-8.0, 0.5)), -6.0);
        near(gain(at(-20.0, -10.0)), 6.0);
        // Room for 2 dB only.
        near(gain(at(-20.0, -3.0)), 2.0);
        // At the target, and clipped by whoever made it.
        near(gain(at(-14.0, 1.0)), -2.0);
        near(gain(at(-50.0, -40.0)), MOST);
        near(gain(at(-70.0, -70.0)), 0.0);
    }

    #[test]
    fn an_album_is_as_loud_as_its_songs_together() {
        let same = [(at(-10.0, -1.0), 100.0), (at(-10.0, -0.2), 300.0)];
        let whole = together(&same).unwrap();
        near(whole.integrated, -10.0);
        near(whole.peak, -0.2);
        // Half the time at 10 and half at 100 times the energy: 10 lg 55.
        let mixed = [(at(-20.0, -9.0), 60.0), (at(-10.0, -9.0), 60.0)];
        near(together(&mixed).unwrap().integrated, -30.0 + 17.404);
        // An interlude does not make it quieter.
        let interlude = [(at(-10.0, -1.0), 100.0), (at(-40.0, -30.0), 100.0)];
        near(together(&interlude).unwrap().integrated, -10.0);
        assert_eq!(together(&[(at(-70.0, -70.0), 10.0)]), None);
    }

    #[test]
    fn what_a_song_began_with_stays() {
        let mut level = Level::default();
        near(20.0 * level.factor(true).log10(), -5.0);
        level.measured(at(-20.0, -10.0));
        near(20.0 * level.factor(true).log10(), -5.0);
        let mut off = Level::default();
        near(off.factor(false), 1.0);
    }

    #[test]
    fn what_was_measured_counts_more_than_what_was_said() {
        let mut level = Level::default();
        level.measured(at(-20.0, -10.0));
        level.said(-9.0);
        near(20.0 * level.factor(true).log10(), 6.0);
        let mut level = Level::default();
        level.said(-20.0);
        // The peak is not known, so it is not raised.
        near(20.0 * level.factor(true).log10(), -1.0);
    }

    #[test]
    fn the_songs_of_an_album_keep_their_distance() {
        let song = |loudness, album, before| Level {
            loudness: Some(loudness),
            album,
            before,
            ..Level::default()
        };
        let quiet = at(-24.0, -12.0);
        near(
            20.0 * song(quiet, Some(-3.0), Some(1.0)).factor(true).log10(),
            -3.0,
        );
        // A quiet one after a loud one stays quiet, a loud one after a quiet one does not get
        // louder than any other song.
        near(
            20.0 * song(quiet, None, Some(-6.0)).factor(true).log10(),
            -6.0,
        );
        let loud = at(-8.0, 0.0);
        near(
            20.0 * song(loud, None, Some(9.0)).factor(true).log10(),
            -6.0,
        );
    }
}
