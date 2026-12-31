//! The lyrics of the current song.
//!
//! Words the person chose come first, then those in a file beside the music, then those of the place
//! the song is from, which is the catalogue or the music server, if they have times, then
//! lrclib.net's, then those of that place without times.
//!
//! The catalogue has times for lines only. Where light runs through words or letters, lrclib.net is
//! asked for the time of each word as well, and only those times are taken over.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use sung_catalog::{Catalog, Ticket};
use sung_language::tr;
use sung_lyrics::Lrclib;
use sung_model::{Loadable, LyricLine, Lyrics, LyricsSource, Problem, Source, Track, TrackId};
use sung_net::{Cancel, CancelOnDrop};
use sung_server::{Connection, Trouble};
use sung_store::{SavedLyrics, Store};

use crate::core::Message;
use crate::jobs::Jobs;
use crate::reading;

/// Songs whose lyrics are remembered, for going back and for a song that repeats.
const REMEMBERED: usize = 20;

/// The largest file with words, in bytes.
const LARGEST: u64 = 256 << 10;

/// What stands before words that were chosen on lrclib.net: the tag a file in this format has for
/// what made it. Without it they are from a file.
const FROM_LRCLIB: &str = "[re:lrclib.net]\n";

/// A file with words that somebody chose for a song: what is in it, or why it cannot be used.
#[derive(Debug)]
pub(crate) struct Chosen {
    track: Arc<Track>,
    text: Result<String, String>,
}

/// An answer about lyrics.
#[derive(Debug)]
pub(crate) enum Found {
    /// The text of a file beside the music.
    Beside(Option<String>),
    InCatalog(Result<Option<Vec<LyricLine>>, sung_catalog::Error>),
    /// In the form of a file, with times or without.
    AtServer(Result<Option<String>, Trouble>),
    AtLrclib(Result<Option<Lyrics>, sung_net::Error>),
    /// Words with a time for each, for a song that has some with times for its lines.
    Finer(Result<Option<Lyrics>, sung_net::Error>),
}

/// Where the search is. Dropping it ends the search.
#[derive(Debug)]
enum Search {
    Done,
    InCatalog {
        /// Withdraws the question when dropped, which is all it is for.
        _ticket: Ticket,
    },
    /// At the music server, at lrclib.net or on the disk.
    Afar {
        _cancel: CancelOnDrop,
    },
}

/// The words of a song that was on.
#[derive(Debug)]
struct Remembered {
    id: TrackId,
    lyrics: Option<Lyrics>,
    /// Whether somebody was asked for a time for each word, whatever came of it.
    is_fine: bool,
}

#[derive(Debug)]
pub(crate) struct Words {
    catalog: Arc<Catalog>,
    lrclib: Arc<Lrclib>,
    server: Connection,
    inbox: Sender<Message>,
    track: Option<Arc<Track>>,
    /// Counts songs, so that a late answer about another one is recognised.
    number: u64,
    search: Search,
    /// The words of the song's own place without times, while better ones are looked for.
    plain: Option<Lyrics>,
    /// Why a source had no answer.
    problem: Option<Problem>,
    /// Milliseconds the person moved the words by.
    shift: i32,
    /// Whether lines in other letters have Latin ones beneath.
    latin: bool,
    /// Whether a time for each word is of use.
    by_word: bool,
    /// The words as their source has them.
    found: Option<Lyrics>,
    view: Arc<Loadable<Option<Lyrics>>>,
    remembered: VecDeque<Remembered>,
    /// After what cancels them.
    jobs: Jobs,
}

impl Words {
    pub(crate) fn new(
        catalog: Arc<Catalog>,
        lrclib: Arc<Lrclib>,
        server: Connection,
        inbox: Sender<Message>,
    ) -> Self {
        Self {
            catalog,
            lrclib,
            server,
            inbox,
            track: None,
            number: 0,
            search: Search::Done,
            plain: None,
            problem: None,
            shift: 0,
            latin: false,
            by_word: false,
            found: None,
            view: Arc::new(Loadable::Ready(None)),
            remembered: VecDeque::new(),
            jobs: Jobs::default(),
        }
    }

