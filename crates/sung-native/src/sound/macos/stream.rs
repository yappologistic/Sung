//! Sound on its way to an output, through the audio unit that leads to one.
//! <https://developer.apple.com/library/archive/technotes/tn2091/_index.html>
//!
//! The unit brings the sound into the form the device has, which stays as the system or its owner
//! set it up: other programs use it too.

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::io;
use std::ptr::{NonNull, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use objc2_audio_toolbox::{
    AURenderCallbackStruct, AudioComponentDescription, AudioComponentFindNext,
    AudioComponentInstanceDispose, AudioComponentInstanceNew, AudioOutputUnitStart,
    AudioOutputUnitStop, AudioUnit, AudioUnitInitialize, AudioUnitRenderActionFlags,
    AudioUnitSetProperty, AudioUnitUninitialize, kAudioOutputUnitProperty_CurrentDevice,
    kAudioUnitManufacturer_Apple, kAudioUnitProperty_MaximumFramesPerSlice,
    kAudioUnitProperty_SetRenderCallback, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Global,
    kAudioUnitScope_Input, kAudioUnitSubType_HALOutput, kAudioUnitType_Output,
};
use objc2_core_audio::{
    AudioConvertHostTimeToNanos, AudioGetCurrentHostTime, AudioObjectID,
    kAudioDevicePropertyBufferFrameSize, kAudioDevicePropertyBufferFrameSizeRange,
    kAudioDevicePropertyDeviceIsAlive, kAudioDevicePropertyLatency,
    kAudioDevicePropertyNominalSampleRate, kAudioObjectPropertyScopeOutput,
    kAudioStreamPropertyLatency, kAudioStreamPropertyVirtualFormat,
};
use objc2_core_audio_types::{
    AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, AudioTimeStampFlags,
    AudioValueRange, kAudioFormatFlagsNativeFloatPacked, kAudioFormatLinearPCM,
};
use parking_lot::Mutex;

use super::listener::{Hear, Listener};
use super::object::{self, Property, check};
use super::{CHOSEN, STREAMS, SYSTEM, UID, chosen, devices};
use crate::sound::{CHANNELS, FRAMES};

const ALIVE: Property = Property::new(kAudioDevicePropertyDeviceIsAlive);
const RATE: Property = Property::new(kAudioDevicePropertyNominalSampleRate);
/// How much a program is asked for at a time. Each has its own.
const PIECE: Property = Property::new(kAudioDevicePropertyBufferFrameSize);
const PIECES: Property = Property::new(kAudioDevicePropertyBufferFrameSizeRange);
/// How long a device takes to be heard, in frames, and what one of its streams adds.
const LATENCY: Property =
    Property::of(kAudioDevicePropertyLatency, kAudioObjectPropertyScopeOutput);
const MORE_LATENCY: Property = Property::new(kAudioStreamPropertyLatency);
const FORMAT: Property = Property::new(kAudioStreamPropertyVirtualFormat);

/// How long the system may take to choose another output when the one it had goes away, and how
/// often to look.
const CHOICE: Duration = Duration::from_millis(500);
const LOOK: Duration = Duration::from_millis(20);

/// A way to an output that is open. Dropping it closes it.
pub struct Stream {
    // In this order: nobody calls any more when what they call goes.
    _listeners: Vec<Listener>,
    unit: Unit,
    _source: Box<UnsafeCell<Source>>,
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").finish_non_exhaustive()
    }
}

impl Stream {
    /// Opens the output with this [`id`](crate::sound::Output::id), or the one the system chose.
    /// While it plays, `render` is asked to fill a piece with frames of two samples, `rate` of them
    /// a second, and told how long after now the first one is heard. `lost` is told, on any thread,
    /// when it is not to go on here: the output is gone, or the system's choice is another one now.
    pub fn open(
        output: Option<&str>,
        rate: u32,
        render: impl FnMut(&mut [f32], Duration) + Send + 'static,
        lost: impl Fn() + Send + 'static,
    ) -> io::Result<Self> {
        let lost = once(lost);
        // It listens first, so that no change is missed.
        let mut listeners = Vec::new();
        if output.is_none() {
            listeners.push(Listener::new(SYSTEM, CHOSEN, Arc::clone(&lost))?);
        }
        let device = match output {
            Some(id) => with_id(id)?,
            None => alive()?,
        };
        // Another rate needs pieces of another size.
        for property in [ALIVE, RATE] {
            listeners.push(Listener::new(device, property, Arc::clone(&lost))?);
        }
        let own: f64 = object::read(device, RATE)?;
        let piece = set_piece(device, own / f64::from(rate));
        let source = Box::new(UnsafeCell::new(Source {
            render: Box::new(render),
            latency: latency(device, own),
            single: is_single(device).then(Vec::new),
        }));
        let unit = Unit::new(device, rate, piece, source.get())?;
        Ok(Self {
            _listeners: listeners,
            unit,
            _source: source,
        })
    }

    /// Begins to ask for samples, or goes on.
    pub fn play(&self) -> io::Result<()> {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the unit is there and was set up.
        check(unsafe { AudioOutputUnitStart(self.unit.0) })
    }

