//! Hearing from the system that something about its outputs changed.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use objc2_core_audio::{AudioObjectID, kAudioHardwarePropertyServiceRestarted};

use super::listener::{Hear, Listener};
use super::object::Property;
use super::{CHOSEN, DEVICES, SOURCE, SYSTEM, all, devices};
use crate::sound::Output;

/// The part of the system that knows the devices was started again and has new numbers for them.
const RESTARTED: Property = Property::new(kAudioHardwarePropertyServiceRestarted);

/// Says when something about the outputs changed, until it is dropped.
pub struct News {
    hear: Hear,
    _listeners: [Listener; 3],
    /// For each device that has several ends, which says when it uses another. `None` for others.
    sources: HashMap<AudioObjectID, Option<Listener>>,
    restarted: Arc<AtomicBool>,
}

impl std::fmt::Debug for News {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("News").finish_non_exhaustive()
    }
}

impl News {
    /// Calls `heard` each time, on a thread of the system that it must not hold up.
    pub fn new(heard: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let hear: Hear = Arc::new(heard);
        let restarted = Arc::new(AtomicBool::new(false));
        let again: Hear = {
            let (hear, restarted) = (Arc::clone(&hear), Arc::clone(&restarted));
            Arc::new(move || {
                restarted.store(true, Ordering::Release);
                hear();
            })
        };
        let mut news = Self {
            _listeners: [
                Listener::new(SYSTEM, DEVICES, Arc::clone(&hear))?,
                Listener::new(SYSTEM, CHOSEN, Arc::clone(&hear))?,
                Listener::new(SYSTEM, RESTARTED, again)?,
            ],
            hear,
            sources: HashMap::new(),
            restarted,
        };
        news.listen(&devices()?);
        Ok(news)
    }

    /// The outputs there are now.
    pub fn outputs(&mut self) -> io::Result<Vec<Output>> {
        let devices = devices()?;
        self.listen(&devices);
        Ok(all(&devices))
    }

    /// Listens to these and no others.
    fn listen(&mut self, devices: &[AudioObjectID]) {
        if self.restarted.swap(false, Ordering::AcqRel) {
            self.sources.clear();
        }
        self.sources.retain(|device, _| devices.contains(device));
        for &device in devices {
            self.sources
                .entry(device)
                .or_insert_with(|| Listener::new(device, SOURCE, Arc::clone(&self.hear)).ok());
        }
    }
}
