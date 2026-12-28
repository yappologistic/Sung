//! The player controls of macOS: in the menu bar, on the lock screen, on the keys and on headphones.
//! <https://developer.apple.com/documentation/mediaplayer/becoming-a-now-playable-app>
//!
//! All of it is done on the main thread, whose loop also brings what is asked for.

use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::Duration;

use block2::RcBlock;
use objc2::AnyThread as _;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::NSImage;
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSArray, NSData, NSMutableDictionary, NSNumber, NSString};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPChangePlaybackRateCommandEvent,
    MPChangeRepeatModeCommandEvent, MPChangeShuffleModeCommandEvent, MPMediaItemArtwork,
    MPMediaItemPropertyAlbumTitle, MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork,
    MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter,
    MPNowPlayingInfoMediaType, MPNowPlayingInfoPropertyElapsedPlaybackTime,
    MPNowPlayingInfoPropertyMediaType, MPNowPlayingInfoPropertyPlaybackRate,
    MPNowPlayingPlaybackState, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus, MPRepeatType, MPShuffleType,
};

use super::queue;
use crate::media::{Asked, Now, Repeat, State};

/// The side of the picture that is offered, in points. The system scales it to what it shows.
const SIDE: f64 = 512.0;
/// The speeds a song can be played at.
const RATES: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

type Ask = Arc<dyn Fn(Asked) + Send + Sync>;

thread_local! {
    /// The cover that is shown, on the main thread. The system reads one anew that it does not
    /// know, so the same one is given again when only something else is new.
    static COVER: RefCell<Option<(PathBuf, Retained<MPMediaItemArtwork>)>> =
        const { RefCell::new(None) };
}

/// Sung in them. Dropping it leaves them.
#[derive(Debug)]
pub struct Controls {
    _private: (),
}

impl Controls {
    /// Joins them. `asked` is called on the main thread.
    #[expect(clippy::unnecessary_wraps, reason = "Windows may refuse")]
    pub fn start(asked: impl Fn(Asked) + Send + Sync + 'static) -> io::Result<Self> {
        let ask: Ask = Arc::new(asked);
        queue::main(move || listen(&ask));
        Ok(Self { _private: () })
    }

    /// Shows what is now.
    #[expect(
        clippy::unused_self,
        reason = "on Windows they have an object of their own"
    )]
    pub fn show(&mut self, now: &Now) {
        let now = now.clone();
        queue::main(move || show(&now));
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        queue::main(|| {
            #[expect(unsafe_code, reason = "calls of the system")]
            // SAFETY: they have no conditions. Nobody else in this program listens for these
            // commands.
            unsafe {
                for command in all(&MPRemoteCommandCenter::sharedCommandCenter()) {
                    command.removeTarget(None);
                }
                let center = MPNowPlayingInfoCenter::defaultCenter();
                center.setPlaybackState(MPNowPlayingPlaybackState::Stopped);
                center.setNowPlayingInfo(None);
            }
            COVER.take();
        });
    }
}

/// Everything Sung does when it is asked.
fn all(commands: &MPRemoteCommandCenter) -> [Retained<MPRemoteCommand>; 10] {
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: they have no conditions.
    unsafe {
        [
            commands.playCommand(),
            commands.pauseCommand(),
            commands.stopCommand(),
            commands.togglePlayPauseCommand(),
            commands.nextTrackCommand(),
            commands.previousTrackCommand(),
            commands.changePlaybackPositionCommand().into_super(),
            commands.changePlaybackRateCommand().into_super(),
            commands.changeShuffleModeCommand().into_super(),
            commands.changeRepeatModeCommand().into_super(),
        ]
    }
}

/// What a command asks for. Nothing if it is not what it should be.
type Read = fn(&MPRemoteCommandEvent) -> Option<Asked>;

fn listen(ask: &Ask) {
    let on = |command: &MPRemoteCommand, read: Read| {
        let ask = Arc::clone(ask);
        let handler = RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| {
            #[expect(unsafe_code, reason = "the event is lent to the handler")]
            // SAFETY: the system gives the handler an event that is there until it returns.
            let event = unsafe { event.as_ref() };
            read(event).map_or(MPRemoteCommandHandlerStatus::CommandFailed, |asked| {
                ask(asked);
                MPRemoteCommandHandlerStatus::Success
            })
        });
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the system keeps the block, and what the block has may go to any thread.
        unsafe {
            command.addTargetWithHandler(&handler)
        };
    };
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: they have no conditions.
    unsafe {
        let commands = MPRemoteCommandCenter::sharedCommandCenter();
        on(&commands.playCommand(), |_| Some(Asked::Play));
        on(&commands.pauseCommand(), |_| Some(Asked::Pause));
        // Sung keeps its place in the song, which is what stopping means here.
        on(&commands.stopCommand(), |_| Some(Asked::Pause));
        on(&commands.togglePlayPauseCommand(), |_| Some(Asked::Toggle));
        on(&commands.nextTrackCommand(), |_| Some(Asked::Next));
        on(&commands.previousTrackCommand(), |_| Some(Asked::Previous));
        on(&commands.changePlaybackPositionCommand(), |event| {
            let event = event.downcast_ref::<MPChangePlaybackPositionCommandEvent>()?;
            let to = Duration::try_from_secs_f64(event.positionTime().max(0.0));
            to.ok().map(Asked::Seek)
        });
        let rate = commands.changePlaybackRateCommand();
        let rates = RATES.map(NSNumber::new_f64);
        rate.setSupportedPlaybackRates(&NSArray::from_retained_slice(&rates));
        on(&rate, |event| {
            let event = event.downcast_ref::<MPChangePlaybackRateCommandEvent>()?;
            Some(Asked::Rate(event.playbackRate().into()))
        });
        on(&commands.changeShuffleModeCommand(), |event| {
            let event = event.downcast_ref::<MPChangeShuffleModeCommandEvent>()?;
            Some(Asked::Shuffle(event.shuffleType() != MPShuffleType::Off))
        });
        on(&commands.changeRepeatModeCommand(), |event| {
            let event = event.downcast_ref::<MPChangeRepeatModeCommandEvent>()?;
            Some(Asked::Repeat(match event.repeatType() {
                MPRepeatType::All => Repeat::All,
                MPRepeatType::One => Repeat::One,
                _ => Repeat::Off,
            }))
        });
    }
}