    pub(crate) fn view(&self) -> &Arc<Loadable<Option<Lyrics>>> {
        &self.view
    }

    /// Looks for the words of the current song, unless it still is the same one.
    pub(crate) fn follow(&mut self, track: Option<&Arc<Track>>, online: bool, store: &Store) {
        if self.track.as_ref().map(|track| &track.id) == track.map(|track| &track.id) {
            return;
        }
        // A library that cannot be read has said so elsewhere.
        let saved = track.map(|track| store.lyrics(&track.id).unwrap_or_default());
        self.begin(track.cloned(), saved.unwrap_or_default(), online);
    }

    /// Looks for the words of a song. `saved` is what the person chose for it.
    fn begin(&mut self, track: Option<Arc<Track>>, saved: SavedLyrics, online: bool) {
        self.track = track;
        self.number += 1;
        self.search = Search::Done;
        self.plain = None;
        self.problem = None;
        self.shift = saved.shift;
        let Some(track) = self.track.clone() else {
            return self.show(None);
        };
        if let Some(text) = saved.text {
            return self.show(kept(&text, track.duration));
        }
        let known = self.remembered.iter().find(|song| song.id == track.id);
        if let Some(song) = known {
            self.show(song.lyrics.clone());
            return self.ask_finer(online);
        }
        self.found = None;
        self.view = Arc::new(Loadable::Loading);
        match track.source {
            Source::Subsonic | Source::Jellyfin => self.ask_server(online),
            Source::Local => self.look_beside(&track, online),
            Source::YouTube => {
                let (inbox, number) = (self.inbox.clone(), self.number);
                let ticket = self.catalog.lyrics(&track.remote, move |answer| {
                    let _ = inbox.send(Message::Words(number, Found::InCatalog(answer)));
                });
                self.search = Search::InCatalog { _ticket: ticket };
            }
            Source::AppleMusic => self.ask_lrclib(online),
        }
    }

    /// Reads a file with words for a song on a thread of its own.
    pub(crate) fn choose(&mut self, track: Arc<Track>, file: PathBuf) -> Result<(), String> {
        let inbox = self.inbox.clone();
        let started = self.jobs.start(move || {
            let text = match read(&file) {
                Ok(text) if sung_lyrics::parse(&text, None).is_empty() => {
                    Err(tr!("There are no lyrics in that file").to_owned())
                }
                Ok(text) => Ok(text),
                Err(error) => Err(tr!("The lyrics could not be read: {error}", error)),
            };
            let chosen = Box::new(Chosen { track, text });
            let _ = inbox.send(Message::OwnWords(chosen));
        });
        started.map_err(|error| error.to_string())
    }

    /// Keeps and shows the words out of such a file.
    pub(crate) fn chosen(
        &mut self,
        chosen: Chosen,
        online: bool,
        store: &Store,
    ) -> Result<(), String> {
        let Chosen { track, text } = chosen;
        self.keep(&track.id, text?, online, store);
        Ok(())
    }

    /// Keeps and shows words out of those there are on lrclib.net, or that there are to be none.
    pub(crate) fn take(&mut self, id: &TrackId, text: &str, online: bool, store: &Store) {
        let text = if text.is_empty() {
            String::new()
        } else {
            format!("{FROM_LRCLIB}{text}")
        };
        self.keep(id, text, online, store);
    }

    /// Whether lines in other letters are to have Latin ones beneath.
    pub(crate) fn set_latin(&mut self, on: bool) {
        if std::mem::replace(&mut self.latin, on) != on && self.found.is_some() {
            self.show_shifted();
        }
    }

    /// Whether a time for each word is of use.
    pub(crate) fn set_by_word(&mut self, on: bool, online: bool) {
        if !std::mem::replace(&mut self.by_word, on) && matches!(self.search, Search::Done) {
            self.ask_finer(online);
        }
    }

