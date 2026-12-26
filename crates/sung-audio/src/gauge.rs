//! How loud a song is as a whole.
//!
//! `ffmpeg` measures it as [EBU R128] says: integrated loudness by ITU-R BS.1770, and the true
//! peak, which is the highest point of the sound between the samples too. It is measured after
//! the same conversion to 48 kHz stereo that is played.
//!
//! [EBU R128]: https://tech.ebu.ch/docs/r/r128.pdf

use std::fmt;
use std::io;
use std::path::Path;
use std::thread::JoinHandle;

use sung_process::{Program, Stop};

use crate::{CHANNELS, Error, RATE};

/// What the measure says of silence.
const SILENCE: f32 = -70.0;
const STACK: usize = 128 * 1024;

/// How loud a song is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loudness {
    /// Integrated loudness in LUFS, -70 for silence.
    pub integrated: f32,
    /// The true peak in dBTP: 0 is full scale, and a loud master can be above.
    pub peak: f32,
}

/// One song being measured. Dropping it gives up.
pub struct Gauge {
    stop: Stop,
    thread: Option<JoinHandle<()>>,
}

impl fmt::Debug for Gauge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Gauge").finish_non_exhaustive()
    }
}

impl Gauge {
    /// Measures a file on this computer, which takes about a second for a song. `done` gets the
    /// answer on a thread of this crate, unless this was dropped before.
    pub fn start(
        path: &Path,
        done: impl FnOnce(Result<Loudness, Error>) + Send + 'static,
    ) -> io::Result<Self> {
        let mut name = std::ffi::OsString::from("file:");
        name.push(path);
        let program = Program::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-nostats", "-v", "info"])
            .args(["-protocol_whitelist", "file,pipe", "-i"])
            .arg(name)
            .args(["-map", "0:a:0", "-threads", "1", "-af"])
            // The lines for every tenth of a second go where nobody reads them.
            .arg(format!(
                "aformat=sample_fmts=flt:sample_rates={RATE}:channel_layouts={CHANNELS}c,\
                 ebur128=peak=true:framelog=verbose"
            ))
            .args(["-f", "null", "-"]);
        let stop = Stop::new();
        let told = stop.clone();
        let thread = std::thread::Builder::new()
            .name("gauge".into())
            .stack_size(STACK)
            .spawn(move || {
                let answer = measure(program, &told);
                if !told.is_stopped() {
                    done(answer);
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Gauge {
    fn drop(&mut self) {
        self.stop.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn measure(program: Program, stop: &Stop) -> Result<Loudness, Error> {
    // Nothing comes out.
    let done = program.finish(0, stop)?;
    done.well
        .then(|| read_summary(&done.words))
        .flatten()
        .ok_or_else(|| {
            let line = done.words.lines().last().unwrap_or("it was not measured");
            Error::Decode(line.to_owned())
        })
}

/// Reads `I:  -16.0 LUFS` and `Peak:  -1.1 dBFS` from the end of what `ffmpeg` says.
fn read_summary(words: &str) -> Option<Loudness> {
    let value = |name: &str| {
        let line = words
            .lines()
            .rev()
            .find_map(|line| line.trim().strip_prefix(name))?;
        line.split_whitespace().next()?.parse::<f32>().ok()
    };
    let (integrated, peak) = (value("I:")?, value("Peak:")?);
    // Digital silence has a peak of minus infinity.
    (!integrated.is_nan() && !peak.is_nan()).then(|| Loudness {
        integrated: integrated.max(SILENCE),
        peak: peak.max(SILENCE),
    })
}
