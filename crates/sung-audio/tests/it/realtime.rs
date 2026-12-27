//! What a device's own thread runs: it may not ask for memory or give any back, for either can
//! wait for another thread.

use std::sync::Arc;
use std::time::Duration;

use allocation_counter::measure;
use parking_lot::Mutex;
use sung_audio::{
    CHANNELS, Change, Crossfeed, Device, Error, Event, Lost, Output, Pace, RATE, Render, Room,
    Shape, Song, Stream, Tape, Watch,
};

use crate::rig::{Rig, over, ruler, song, sounding};

const SECOND: Duration = Duration::from_secs(1);

/// A tape that hands out what a device would call.
#[derive(Default)]
struct Ear {
    tape: Tape,
    render: Arc<Mutex<Option<Render>>>,
}

impl Output for Ear {
    fn devices(&mut self) -> Vec<Device> {
        self.tape.devices()
    }

    fn watch(&mut self, changed: Box<dyn Fn(Change) + Send>) -> Option<Watch> {
        self.tape.watch(changed)
    }

    fn open(
        &mut self,
        device: Option<&str>,
        render: Render,
        lost: Lost,
    ) -> Result<Box<dyn Stream>, Error> {
        *self.render.lock() = Some(render.clone());
        self.tape.open(device, render, lost)
    }
}

/// Asks for sound as a device does, and counts.
struct Pull {
    rig: Rig,
    render: Arc<Mutex<Option<Render>>>,
    /// Buffers that were asked for, and those that were not silent.
    buffers: usize,
    loud: usize,
}

impl Pull {
    /// Lets time pass until an event like this has come.
    fn until(&mut self, wanted: impl Fn(&Event) -> bool) {
        let last = self.buffers + 2_000;
        while !self.rig.events.iter().any(&wanted) {
            assert!(self.buffers < last, "never came. {:?}", self.rig.events);
            self.step();
        }
        self.rig.events.clear();
    }

    fn pass(&mut self, time: Duration) {
        for _ in 0..time.as_millis() / 20 {
            self.step();
        }
    }

    fn step(&mut self) {
        const FRAMES: usize = RATE as usize / 50;
        self.rig.settle(FRAMES);
        let render = self.render.lock().clone();
        if let Some(render) = render.filter(|_| self.rig.tape.is_playing()) {
            let mut out = [0.0; FRAMES * CHANNELS];
            let memory = measure(|| render.fill(&mut out, Duration::ZERO));
            let (asked, left) = (memory.count_total, memory.count_current);
            assert_eq!((asked, left), (0, 0), "asked for, and more than given back");
            self.buffers += 1;
            self.loud += usize::from(out.iter().any(|sample| *sample != 0.0));
        }
        self.rig.settle(FRAMES);
    }
}

#[test]
fn a_buffer_asks_for_no_memory_and_gives_none_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = ruler(dir.path(), "a.wav", 4 * RATE as usize);
    let ear = Ear::default();
    let (tape, render) = (ear.tape.clone(), Arc::clone(&ear.render));
    let mut pull = Pull {
        rig: Rig::through(ear, tape),
        render,
        buffers: 0,
        loud: 0,
    };
    let start = Duration::ZERO;
    let next = |key, overlap| Song {
        overlap,
        tail: 2 * SECOND,
        ..song(key, &path, start)
    };
    let spectrum = pull.rig.audio.spectrum();
    spectrum.bands();
    pull.rig.audio.load(next(1, start));
    pull.rig.audio.play();
    pull.until(sounding(1));
    // Every fade, and a song that is made louder.
    pull.rig.audio.volume(0.5);
    pull.rig.audio.dim(0.5, SECOND);
    pull.rig.audio.gain(1, 1.5);
    pull.pass(SECOND / 5);
    // Every effect, one in place of another, and none any more.
    let shape = Shape {
        tone: [6.0; 10],
        room: Room::Hall,
        depth: 0.5,
        crossfeed: Crossfeed::Wide,
        singer: 0.5,
        limit: true,
    };
    pull.rig.audio.shape(shape);
    pull.pass(SECOND / 10);
    pull.rig.audio.shape(Shape {
        room: Room::NextDoor,
        crossfeed: Crossfeed::Light,
        ..shape
    });
    pull.rig.audio.original(true);
    pull.pass(SECOND / 10);
    pull.rig.audio.original(false);
    pull.rig.audio.shape(Shape::default());
    pull.pass(SECOND / 2);
    // One after the other, and over one another.
    pull.rig.audio.prepare(Some(next(2, start)));
    pull.until(over(1));
    pull.rig.audio.prepare(Some(next(3, SECOND)));
    pull.until(over(2));
    // Somewhere else, at another speed, and not at all for a while.
    spectrum.bands();
    pull.rig.audio.seek(SECOND);
    pull.until(sounding(3));
    let pace = Pace {
        speed: 1.5,
        keep_pitch: true,
    };
    pull.rig.audio.pace(pace, SECOND);
    pull.until(sounding(3));
    pull.rig.audio.pause();
    pull.until(|event| matches!(event, Event::Paused { .. }));
    pull.rig.audio.play();
    pull.until(sounding(3));
    // Another song in its place, with one that never had its turn, and the end.
    pull.rig.audio.prepare(Some(next(4, start)));
    pull.rig.audio.load(next(5, start));
    pull.until(sounding(5));
    pull.rig.audio.stop();
    pull.until(over(5));
    assert!(pull.loud > 300, "{} of {}", pull.loud, pull.buffers);
}
