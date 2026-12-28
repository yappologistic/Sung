//! macOS calls an output a device, and everything about it a property of an object.
//! <https://developer.apple.com/documentation/coreaudio>

mod listener;
mod news;
mod object;
mod stream;

use std::io;

use objc2_core_audio::{
    AudioObjectID, kAudioDevicePropertyDataSource, kAudioDevicePropertyDeviceUID,
    kAudioDevicePropertyStreams, kAudioHardwarePropertyDefaultOutputDevice,
    kAudioHardwarePropertyDevices, kAudioObjectPropertyName, kAudioObjectPropertyScopeGlobal,
    kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, kAudioStreamPropertyTerminalType,
    kAudioStreamTerminalTypeHeadphones,
};

pub use self::news::News;
use self::object::Property;
pub use self::stream::Stream;
use super::Output;

/// The object that knows the others.
const SYSTEM: AudioObjectID = kAudioObjectSystemObject.cast_unsigned();
const DEVICES: Property = Property::new(kAudioHardwarePropertyDevices);
const CHOSEN: Property = Property::new(kAudioHardwarePropertyDefaultOutputDevice);
const UID: Property = Property::new(kAudioDevicePropertyDeviceUID);
const NAME: Property = Property::new(kAudioObjectPropertyName);
/// What a device plays through. It has none if it only records.
const STREAMS: Property =
    Property::of(kAudioDevicePropertyStreams, kAudioObjectPropertyScopeOutput);
/// Which of its ends a device uses, where it has several: the loudspeaker or the jack.
const SOURCE: Property = Property::of(
    kAudioDevicePropertyDataSource,
    kAudioObjectPropertyScopeOutput,
);
const TERMINAL: Property = Property::of(
    kAudioStreamPropertyTerminalType,
    kAudioObjectPropertyScopeGlobal,
);

/// The source that is a jack with headphones in it. The system's own driver calls it so.
const JACK: u32 = u32::from_be_bytes(*b"hdpn");
/// The kinds of ends that are at somebody's ears: the system's word, and headphones and a headset
/// as USB counts them.
/// <https://www.usb.org/document-library/audio-terminal-types-10>
const EARS: [u32; 3] = [kAudioStreamTerminalTypeHeadphones, 0x0302, 0x0402];

/// The outputs there are now.
pub fn outputs() -> io::Result<Vec<Output>> {
    Ok(all(&devices()?))
}

/// All devices, also those that only record.
fn devices() -> io::Result<Vec<AudioObjectID>> {
    object::list(SYSTEM, DEVICES)
}

fn all(devices: &[AudioObjectID]) -> Vec<Output> {
    let chosen = chosen().ok();
    // One that goes away in this moment is left out.
    let outputs = devices
        .iter()
        .filter_map(|&device| about(device, chosen).ok());
    outputs.flatten().collect()
}

/// The one the system chose.
fn chosen() -> io::Result<AudioObjectID> {
    object::read(SYSTEM, CHOSEN)
}

/// `None` if it only records.
fn about(device: AudioObjectID, chosen: Option<AudioObjectID>) -> io::Result<Option<Output>> {
    let streams: Vec<AudioObjectID> = object::list(device, STREAMS)?;
    if streams.is_empty() {
        return Ok(None);
    }
    // Most have no choice of sources and do not know the question.
    let sources: Vec<u32> = object::list(device, SOURCE).unwrap_or_default();
    let mut ends = streams
        .iter()
        .filter_map(|&stream| object::read(stream, TERMINAL).ok());
    Ok(Some(Output {
        id: object::text(device, UID)?.into(),
        name: object::text(device, NAME)?.into(),
        is_ears: sources.contains(&JACK) || ends.any(|end: u32| EARS.contains(&end)),
        is_chosen: chosen == Some(device),
    }))
}