    /// Asks no more, and is silent. Nothing wakes until it plays again.
    pub fn pause(&self) {
        self.unit.stop();
    }
}

/// Calls it the first time only.
fn once(lost: impl Fn() + Send + 'static) -> Hear {
    let lost = Mutex::new(Some(lost));
    Arc::new(move || {
        let lost = lost.lock().take();
        if let Some(lost) = lost {
            lost();
        }
    })
}

fn is_alive(device: AudioObjectID) -> bool {
    object::read::<u32>(device, ALIVE).is_ok_and(|alive| alive != 0)
}

fn with_id(id: &str) -> io::Result<AudioObjectID> {
    let is_it = |device: &AudioObjectID| object::text(*device, UID).is_ok_and(|own| own == id);
    let device = devices()?.into_iter().find(is_it);
    Ok(device.ok_or(io::ErrorKind::NotFound)?)
}

/// The one the system chose, once that is not one that just went away.
fn alive() -> io::Result<AudioObjectID> {
    let begin = Instant::now();
    loop {
        let device = chosen()?;
        if device == 0 {
            return Err(io::ErrorKind::NotFound.into());
        }
        if is_alive(device) || begin.elapsed() > CHOICE {
            return Ok(device);
        }
        std::thread::park_timeout(LOOK);
    }
}

/// Asks to be asked for [`FRAMES`] at a time, or as near to that as the device goes. Its rate is
/// `ratio` times ours. Returns how many frames of the device that is.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a number of frames, in the bounds that the device names"
)]
fn set_piece(device: AudioObjectID, ratio: f64) -> u32 {
    let mut piece = f64::from(FRAMES) * ratio;
    if let Ok(range) = object::read::<AudioValueRange>(device, PIECES) {
        piece = piece.min(range.mMaximum).max(range.mMinimum);
    }
    // One that does not take it keeps its own.
    let _ = object::write(device, PIECE, piece as u32);
    object::read(device, PIECE).unwrap_or(FRAMES)
}

/// How long after the time it names a device is heard.
fn latency(device: AudioObjectID, rate: f64) -> Duration {
    let own: u32 = object::read(device, LATENCY).unwrap_or(0);
    let stream = first_stream(device).and_then(|stream| object::read(stream, MORE_LATENCY).ok());
    let frames = f64::from(own) + f64::from(stream.unwrap_or(0));
    Duration::try_from_secs_f64(frames / rate).unwrap_or_default()
}

fn first_stream(device: AudioObjectID) -> Option<AudioObjectID> {
    object::list(device, STREAMS).ok()?.first().copied()
}

/// Whether it has one channel, as a headset has that is also listened to.
fn is_single(device: AudioObjectID) -> bool {
    let streams: Vec<AudioObjectID> = object::list(device, STREAMS).unwrap_or_default();
    let channels = |&stream: &AudioObjectID| {
        let format: Option<AudioStreamBasicDescription> = object::read(stream, FORMAT).ok();
        format.map_or(0, |format| format.mChannelsPerFrame)
    };
    streams.iter().map(channels).sum::<u32>() == 1
}

type Render = Box<dyn FnMut(&mut [f32], Duration) + Send>;

/// What the unit gets its samples from. After it was handed over only the unit's thread uses it.
struct Source {
    render: Render,
    /// From the time the system names until it is heard.
    latency: Duration,
    /// For a device with one channel, where both are put before they become one.
    single: Option<Vec<f32>>,
}

impl Source {
    /// Fills a piece for the device, whose first frame it plays so long after now.
    fn fill(&mut self, out: &mut [f32], after: Duration) {
        let delay = after + self.latency;
        match &mut self.single {
            None => (self.render)(out, delay),
            Some(both) => {
                both.resize(out.len() * usize::from(CHANNELS), 0.0);
                (self.render)(both, delay);
                for (one, both) in out.iter_mut().zip(both.chunks_exact(usize::from(CHANNELS))) {
                    *one = both.iter().sum::<f32>() / f32::from(CHANNELS);
                }
            }
        }
    }
}

/// An audio unit, which is stopped and taken apart when this is dropped.
struct Unit(AudioUnit);