    fn keep(&mut self, id: &TrackId, text: String, online: bool, store: &Store) {
        store.save_words(id.clone(), Some(text.clone()));
        // What is on the disk may still be the state from before.
        if let Some(current) = self.track.take_if(|current| current.id == *id) {
            let shift = self.shift;
            let text = Some(text);
            self.begin(Some(current), SavedLyrics { text, shift }, online);
        }
    }

    /// Gives a song the words of its source again, at their time.
    pub(crate) fn forget(&mut self, id: &TrackId, online: bool, store: &Store) {
        store.save_words(id.clone(), None);
        store.save_shift(id.clone(), 0);
        if let Some(current) = self.track.take_if(|current| current.id == *id) {
            self.begin(Some(current), SavedLyrics::default(), online);
        }
    }

    /// Has the words of a song come later by so many milliseconds in all, or sooner.
    pub(crate) fn set_shift(&mut self, id: TrackId, by: i32, store: &Store) {
        let by = by.clamp(-Lyrics::SHIFT, Lyrics::SHIFT);
        if self.track.as_ref().is_some_and(|track| track.id == id) {
            if by == self.shift {
                return;
            }
            self.shift = by;
            if matches!(*self.view, Loadable::Ready(_)) {
                self.show_shifted();
            }
        }
        store.save_shift(id, by);
    }

    /// Asks everybody again about the current song.
    pub(crate) fn retry(&mut self, online: bool, store: &Store) {
        if let Some(track) = &self.track {
            self.remembered.retain(|song| song.id != track.id);
        }
        let track = self.track.take();
        self.follow(track.as_ref(), online, store);
    }

    /// Looks again, because the person chose other sources.
    pub(crate) fn restart(&mut self, online: bool, store: &Store) {
        self.remembered.clear();
        let track = self.track.take();
        self.follow(track.as_ref(), online, store);
    }

    pub(crate) fn found(&mut self, number: u64, found: Found, online: bool) {
        if number != self.number {
            return;
        }
        match found {
            Found::Beside(text) => {
                let length = self.track.as_ref().and_then(|track| track.duration);
                let lines = text.map(|text| sung_lyrics::parse(&text, length));
                self.plain = of(lines.unwrap_or_default(), LyricsSource::File);
                // Whoever put it there chose it, with times or without.
                if self.plain.is_some() {
                    self.finish(None);
                } else {
                    self.ask_lrclib(online);
                }
            }
            Found::InCatalog(answer) => {
                match answer {
                    Ok(lines) => {
                        self.plain = of(lines.unwrap_or_default(), LyricsSource::YouTube);
                    }
                    Err(sung_catalog::Error::Unavailable) => {}
                    Err(error) => self.problem = Some(error.into()),
                }
                self.go_on(online);
            }
            Found::AtServer(answer) => {
                match answer {
                    Ok(text) => {
                        let length = self.track.as_ref().and_then(|track| track.duration);
                        let lines = text.map(|text| sung_lyrics::parse(&text, length));
                        self.plain = of(lines.unwrap_or_default(), LyricsSource::Server);
                    }
                    // Its songs play from the disk all the same, and lrclib.net has the words.
                    Err(Trouble::Gone | Trouble::Elsewhere) => {}
                    Err(trouble) => self.problem = Some(trouble.into()),
                }
                self.go_on(online);
            }
            Found::Finer(answer) => self.refine(answer.ok().flatten()),
            Found::AtLrclib(Ok(lyrics)) => self.finish(lyrics),
            Found::AtLrclib(Err(error)) => {
                self.problem.get_or_insert(match error {
                    sung_net::Error::Offline(_) => Problem::Offline,
                    other => Problem::Other(other.to_string().into()),
                });
                self.finish(None);
            }
        }
    }

    /// Asks the next one unless there are words with times.
    fn go_on(&mut self, online: bool) {
        if self.plain.as_ref().is_some_and(Lyrics::timed) {
            self.finish(None);
            self.ask_finer(online);
        } else {
            self.ask_lrclib(online);
        }
    }

