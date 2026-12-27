//! An output without a device.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use parking_lot::Mutex;

use crate::output::{Lost, Output, Stream};
use crate::watch::{Change, Route, Watch};
use crate::{CHANNELS, Device, Error, Render};

/// An output that plays into memory, only when and as fast as somebody pulls. For tests and for
/// running without sound. Clones are the same tape.
#[derive(Clone, Default)]
pub struct Tape(Arc<Shared>);

type Changed = Box<dyn Fn(Change) + Send>;

#[derive(Default)]
struct Shared {
    render: Mutex<Option<Render>>,
    lost: Mutex<Option<Lost>>,
    devices: Mutex<Vec<Device>>,
    route: Mutex<Option<Route>>,
    changed: Mutex<Option<Changed>>,
    /// The device of the open stream, if one was named.
    chosen: Mutex<Option<Arc<str>>>,
    playing: AtomicBool,
}

impl std::fmt::Debug for Tape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tape")
            .field("playing", &self.is_playing())
            .finish_non_exhaustive()
    }
}

impl Tape {
    /// Lets this much time pass and returns what was played, interleaved. Empty while nothing is
    /// asked to sound, as with a device that is paused.
    pub fn pull(&self, frames: usize) -> Vec<f32> {
        // The lock ends here: `fill` must not hold up whoever opens another stream.
        let render = self.0.render.lock().clone();
        match render {
            Some(render) if self.is_playing() => {
                let mut out = vec![0.0; frames * CHANNELS];
                render.fill(&mut out, Duration::ZERO);
                out
            }
            _ => Vec::new(),
        }
    }

    /// Whether so many frames can be pulled as if no time had passed on the other side: everything
    /// that was asked for is done and told, no song runs dry because its decoder is slower than
    /// whoever pulls, and one that goes on at another speed has that ready. On a real device
    /// that takes a very busy machine; a tape has it whenever it is pulled fast. It stays false
    /// where a song never comes.
    pub fn reaches(&self, frames: usize) -> bool {
        let render = self.0.render.lock().clone();
        render.is_none_or(|render| render.reaches(frames))
    }

    /// Whether the song after the current one is there and would follow without a gap.
    pub fn is_followed(&self) -> bool {
        let render = self.0.render.lock().clone();
        render.is_some_and(|render| render.is_followed())
    }

    /// Whether a stream is open and asks for sound.
    pub fn is_playing(&self) -> bool {
        self.0.playing.load(Ordering::Acquire)
    }

    /// The device the open stream was asked for. `None` when it follows the system's choice.
    pub fn device(&self) -> Option<Arc<str>> {
        self.0.chosen.lock().clone()
    }

    /// Chooses which devices there are. The first is not special; the system's choice is always
    /// there.
    pub fn set_devices(&self, devices: Vec<Device>) {
        *self.0.devices.lock() = devices;
        self.tell(Change::Outputs);
    }

    /// Pulls the headphones out of the device with this id, which goes on without them. `system`
    /// is whether it is the system's choice.
    pub fn pull_headphones(&self, id: &str, system: bool) {
        self.tell(Change::Pulled {
            id: id.into(),
            system,
        });
    }

    /// Chooses where sound goes when no device is asked for, and which are heard in headphones.
    pub fn set_route(&self, route: Route) {
        *self.0.route.lock() = Some(route.clone());
        self.tell(Change::Route(route));
    }

    fn tell(&self, change: Change) {
        if let Some(changed) = &*self.0.changed.lock() {
            changed(change);
        }
    }

    /// Pulls the plug on the open stream, as when a headset is switched off.
    pub fn unplug(&self) {
        self.0.playing.store(false, Ordering::Release);
        if let Some(lost) = &*self.0.lost.lock() {
            lost();
        }
    }
}

impl Output for Tape {
    fn devices(&mut self) -> Vec<Device> {
        self.0.devices.lock().clone()
    }

    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch> {
        // What was there before counts as coming, as with a real sound server. Whatever comes
        // meanwhile waits for the lock.
        let mut told = self.0.changed.lock();
        if !self.0.devices.lock().is_empty() {
            changed(Change::Outputs);
        }
        if let Some(route) = self.0.route.lock().clone() {
            changed(Change::Route(route));
        }
        *told = Some(changed);
        drop(told);
        let tape = self.clone();
        Some(Watch::new(move || *tape.0.changed.lock() = None))
    }

    fn open(
        &mut self,
        device: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error> {
        if let Some(id) = device
            && !self.0.devices.lock().iter().any(|device| *device.id == *id)
        {
            return Err(Error::Output("the chosen device is not there".to_owned()));
        }
        *self.0.chosen.lock() = device.map(Arc::from);
        *self.0.render.lock() = Some(render);
        *self.0.lost.lock() = Some(lost);
        Ok(Box::new(Reel(self.clone())))
    }
}

/// The open stream of a [`Tape`].
struct Reel(Tape);

impl Stream for Reel {
    fn play(&self) -> Result<(), Error> {
        self.0.0.playing.store(true, Ordering::Release);
        Ok(())
    }

    fn pause(&self) -> Result<(), Error> {
        self.0.0.playing.store(false, Ordering::Release);
        Ok(())
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.0.0.playing.store(false, Ordering::Release);
        *self.0.0.render.lock() = None;
        *self.0.0.lost.lock() = None;
    }
}