impl Unit {
    fn new(device: AudioObjectID, rate: u32, piece: u32, source: *mut Source) -> io::Result<Self> {
        #[expect(clippy::cast_possible_truncation, reason = "it is four bytes")]
        const SAMPLE: u32 = size_of::<f32>() as u32;
        let what = AudioComponentDescription {
            componentType: kAudioUnitType_Output,
            componentSubType: kAudioUnitSubType_HALOutput,
            componentManufacturer: kAudioUnitManufacturer_Apple,
            componentFlags: 0,
            componentFlagsMask: 0,
        };
        let mut unit: AudioUnit = null_mut();
        #[expect(unsafe_code, reason = "calls of the system")]
        // SAFETY: the pointers are to values that outlive the calls, and the component is one that
        // was found.
        check(unsafe {
            let component = AudioComponentFindNext(null_mut(), NonNull::from(&what));
            if component.is_null() {
                return Err(io::ErrorKind::Unsupported.into());
            }
            AudioComponentInstanceNew(component, NonNull::from(&mut unit))
        })?;
        let unit = Self(unit);
        #[expect(unsafe_code, reason = "the source is only used by the unit's thread")]
        // SAFETY: the source was made by `Stream::open`, and nothing else uses it yet.
        let channels = if unsafe { &*source }.single.is_some() {
            1
        } else {
            u32::from(CHANNELS)
        };
        let format = AudioStreamBasicDescription {
            mSampleRate: f64::from(rate),
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: kAudioFormatFlagsNativeFloatPacked,
            mBytesPerPacket: SAMPLE * channels,
            mFramesPerPacket: 1,
            mBytesPerFrame: SAMPLE * channels,
            mChannelsPerFrame: channels,
            mBitsPerChannel: SAMPLE * 8,
            mReserved: 0,
        };
        let callback = AURenderCallbackStruct {
            inputProc: Some(fill),
            inputProcRefCon: source.cast(),
        };
        // Both what the device asks for and what that is in our rate, with something to spare.
        let most = piece.max(FRAMES) * 2;
        unit.set(
            kAudioOutputUnitProperty_CurrentDevice,
            kAudioUnitScope_Global,
            &device,
        )?;
        unit.set(
            kAudioUnitProperty_StreamFormat,
            kAudioUnitScope_Input,
            &format,
        )?;
        unit.set(
            kAudioUnitProperty_MaximumFramesPerSlice,
            kAudioUnitScope_Global,
            &most,
        )?;
        unit.set(
            kAudioUnitProperty_SetRenderCallback,
            kAudioUnitScope_Input,
            &callback,
        )?;
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the unit is there.
        check(unsafe { AudioUnitInitialize(unit.0) })?;
        Ok(unit)
    }

    /// Sets one of the properties above, which have the type that is passed there.
    fn set<T>(&self, property: u32, scope: u32, value: &T) -> io::Result<()> {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the value outlives the call, which copies as much as its size says.
        check(unsafe {
            AudioUnitSetProperty(
                self.0,
                property,
                scope,
                0,
                std::ptr::from_ref(value).cast::<c_void>(),
                u32::try_from(size_of::<T>()).unwrap_or(0),
            )
        })
    }

    fn stop(&self) {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the unit is there. This waits for a call of `fill` that is under way.
        let _ = unsafe { AudioOutputUnitStop(self.0) };
    }
}

impl Drop for Unit {
    fn drop(&mut self) {
        self.stop();
        #[expect(unsafe_code, reason = "calls of the system")]
        // SAFETY: the unit is there, has stopped, and is not used after this.
        unsafe {
            AudioUnitUninitialize(self.0);
            AudioComponentInstanceDispose(self.0);
        }
    }
}

/// Asked by the system for the next piece.
/// <https://developer.apple.com/documentation/audiotoolbox/aurendercallback>
#[expect(unsafe_code, reason = "the system calls it")]
unsafe extern "C-unwind" fn fill(
    source: NonNull<c_void>,
    _: NonNull<AudioUnitRenderActionFlags>,
    time: NonNull<AudioTimeStamp>,
    _: u32,
    _: u32,
    out: *mut AudioBufferList,
) -> i32 {
    #[expect(unsafe_code, reason = "what the system passes are pointers")]
    // SAFETY: the source is the one `Unit::new` was given. It outlives the unit, and the unit calls
    // from one thread at a time. The time and the list are the system's for as long as this runs,
    // and the list has one buffer because the samples of both channels lie side by side in it.
    let (source, time, out) = unsafe {
        let Some(list) = out.as_ref() else {
            return 0;
        };
        let [buffer] = list.mBuffers;
        if buffer.mData.is_null() {
            return 0;
        }
        let samples = buffer.mDataByteSize as usize / size_of::<f32>();
        let out = std::slice::from_raw_parts_mut(buffer.mData.cast::<f32>(), samples);
        (source.cast::<Source>().as_mut(), time.as_ref(), out)
    };
    let after = if time.mFlags.contains(AudioTimeStampFlags::HostTimeValid) {
        #[expect(unsafe_code, reason = "calls of the system without pointers")]
        // SAFETY: they have no conditions.
        let nanos = unsafe {
            let left = time.mHostTime.saturating_sub(AudioGetCurrentHostTime());
            AudioConvertHostTimeToNanos(left)
        };
        Duration::from_nanos(nanos)
    } else {
        Duration::ZERO
    };
    source.fill(out, after);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_with_one_channel_hears_both() {
        let mut source = Source {
            render: Box::new(|out, delay| {
                assert_eq!(delay, Duration::from_millis(30));
                out.copy_from_slice(&[1.0, 0.0, 0.5, 0.25, -1.0, 1.0]);
            }),
            latency: Duration::from_millis(20),
            single: Some(Vec::new()),
        };
        let mut out = [9.0; 3];
        source.fill(&mut out, Duration::from_millis(10));
        assert_eq!(out, [0.5, 0.375, 0.0]);
    }
}