fn show(now: &Now) {
    #[expect(unsafe_code, reason = "calls of the system")]
    // SAFETY: they have no conditions but that each key has the kind of value it asks for: texts,
    // numbers and a picture.
    unsafe {
        let commands = MPRemoteCommandCenter::sharedCommandCenter();
        for command in all(&commands) {
            command.setEnabled(now.song.is_some());
        }
        commands.playCommand().setEnabled(now.can_play);
        commands.togglePlayPauseCommand().setEnabled(now.can_play);
        let seek = commands.changePlaybackPositionCommand();
        seek.setEnabled(now.length.is_some());
        let shuffle = commands.changeShuffleModeCommand();
        shuffle.setCurrentShuffleType(if now.shuffle {
            MPShuffleType::Items
        } else {
            MPShuffleType::Off
        });
        let repeat = commands.changeRepeatModeCommand();
        repeat.setCurrentRepeatType(match now.repeat {
            Repeat::Off => MPRepeatType::Off,
            Repeat::All => MPRepeatType::All,
            Repeat::One => MPRepeatType::One,
        });
        let info = now.song.as_ref().map(|song| {
            let info = NSMutableDictionary::<NSString, AnyObject>::new();
            let text = |key: &NSString, text: &str| {
                if !text.is_empty() {
                    info.insert(key, &NSString::from_str(text));
                }
            };
            let number = |key: &NSString, number: f64| info.insert(key, &NSNumber::new_f64(number));
            text(MPMediaItemPropertyTitle, &song.title);
            text(MPMediaItemPropertyArtist, &song.artist);
            text(MPMediaItemPropertyAlbumTitle, &song.album);
            if let Some(length) = now.length {
                number(MPMediaItemPropertyPlaybackDuration, length.as_secs_f64());
            }
            // The system works out the rest from these two, so nothing is told while a song merely
            // plays.
            let at = now.at.as_secs_f64();
            number(MPNowPlayingInfoPropertyElapsedPlaybackTime, at);
            let is_playing = now.state == State::Playing;
            let rate = if is_playing { now.rate } else { 0.0 };
            number(MPNowPlayingInfoPropertyPlaybackRate, rate);
            let kind = NSNumber::new_usize(MPNowPlayingInfoMediaType::Audio.0);
            info.insert(MPNowPlayingInfoPropertyMediaType, &kind);
            if let Some(picture) = cover(song.cover.as_deref()) {
                info.insert(MPMediaItemPropertyArtwork, &picture);
            }
            info
        });
        let center = MPNowPlayingInfoCenter::defaultCenter();
        center.setNowPlayingInfo(info.as_deref().map(|info| &**info));
        center.setPlaybackState(match now.state {
            State::Playing => MPNowPlayingPlaybackState::Playing,
            State::Paused => MPNowPlayingPlaybackState::Paused,
            State::Stopped => MPNowPlayingPlaybackState::Stopped,
        });
    }
}

/// The picture for this file: the one that is shown, or another from now on.
fn cover(file: Option<&Path>) -> Option<Retained<MPMediaItemArtwork>> {
    COVER.with_borrow_mut(|shown| {
        if shown.as_ref().map(|(file, _)| file.as_path()) != file {
            *shown = file.map(|file| (file.to_owned(), picture(file.to_owned())));
        }
        shown.as_ref().map(|(_, picture)| picture.clone())
    })
}

/// The file, which is read when somebody wants to see it.
fn picture(file: PathBuf) -> Retained<MPMediaItemArtwork> {
    let read = RcBlock::new(move |_: CGSize| {
        // From its bytes and not its name, which says nothing about its kind.
        let bytes = std::fs::read(&file).ok();
        let image = bytes
            .and_then(|bytes| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes)));
        let image = image.unwrap_or_default();
        #[expect(unsafe_code, reason = "a block hands out what it has made this way")]
        // SAFETY: an image is never null, and it stays until whoever called has taken it.
        unsafe {
            NonNull::new_unchecked(Retained::autorelease_ptr(image))
        }
    });
    let size = CGSize::new(SIDE, SIDE);
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the system keeps the block and may call it on any thread. All it has is a path.
    unsafe {
        let artwork = MPMediaItemArtwork::alloc();
        MPMediaItemArtwork::initWithBoundsSize_requestHandler(artwork, size, &read)
    }
}
