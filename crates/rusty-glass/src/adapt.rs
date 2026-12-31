//! How bright it is behind a piece, for glass that turns light and dark with the page.
//!
//! Only the graphics card knows what is behind the glass. The picture from which the light around a
//! group is taken is a few texels wide, so it is copied once more, into memory that can be read,
//! and read in a later frame: to wait for the card would hold the window up.
//!
//! A window at rest draws nothing, and this must not keep it awake. A copy is asked for again only
//! while the last one brought something new, or the view was written since. So after a change two
//! or three more frames are drawn, and then none. Only a page that changes without its view, and
//! all in the one frame in which the last answer comes, is read with the next frame that is drawn.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rune::wgpu;

/// Luminance by which two readings of one page may differ.
const SAME: f32 = 0.004;
/// Frames after which a reading that has not come is given up. The next frame that anything asks
/// for tries again.
const PATIENCE: u32 = 120;
/// Four half floats.
const TEXEL: u32 = 8;

/// A piece that wants to know, and where it is, in device pixels of the window: centre, half size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ask {
    pub piece: u32,
    pub rect: [f32; 4],
}

/// Relative luminance behind a piece, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Reading {
    pub piece: u32,
    pub light: f32,
}

/// The picture of one group on its way.
struct Copy {
    buffer: wgpu::Buffer,
    /// Texels in use, and bytes from one row to the next.
    size: [u32; 2],
    row: u32,
    /// Places in texels.
    asks: Vec<Ask>,
}

/// Answers that have come, and those of them that failed.
#[derive(Default)]
struct Answers {
    come: AtomicU32,
    failed: AtomicU32,
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    /// Recorded in the last frame, and submitted with it.
    Copied,
    /// The card was asked for the memory.
    Asked(Arc<Answers>),
}

/// Reads for one window. It holds one small buffer for each group that asks.
#[derive(Default)]
pub(crate) struct Meter {
    copies: Vec<Copy>,
    /// How many of them belong to this reading.
    used: usize,
    stage: Stage,
    last: Vec<Reading>,
    /// Whether the groups of this frame are copied.
    open: bool,
    /// Whether the view was written since the last copy.
    written: bool,
    waited: u32,
}

impl Meter {
    /// Starts a frame. `written` says that the view was written since the last one, and `wanted`
    /// that some piece asks. Returns what an earlier frame has found, once.
    pub(crate) fn begin(
        &mut self,
        device: &wgpu::Device,
        written: bool,
        wanted: bool,
    ) -> Vec<Reading> {
        self.written |= written;
        let found = self.collect(device);
        let news = match &found {
            Some(found) => {
                let news = differ(&self.last, found);
                self.last.clone_from(found);
                news
            }
            None => true,
        };
        if !wanted {
            // Whoever asks next asks about another page.
            self.last.clear();
            if matches!(self.stage, Stage::Idle) {
                self.copies.clear();
            }
        }
        self.open = wanted && matches!(self.stage, Stage::Idle) && (news || self.written);
        if self.open {
            self.written = false;
            self.used = 0;
        }
        found.unwrap_or_default()
    }

    /// Whether another frame is needed to read what was copied.
    pub(crate) fn waits(&self) -> bool {
        !matches!(self.stage, Stage::Idle)
    }

    /// Copies the picture `from`, of which `size` texels are in use. `asks` are in texels.
    pub(crate) fn copy(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        from: &wgpu::Texture,
        size: [u32; 2],
        asks: Vec<Ask>,
    ) {
        if !self.open || asks.is_empty() {
            return;
        }
        let size = [size[0].min(from.width()), size[1].min(from.height())];
        if size.contains(&0) {
            return;
        }
        let row = (size[0] * TEXEL).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let bytes = u64::from(row) * u64::from(size[1]);
        let fits = |copy: &Copy| copy.buffer.size() >= bytes;
        if !self.copies.get(self.used).is_some_and(fits) {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass light behind"),
                size: bytes,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.copies.truncate(self.used);
            self.copies.push(Copy {
                buffer,
                size,
                row,
                asks: Vec::new(),
            });
        }
        let Some(copy) = self.copies.get_mut(self.used) else {
            return;
        };
        (copy.size, copy.row, copy.asks) = (size, row, asks);
        encoder.copy_texture_to_buffer(
            from.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &copy.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
        );
        self.used += 1;
        self.stage = Stage::Copied;
        self.waited = 0;
    }

