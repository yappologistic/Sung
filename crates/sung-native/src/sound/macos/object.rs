//! Asking objects for their properties.
//! <https://developer.apple.com/documentation/coreaudio/audioobjectgetpropertydata(_:_:_:_:_:_:)>

use std::ffi::c_void;
use std::io;
use std::ptr::{NonNull, null};

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectPropertyScope, AudioObjectPropertySelector,
    AudioObjectSetPropertyData, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
};
use objc2_core_audio_types::{AudioStreamBasicDescription, AudioValueRange};
use objc2_core_foundation::{CFRetained, CFString};

/// Turns the answer of a call into a result.
pub(super) fn check(status: i32) -> io::Result<()> {
    if status == 0 {
        return Ok(());
    }
    // Most are four letters.
    let letters = status.to_be_bytes().map(char::from);
    let word: String = letters
        .iter()
        .filter(|one| one.is_ascii_graphic())
        .collect();
    Err(io::Error::other(format!("Core Audio: {status} {word}")))
}

/// Which property is meant.
#[derive(Clone, Copy, Debug)]
pub(super) struct Property(pub(super) AudioObjectPropertyAddress);

impl Property {
    /// Of the object as a whole.
    pub(super) const fn new(what: AudioObjectPropertySelector) -> Self {
        Self::of(what, kAudioObjectPropertyScopeGlobal)
    }

    /// Of a side of it.
    pub(super) const fn of(
        what: AudioObjectPropertySelector,
        side: AudioObjectPropertyScope,
    ) -> Self {
        Self(AudioObjectPropertyAddress {
            mSelector: what,
            mScope: side,
            mElement: kAudioObjectPropertyElementMain,
        })
    }
}

/// Numbers, for which every pattern of bits is one.
pub(super) trait Plain: Copy {
    const ZERO: Self;
}

impl Plain for u32 {
    const ZERO: Self = 0;
}

impl Plain for AudioValueRange {
    const ZERO: Self = Self {
        mMinimum: 0.0,
        mMaximum: 0.0,
    };
}

impl Plain for AudioStreamBasicDescription {
    const ZERO: Self = Self {
        mSampleRate: 0.0,
        mFormatID: 0,
        mFormatFlags: 0,
        mBytesPerPacket: 0,
        mFramesPerPacket: 0,
        mBytesPerFrame: 0,
        mChannelsPerFrame: 0,
        mBitsPerChannel: 0,
        mReserved: 0,
    };
}

impl Plain for f64 {
    const ZERO: Self = 0.0;
}

impl Plain for *const CFString {
    const ZERO: Self = null();
}

/// A property that is one value.
pub(super) fn read<T: Plain>(object: AudioObjectID, property: Property) -> io::Result<T> {
    let mut value = [T::ZERO];
    match fill(object, property, &mut value)? {
        1 => Ok(value[0]),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// A property that is any number of values.
pub(super) fn list<T: Plain>(object: AudioObjectID, property: Property) -> io::Result<Vec<T>> {
    let mut size = 0;
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: both pointers are to values that outlive the call.
    check(unsafe {
        AudioObjectGetPropertyDataSize(
            object,
            NonNull::from(&property.0),
            0,
            null(),
            NonNull::from(&mut size),
        )
    })?;
    let mut values = vec![T::ZERO; size as usize / size_of::<T>()];
    let count = if values.is_empty() {
        0
    } else {
        fill(object, property, &mut values)?
    };
    values.truncate(count);
    Ok(values)
}

/// Writes a property into `values` and returns how many there were.
fn fill<T: Plain>(
    object: AudioObjectID,
    property: Property,
    values: &mut [T],
) -> io::Result<usize> {
    let mut size = u32::try_from(size_of_val(values)).unwrap_or(0);
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the pointers are to values that outlive the call, no more is written than `size` says
    // there is room for, and whatever is written is a value.
    check(unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&property.0),
            0,
            null(),
            NonNull::from(&mut size),
            NonNull::from(values).cast::<c_void>(),
        )
    })?;
    Ok(size as usize / size_of::<T>())
}

/// A property that is text.
pub(super) fn text(object: AudioObjectID, property: Property) -> io::Result<String> {
    let text: *const CFString = read(object, property)?;
    let text = NonNull::new(text.cast_mut()).ok_or(io::ErrorKind::NotFound)?;
    #[expect(unsafe_code, reason = "the system gives an object away")]
    // SAFETY: only asked for properties that are text, which whoever asked has to release.
    let text = unsafe { CFRetained::from_raw(text) };
    Ok(text.to_string())
}

/// Changes a property.
pub(super) fn write<T: Plain>(
    object: AudioObjectID,
    property: Property,
    value: T,
) -> io::Result<()> {
    #[expect(unsafe_code, reason = "a call of the system")]
    // SAFETY: the pointers are to values that outlive the call, and the size is the value's.
    check(unsafe {
        AudioObjectSetPropertyData(
            object,
            NonNull::from(&property.0),
            0,
            null(),
            u32::try_from(size_of::<T>()).unwrap_or(0),
            NonNull::from(&value).cast::<c_void>(),
        )
    })
}
