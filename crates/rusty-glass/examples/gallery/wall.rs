//! What moves behind the glass.

use rune::{Color, El, Pixels, ScrollSpec, SurfaceFit};

use crate::{covers, leaves};

/// What the wall is made of.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Wall {
    Covers,
    Leaves,
    Plain(f32),
}

/// Height of a cover. With it the second row stands in the middle of a window 800 high.
const HEIGHT: f32 = 245.0;
/// Which cover hangs where. The calm ones are behind what stands in the middle.
const ORDER: [usize; 20] = [
    1, 4, 0, 11, 2, //
    5, 7, 6, 8, 10, //
    9, 2, 1, 0, 4, //
    3, 11, 5, 9, 6,
];

pub(crate) struct Pictures {
    covers: Vec<Pixels>,
    leaves: Pixels,
}

impl Pictures {
    pub(crate) fn new() -> Self {
        Self {
            covers: covers::all(),
            leaves: leaves::picture(),
        }
    }
}

fn grey(encoded: f32) -> Color {
    let v = ((encoded + 0.055) / 1.055).powf(2.4);
    Color {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    }
}

/// The wall, `width` points wide, in as many columns as have room.
pub(crate) fn wall(wall: Wall, pictures: &Pictures, width: f32) -> El {
    let area = rune::el().absolute(0.0, 0.0).w_full().h_full();
    match wall {
        Wall::Plain(v) => return area.fill(grey(v)),
        Wall::Leaves => return area.pixels_fit(&pictures.leaves, SurfaceFit::Fill),
        Wall::Covers => {}
    }
    let columns = if width < 600.0 { 2 } else { 5 };
    let rows = (0..8).map(|row| {
        rune::row()
            .w_full()
            .gap(16.0)
            .children((0..columns).filter_map(move |column| {
                let place = (row * columns + column) % ORDER.len();
                let picture = pictures.covers.get(*ORDER.get(place)?)?;
                Some(
                    rune::el()
                        .grow(1.0)
                        .flex_basis(0.0)
                        .min_w(0.0)
                        .h(HEIGHT)
                        .radius(20.0)
                        .pixels_fit(picture, SurfaceFit::Fill),
                )
            }))
    });
    let rows = rune::col().w_full().padding(16.0).gap(16.0).children(rows);
    area.child(
        rune::col()
            .key("wall")
            .w_full()
            .h_full()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(rows),
    )
}