    /// What was found, or what was known before where the card gave no answer. `None` while there
    /// is nothing to wait for or nothing came yet.
    fn collect(&mut self, device: &wgpu::Device) -> Option<Vec<Reading>> {
        if matches!(self.stage, Stage::Copied) {
            let answers = Arc::new(Answers::default());
            for copy in self.copies.iter().take(self.used) {
                let answers = Arc::clone(&answers);
                let map = move |result: Result<(), wgpu::BufferAsyncError>| {
                    if result.is_err() {
                        answers.failed.fetch_add(1, Ordering::Relaxed);
                    }
                    answers.come.fetch_add(1, Ordering::Release);
                };
                copy.buffer.slice(..).map_async(wgpu::MapMode::Read, map);
            }
            self.stage = Stage::Asked(answers);
        }
        let Stage::Asked(answers) = &self.stage else {
            return None;
        };
        // It says whether all work is done. What counts is whether the answers have come.
        let _ = device.poll(wgpu::PollType::Poll);
        let come = answers.come.load(Ordering::Acquire);
        if usize::try_from(come).is_ok_and(|come| come < self.used) {
            self.waited += 1;
            if self.waited > PATIENCE {
                self.reset();
                return Some(self.last.clone());
            }
            return None;
        }
        if answers.failed.load(Ordering::Relaxed) > 0 {
            self.reset();
            return Some(self.last.clone());
        }
        self.stage = Stage::Idle;
        let mut found = Vec::new();
        for copy in self.copies.iter().take(self.used) {
            if let Ok(bytes) = copy.buffer.slice(..).get_mapped_range() {
                let light = |ask: &Ask| {
                    let light = mean(&bytes, copy.size, copy.row, ask.rect)?;
                    Some(Reading {
                        piece: ask.piece,
                        light,
                    })
                };
                found.extend(copy.asks.iter().filter_map(light));
            }
            copy.buffer.unmap();
        }
        Some(found)
    }

    /// Forgets what is on its way, and the memory for it. What was found stays known.
    pub(crate) fn reset(&mut self) {
        self.copies.clear();
        self.used = 0;
        self.stage = Stage::Idle;
        self.open = false;
    }
}

/// Whether two readings are of different pages, or of different pieces.
fn differ(before: &[Reading], now: &[Reading]) -> bool {
    before.len() != now.len()
        || before
            .iter()
            .zip(now)
            .any(|(a, b)| a.piece != b.piece || (a.light - b.light).abs() > SAME)
}

/// Mean luminance of a premultiplied picture over a rectangle, each texel by the share of it that
/// lies inside. `None` where there is nothing.
fn mean(bytes: &[u8], size: [u32; 2], row: u32, rect: [f32; 4]) -> Option<f32> {
    let share = |index: u16, centre: f32, half: f32| {
        let at = f32::from(index);
        ((centre + half).min(at + 1.0) - (centre - half).max(at)).max(0.0)
    };
    let [columns, lines] = size.map(|side| u16::try_from(side).unwrap_or(u16::MAX));
    let (mut light, mut there) = (0.0, 0.0);
    for line in 0..lines {
        let down = share(line, rect[1], rect[3]);
        if down <= 0.0 {
            continue;
        }
        let start = usize::from(line) * usize::try_from(row).ok()?;
        let texels = bytes.get(start..)?.as_chunks::<8>().0;
        for (texel, column) in texels.iter().zip(0..columns) {
            let part = down * share(column, rect[0], rect[2]);
            for (bytes, weight) in texel
                .as_chunks::<2>()
                .0
                .iter()
                .zip([0.2126, 0.7152, 0.0722])
            {
                light += part * weight * half_float(*bytes);
            }
            there += part * half_float([texel[6], texel[7]]);
        }
    }
    (there > 1e-3).then(|| (light / there).clamp(0.0, 1.0))
}

