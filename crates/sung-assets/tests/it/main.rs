//! Integration tests for `sung-assets`.

use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use rune::{Color, Cx, El, Env, Runtime, el, icon};
use sung_assets::{ALL, FONT, FONT_FAMILY};

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Rune hands the view its state by reference"
)]
#[expect(
    clippy::indexing_slicing,
    reason = "the test counts through the same list"
)]
fn one(index: &usize, _: &mut Cx<usize>) -> El {
    let (_, glyph) = ALL[*index];
    el().w_full()
        .h_full()
        .fill(Color::BLACK)
        .child(icon(&glyph.regular, 24.0).color(Color::WHITE))
}

/// An SVG that fails to parse draws nothing and says nothing, so each one is drawn and looked at.
#[test]
fn every_icon_draws_in_the_colour_it_is_given() {
    let Some(gpu) = Gpu::test_headless() else {
        return;
    };
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, 24, 24);
    for (index, (name, _)) in ALL.iter().enumerate() {
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut runtime = Runtime::new(index, one, (24.0, 24.0), env);
        runtime.frame(0.0);
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut runtime);
        // A thin line between two pixels lights both of them a little, so light is added up.
        let mut light = 0;
        for [red, green, blue, _] in target.read(&gpu.device).as_chunks::<4>().0 {
            assert!(
                red == green && green == blue,
                "{name} has a colour of its own"
            );
            light += usize::from(*red);
        }
        let lit = light / usize::from(u8::MAX);
        assert!((12..500).contains(&lit), "{name} lit {lit} pixels of 576");
    }
}

#[test]
fn the_font_registers_the_name_we_ask_for() {
    let name: Vec<u8> = FONT_FAMILY
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    assert!(FONT.windows(name.len()).any(|window| window == name));
}

/// Two bytes of the font as a number.
fn short(at: usize) -> usize {
    let bytes: [u8; 2] = FONT
        .get(at..at + 2)
        .unwrap_or(&[0; 2])
        .try_into()
        .unwrap_or_default();
    usize::from(u16::from_be_bytes(bytes))
}

fn long(at: usize) -> usize {
    short(at) << 16 | short(at + 2)
}

/// Where a table of the font begins.
fn table(name: [u8; 4]) -> usize {
    let mut entries = (0..short(4)).map(|n| 12 + n * 16);
    let entry = entries.find(|at| FONT.get(*at..at + 4) == Some(&name));
    entry.map_or(0, |at| long(at + 8))
}

/// A style that names an axis the font lacks is set without it and says nothing.
#[test]
fn the_font_has_its_glyphs_and_every_axis_that_is_used() {
    assert_eq!(short(table(*b"maxp") + 4), 688, "glyphs");
    let begin = table(*b"fvar");
    let (first, count, size) = (short(begin + 4), short(begin + 8), short(begin + 10));
    let axes = (0..count).map(|n| begin + first + n * size).map(|at| {
        // The ends of the range, whole numbers here, are followed by a fraction in two bytes.
        let end = |at: usize| u16::try_from(short(at)).unwrap_or_default().cast_signed();
        let name = std::str::from_utf8(&FONT[at..at + 4]).unwrap();
        (name, end(at + 4), end(at + 12))
    });
    let axes: Vec<_> = axes.collect();
    for (name, least, most) in [
        ("opsz", 11, 57),
        ("wght", 300, 850),
        ("wdth", 55, 120),
        ("slnt", -10, 0),
        ("ROND", 0, 100),
    ] {
        let has = |axis: &(&str, i16, i16)| axis.0 == name && axis.1 <= least && axis.2 >= most;
        assert!(axes.iter().any(has), "{name} in {axes:?}");
    }
}