    fn look_beside(&mut self, track: &Track, online: bool) {
        let (cancel, file) = (
            Cancel::new(),
            Path::new(&*track.remote).with_extension("lrc"),
        );
        let guard = cancel.on_drop();
        let (inbox, number) = (self.inbox.clone(), self.number);
        let started = self.jobs.start(move || {
            let text = read(&file).ok().filter(|_| !cancel.is_cancelled());
            let _ = inbox.send(Message::Words(number, Found::Beside(text)));
        });
        match started {
            Ok(()) => self.search = Search::Afar { _cancel: guard },
            Err(_) => self.ask_lrclib(online),
        }
    }

    fn ask_server(&mut self, online: bool) {
        let Some(track) = self.track.clone() else {
            return;
        };
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (server, inbox, number) = (self.server.clone(), self.inbox.clone(), self.number);
        let started = self.jobs.start(move || {
            let answer = server.lyrics(&track, &cancel);
            let _ = inbox.send(Message::Words(number, Found::AtServer(answer)));
        });
        match started {
            Ok(()) => self.search = Search::Afar { _cancel: guard },
            Err(_) => self.ask_lrclib(online),
        }
    }

    fn ask_lrclib(&mut self, online: bool) {
        let Some(track) = self.track.clone().filter(|_| online) else {
            return self.finish(None);
        };
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (lrclib, inbox, number) = (Arc::clone(&self.lrclib), self.inbox.clone(), self.number);
        let started = self.jobs.start(move || {
            let answer = lrclib.find(&track, &cancel);
            let _ = inbox.send(Message::Words(number, Found::AtLrclib(answer)));
        });
        match started {
            Ok(()) => self.search = Search::Afar { _cancel: guard },
            Err(_) => self.finish(None),
        }
    }

    /// Asks lrclib.net for the time of each word of the song that is on, once, if it is one of the
    /// catalogue's and has its words from there with times for lines only.
    fn ask_finer(&mut self, online: bool) {
        let Some(track) = self.track.clone().filter(|_| online && self.by_word) else {
            return;
        };
        let has_lines = self.found.as_ref().is_some_and(|lyrics| {
            let rough = lyrics.lines.iter().all(|line| line.beats.is_empty());
            lyrics.source == LyricsSource::YouTube && lyrics.timed() && rough
        });
        let mut songs = self.remembered.iter_mut();
        let song = songs.find(|song| song.id == track.id && !song.is_fine);
        let Some(song) = song.filter(|_| has_lines && track.source == Source::YouTube) else {
            return;
        };
        song.is_fine = true;
        let cancel = Cancel::new();
        let guard = cancel.on_drop();
        let (lrclib, inbox, number) = (Arc::clone(&self.lrclib), self.inbox.clone(), self.number);
        let started = self.jobs.start(move || {
            let answer = lrclib.find_by_word(&track, &cancel);
            let _ = inbox.send(Message::Words(number, Found::Finer(answer)));
        });
        // Without them the words stay as they are.
        if started.is_ok() {
            self.search = Search::Afar { _cancel: guard };
        }
    }

    /// Takes the times of each word over into the words that are shown, if they are the same.
    fn refine(&mut self, finer: Option<Lyrics>) {
        self.search = Search::Done;
        let (Some(found), Some(finer)) = (&mut self.found, finer) else {
            return;
        };
        let Some(lines) = sung_lyrics::finer(&found.lines, &finer.lines) else {
            return;
        };
        found.lines = lines.into();
        let track = self.track.as_ref().map(|track| &track.id);
        let mut songs = self.remembered.iter_mut();
        if let Some(song) = songs.find(|song| Some(&song.id) == track) {
            song.lyrics.clone_from(&self.found);
        }
        self.show_shifted();
    }