/// A half float as a number, 0 for what is less than nothing or no number.
fn half_float(bytes: [u8; 2]) -> f32 {
    let bits = u16::from_le_bytes(bytes);
    let (power, part) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023) / 1024.0);
    match power {
        _ if bits >> 15 == 1 || power == 31 => 0.0,
        0 => part * 2.0_f32.powi(-14),
        _ => (1.0 + part) * 2.0_f32.powi(power - 15),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card that is taken away, or a driver that is lost, may fail or never answer. The window
    /// must not draw for ever because of it, and what was known stays known.
    #[test]
    fn an_answer_that_fails_or_never_comes_is_given_up() {
        let Some(gpu) = rune::render::Gpu::test_headless() else {
            return;
        };
        let known = vec![Reading {
            piece: 7,
            light: 0.5,
        }];
        for (come, frames) in [(0, PATIENCE), (1, 0)] {
            let answers = Answers {
                come: AtomicU32::new(come),
                failed: AtomicU32::new(come),
            };
            let mut meter = Meter {
                used: 1,
                stage: Stage::Asked(Arc::new(answers)),
                last: known.clone(),
                ..Meter::default()
            };
            for frame in 0..frames {
                assert_eq!(meter.begin(&gpu.device, false, true), Vec::new());
                assert!(meter.waits(), "it gave up after {frame} frames");
            }
            assert_eq!(meter.begin(&gpu.device, false, true), known);
            assert!(!meter.waits() && !meter.open, "it asks again by itself");
        }
    }

    #[test]
    fn half_floats_are_read() {
        for (bits, value) in [
            (0x0000_u16, 0.0),
            (0x0001, 5.960_464_5e-8),
            (0x0400, 6.103_515_6e-5),
            (0x3555, 0.333_251_95),
            (0x3c00, 1.0),
            (0x4900, 10.0),
            // Less than nothing, without end, no number.
            (0xbc00, 0.0),
            (0x7c00, 0.0),
            (0x7e00, 0.0),
        ] {
            let found = half_float(bits.to_le_bytes());
            assert!((found - value).abs() <= value * 1e-6, "{bits:x}: {found}");
        }
    }

    /// Three texels by two, the left ones white, in rows of 32 bytes.
    #[test]
    fn the_mean_counts_what_lies_under_the_piece() {
        const ONE: [u8; 2] = 0x3c00_u16.to_le_bytes();
        let mut bytes = vec![0_u8; 64];
        for row in 0..2 {
            for column in 0..3 {
                let texel = &mut bytes[row * 32 + column * 8..][..8];
                for channel in 0..4 {
                    if column == 0 || channel == 3 {
                        texel[channel * 2..][..2].copy_from_slice(&ONE);
                    }
                }
            }
        }
        let at = |rect| mean(&bytes, [3, 2], 32, rect);
        let near = |found: Option<f32>, value: f32| (found.unwrap() - value).abs() < 1e-5;
        assert!(near(at([0.5, 1.0, 0.5, 1.0]), 1.0));
        assert!(near(at([2.0, 1.0, 1.0, 0.2]), 0.0));
        assert!(near(at([1.0, 1.0, 1.0, 1.0]), 0.5));
        assert!(near(at([1.0, 0.5, 0.25, 0.25]), 0.5));
        // Beside the picture, and in one with nothing in it.
        assert_eq!(at([9.0, 1.0, 1.0, 1.0]), None);
        assert_eq!(mean(&[0; 64], [3, 2], 32, [1.0; 4]), None);
    }
}
