//! The player controls of Windows: in its quick settings, on the lock screen and on the keys.
//! <https://learn.microsoft.com/windows/uwp/audio-video-camera/system-media-transport-controls>
//!
//! They belong to a window here, and not to the system's own player, which would come with threads
//! and memory for sound that Sung makes itself. The window is one nobody sees, so that they stay
//! when the window with the music in it is closed.

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode, MediaPlaybackStatus,
    MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    PlaybackRateChangeRequestedEventArgs, ShuffleEnabledChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButton as Button,
    SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::StorageFile;
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Ref, Result, factory};

use super::window::Hidden;
use crate::media::{Asked, Now, Repeat, Song, State};

/// Sung in them. Dropping it leaves them.
#[derive(Debug)]
pub struct Controls {
    system: SystemMediaTransportControls,
    /// The song that is in them.
    shown: Option<Song>,
    /// What they belong to.
    _window: Hidden,
}

impl Controls {
    /// Joins them. `asked` is called on a thread of the system. The program has its identity by
    /// now, or they would not know whose they are.
    pub fn start(asked: impl Fn(Asked) + Send + Sync + 'static) -> io::Result<Self> {
        let window = Hidden::open()?;
        let interop = factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the window is one of this program at the top level, and is there until after the
        // controls are dropped.
        let system: SystemMediaTransportControls =
            unsafe { interop()?.GetForWindow(window.handle()) }?;
        listen(&system, Arc::new(asked))?;
        Ok(Self {
            system,
            shown: None,
            _window: window,
        })
    }

    /// Shows what is now. What the system does not take is not shown, and nobody could do anything
    /// about it.
    pub fn show(&mut self, now: &Now) {
        // The cover would be read anew.
        if now.song != self.shown {
            let _ = self.song(now.song.as_ref());
            self.shown.clone_from(&now.song);
        }
        let _ = self.place(now);
    }

    fn song(&self, song: Option<&Song>) -> Result<()> {
        let shown = self.system.DisplayUpdater()?;
        shown.ClearAll()?;
        if let Some(song) = song {
            shown.SetType(MediaPlaybackType::Music)?;
            let words = shown.MusicProperties()?;
            words.SetTitle(&HSTRING::from(&song.title))?;
            words.SetArtist(&HSTRING::from(&song.artist))?;
            words.SetAlbumTitle(&HSTRING::from(&song.album))?;
            // A cover that cannot be read is no reason to say nothing.
            let cover = song.cover.as_deref();
            if let Some(picture) = cover.and_then(|cover| picture(cover).ok()) {
                shown.SetThumbnail(&picture)?;
            }
        }
        shown.Update()
    }

    fn place(&self, now: &Now) -> Result<()> {
        let system = &self.system;
        let has_song = now.song.is_some();
        system.SetIsPlayEnabled(now.can_play)?;
        system.SetIsPauseEnabled(has_song)?;
        system.SetIsStopEnabled(has_song)?;
        system.SetIsNextEnabled(has_song)?;
        system.SetIsPreviousEnabled(has_song)?;
        system.SetPlaybackStatus(match now.state {
            State::Playing => MediaPlaybackStatus::Playing,
            State::Paused => MediaPlaybackStatus::Paused,
            State::Stopped => MediaPlaybackStatus::Stopped,
        })?;
        system.SetPlaybackRate(now.rate)?;
        system.SetShuffleEnabled(now.shuffle)?;
        system.SetAutoRepeatMode(match now.repeat {
            Repeat::Off => MediaPlaybackAutoRepeatMode::None,
            Repeat::All => MediaPlaybackAutoRepeatMode::List,
            Repeat::One => MediaPlaybackAutoRepeatMode::Track,
        })?;
        // Without a length all of it is zero, and that is no place at all.
        let line = SystemMediaTransportControlsTimelineProperties::new()?;
        if let Some(length) = now.length {
            line.SetEndTime(span(length))?;
            line.SetMaxSeekTime(span(length))?;
            line.SetPosition(span(now.at.min(length)))?;
        }
        system.UpdateTimelineProperties(&line)?;
        // Last, so that they come with everything in them.
        system.SetIsEnabled(now.can_play)
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        let _ = self.system.SetIsEnabled(false);
    }
}

type From<'a> = Ref<'a, SystemMediaTransportControls>;
type Pressed = SystemMediaTransportControlsButtonPressedEventArgs;

fn listen(
    system: &SystemMediaTransportControls,
    ask: Arc<dyn Fn(Asked) + Send + Sync>,
) -> Result<()> {
    let asked = Arc::clone(&ask);
    system.ButtonPressed(&TypedEventHandler::new(
        move |_: From<'_>, what: Ref<'_, Pressed>| {
            let asked_for = match what.ok()?.Button()? {
                Button::Play => Asked::Play,
                // Sung keeps its place in the song, which is what stopping means here.
                Button::Pause | Button::Stop => Asked::Pause,
                Button::Next => Asked::Next,
                Button::Previous => Asked::Previous,
                _ => return Ok(()),
            };
            asked(asked_for);
            Ok(())
        },
    ))?;
    let asked = Arc::clone(&ask);
    system.PlaybackPositionChangeRequested(&TypedEventHandler::new(
        move |_: From<'_>, what: Ref<'_, PlaybackPositionChangeRequestedEventArgs>| {
            let to = what.ok()?.RequestedPlaybackPosition()?;
            // A span is counted in tenths of a millionth of a second.
            let to = u64::try_from(to.Duration).unwrap_or(0);
            asked(Asked::Seek(Duration::from_nanos(to.saturating_mul(100))));
            Ok(())
        },
    ))?;
    let asked = Arc::clone(&ask);
    system.PlaybackRateChangeRequested(&TypedEventHandler::new(
        move |_: From<'_>, what: Ref<'_, PlaybackRateChangeRequestedEventArgs>| {
            asked(Asked::Rate(what.ok()?.RequestedPlaybackRate()?));
            Ok(())
        },
    ))?;
    let asked = Arc::clone(&ask);
    system.ShuffleEnabledChangeRequested(&TypedEventHandler::new(
        move |_: From<'_>, what: Ref<'_, ShuffleEnabledChangeRequestedEventArgs>| {
            asked(Asked::Shuffle(what.ok()?.RequestedShuffleEnabled()?));
            Ok(())
        },
    ))?;
    system.AutoRepeatModeChangeRequested(&TypedEventHandler::new(
        move |_: From<'_>, what: Ref<'_, AutoRepeatModeChangeRequestedEventArgs>| {
            ask(Asked::Repeat(
                match what.ok()?.RequestedAutoRepeatMode()? {
                    MediaPlaybackAutoRepeatMode::List => Repeat::All,
                    MediaPlaybackAutoRepeatMode::Track => Repeat::One,
                    _ => Repeat::Off,
                },
            ));
            Ok(())
        },
    ))?;
    Ok(())
}

/// The file, which is read when somebody wants to see it.
fn picture(file: &Path) -> Result<RandomAccessStreamReference> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(file))?.join()?;
    RandomAccessStreamReference::CreateFromFile(&file)
}

fn span(time: Duration) -> TimeSpan {
    let parts = i64::try_from(time.as_nanos() / 100);
    TimeSpan {
        Duration: parts.unwrap_or(i64::MAX),
    }
}