    /// Every source was asked. `better` is what the last one had.
    fn finish(&mut self, better: Option<Lyrics>) {
        self.search = Search::Done;
        let plain = self.plain.take();
        let lyrics = match better {
            Some(better) if better.timed() || plain.is_none() => Some(better),
            _ => plain,
        };
        if let (None, Some(problem)) = (&lyrics, self.problem.take()) {
            self.view = Arc::new(Loadable::Failed(problem));
            return;
        }
        if let Some(track) = &self.track {
            self.remembered.push_back(Remembered {
                id: track.id.clone(),
                lyrics: lyrics.clone(),
                is_fine: false,
            });
            if self.remembered.len() > REMEMBERED {
                self.remembered.pop_front();
            }
        }
        self.show(lyrics);
    }

    fn show(&mut self, lyrics: Option<Lyrics>) {
        self.found = lyrics;
        self.show_shifted();
    }

    fn show_shifted(&mut self) {
        let mut lyrics = self.found.clone();
        // Words without times have none to move.
        if let Some(lyrics) = lyrics.as_mut().filter(|_| self.shift != 0) {
            let mut lines = lyrics.lines.to_vec();
            sung_lyrics::shift(&mut lines, self.shift.into());
            lyrics.lines = lines.into();
            lyrics.shift = self.shift;
        }
        if let Some(lyrics) = lyrics.as_mut().filter(|_| self.latin) {
            let written = lyrics.lines.iter().map(|line| LyricLine {
                latin: sung_lyrics::latin(&line.text).map(Into::into),
                ..line.clone()
            });
            lyrics.lines = written.collect();
        }
        self.view = Arc::new(Loadable::Ready(lyrics));
    }
}

/// Reads a text that is small enough to be words.
fn read(file: &Path) -> std::io::Result<String> {
    let bytes = reading::read(file, LARGEST)?;
    let bytes = bytes.ok_or_else(|| std::io::Error::other(tr!("it is larger than 256 KB")))?;
    Ok(text(bytes))
}

/// The text in some bytes: UTF-8, UTF-16 if it says so, and otherwise the Latin letters that
/// Windows wrote for a long time, in which every byte is one.
fn text(bytes: Vec<u8>) -> String {
    let wide = |rest: &[u8], read: fn([u8; 2]) -> u16| {
        let (pairs, _) = rest.as_chunks::<2>();
        String::from_utf16_lossy(&pairs.iter().map(|pair| read(*pair)).collect::<Vec<_>>())
    };
    match &*bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => String::from_utf8(bytes)
            .unwrap_or_else(|error| error.as_bytes().iter().copied().map(char::from).collect()),
    }
}

/// The words that were chosen for a song. An empty text is the wish for none.
fn kept(text: &str, length: Option<Duration>) -> Option<Lyrics> {
    if text.is_empty() {
        return Some(Lyrics {
            lines: Arc::default(),
            source: LyricsSource::Nobody,
            shift: 0,
        });
    }
    let (source, text) = match text.strip_prefix(FROM_LRCLIB) {
        Some(text) => (LyricsSource::Chosen, text),
        None => (LyricsSource::File, text),
    };
    of(sung_lyrics::parse(text, length), source)
}

/// Lines as lyrics, or nothing if nobody sings.
fn of(lines: Vec<LyricLine>, source: LyricsSource) -> Option<Lyrics> {
    let sung = lines.iter().any(|line| !line.text.is_empty());
    sung.then(|| Lyrics {
        lines: lines.into(),
        source,
        shift: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_read_however_it_was_written() {
        let want = "[00:01]Für";
        let wide = |write: fn(u16) -> [u8; 2]| want.encode_utf16().flat_map(write).collect();
        let little: Vec<u8> = wide(u16::to_le_bytes);
        let big: Vec<u8> = wide(u16::to_be_bytes);
        for bytes in [
            want.as_bytes().to_vec(),
            [&[0xff, 0xfe][..], &little, &[7]].concat(),
            [&[0xfe, 0xff][..], &big].concat(),
            b"[00:01]F\xfcr".to_vec(),
        ] {
            assert_eq!(text(bytes), want);
        }
    }
}
