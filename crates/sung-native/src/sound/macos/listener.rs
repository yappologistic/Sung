//! Hearing that a property changed.
//!
//! The system may still be calling when a listener is taken back, and does not say when it is
//! done. So it is given a number and not a pointer, and a number that nobody has any more is
//! nothing.
//! <https://developer.apple.com/documentation/coreaudio/audioobjectaddpropertylistener(_:_:_:_:)>

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::io;
use std::ptr::{NonNull, without_provenance_mut};
use std::sync::Arc;

use objc2_core_audio::{
    AudioObjectAddPropertyListener, AudioObjectID, AudioObjectPropertyAddress,
    AudioObjectRemovePropertyListener,
};
use parking_lot::Mutex;

use super::object::{Property, check};

pub(super) type Hear = Arc<dyn Fn() + Send + Sync>;

struct Table {
    last: usize,
    listeners: BTreeMap<usize, Hear>,
}

static TABLE: Mutex<Table> = Mutex::new(Table {
    last: 0,
    listeners: BTreeMap::new(),
});

/// Calls a function whenever a property changes, until it is dropped. The call is on a thread of
/// the system, which it must not hold up.
pub(super) struct Listener {
    object: AudioObjectID,
    property: Property,
    number: usize,
}

impl Listener {
    pub(super) fn new(object: AudioObjectID, property: Property, hear: Hear) -> io::Result<Self> {
        let number = {
            let mut table = TABLE.lock();
            table.last += 1;
            let number = table.last;
            table.listeners.insert(number, hear);
            number
        };
        // From here on dropping it takes it out of the table.
        let listener = Self {
            object,
            property,
            number,
        };
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the address outlives the call, and `heard` takes the number for what it is.
        check(unsafe {
            AudioObjectAddPropertyListener(
                object,
                NonNull::from(&listener.property.0),
                Some(heard),
                without_provenance_mut(number),
            )
        })?;
        Ok(listener)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        #[expect(unsafe_code, reason = "a call of the system")]
        // SAFETY: the address outlives the call, and nothing happens to a listener that is not
        // there, because the object is gone.
        let _ = unsafe {
            AudioObjectRemovePropertyListener(
                self.object,
                NonNull::from(&self.property.0),
                Some(heard),
                without_provenance_mut(self.number),
            )
        };
        let hear = TABLE.lock().listeners.remove(&self.number);
        // It may own anything, so it goes after the table is free again.
        drop(hear);
    }
}

#[expect(unsafe_code, reason = "the system calls it")]
unsafe extern "C-unwind" fn heard(
    _: AudioObjectID,
    _: u32,
    _: NonNull<AudioObjectPropertyAddress>,
    number: *mut c_void,
) -> i32 {
    // The table is free again before the call, which may take some time.
    let hear = TABLE.lock().listeners.get(&number.addr()).cloned();
    if let Some(hear) = hear {
        hear();
    }
    0
}
