//! Corner radii (M `/styles/shape/corner-radius-scale`, T `ShapeTokens`) and the one shape that
//! is not a rectangle.

use rune::Path;

/// 4: the inner corners of a segmented list.
pub const EXTRA_SMALL: f32 = 4.0;
/// The corners of a checkbox (T `CheckboxTokens`, `ContainerShape`).
pub const CHECKBOX: f32 = 2.0;
/// 8: covers in rows and tiles.
pub const SMALL: f32 = 8.0;
/// 12: covers from 112 up, pressed icon buttons, cards.
pub const MEDIUM: f32 = 12.0;
/// 16: panes, menus, the outer corners of a segmented list.
pub const LARGE: f32 = 16.0;
/// 28: dialogs and sheets.
pub const EXTRA_LARGE: f32 = 28.0;

/// The radius that makes a box `height` high fully round.
pub fn full(height: f32) -> f32 {
    height * 0.5
}

/// The outline of play, centred in a `size` square: a circle, Material's nine-sided cookie
/// (S `MaterialShapes.kt`, `Cookie9Sided`) or a square with [`MEDIUM`] corners, and anything
/// between.
///
/// `cookie` and `square` run from 0 to 1 and may pass a little beyond, as a spring does. Beyond
/// the square there is nothing: its sides would bend inward, so it stops there. The outline is
/// one radius per angle, so it can turn round at any point of the way.
pub fn play(size: f32, cookie: f32, square: f32) -> Path {
    // Eight to a lobe, so every lobe looks the same, and one at each corner of the square.
    // Many more would be closer together than the renderer can smooth: at 180 two thirds of the
    // pixels along the edge were fully on or off, at 72 half of them, and fewer do no better.
    const POINTS: u16 = 72;
    let square = square.clamp(0.0, 1.0);
    let half = size * 0.5;
    let corner = (half - MEDIUM).max(0.0);
    let point = |i: u16| {
        // From the top, where Material puts the first lobe.
        let angle = f32::from(i) / f32::from(POINTS) * std::f32::consts::TAU;
        let (sin, cos) = angle.sin_cos();
        let lobed = half * (1.0 + (lobes(angle) - 1.0) * cookie);
        // The rounded square along this ray: its flat side, or the arc round the corner's
        // centre if the side has already turned.
        let (long, short) = (sin.abs().max(cos.abs()), sin.abs().min(cos.abs()));
        let side = half / long;
        let boxed = if side * short <= corner {
            side
        } else {
            let along = corner * (long + short);
            along
                + (along * along - 2.0 * corner * corner + MEDIUM * MEDIUM)
                    .max(0.0)
                    .sqrt()
        };
        let radius = lobed + (boxed - lobed) * square;
        [half + radius * sin, half - radius * cos]
    };
    let mut path = Path::new().move_to(point(0));
    for i in 1..POINTS {
        path = path.line_to(point(i));
    }
    path.close()
}

/// How far the nine-sided cookie reaches at `angle` from the middle of a lobe, with 1 at the
/// top of the lobes.
///
/// Material describes it as a star with nine points at 1 and nine dips at 0.8, all rounded by
/// 0.5. A side of 0.369 has no room for two such roundings, and `RoundedPolygon.kt` then shrinks
/// both by the same share, to 0.281. That leaves two arcs of one radius and no straight line
/// between them: one about a centre inside, one about a centre outside.
fn lobes(angle: f32) -> f32 {
    const TURN: f32 = std::f32::consts::TAU / 9.0;
    // All of it divided by 0.902, how far the rounded points reach.
    const ARC: f32 = 0.3115;
    const INSIDE: f32 = 0.6885;
    const OUTSIDE: f32 = 1.2239;
    // Where the arcs meet: 12.83 degrees from the middle of a lobe.
    const MEET: f32 = 0.2239;
    let off = (angle - (angle / TURN).round() * TURN).abs();
    if off < MEET {
        INSIDE * off.cos() + (ARC * ARC - (INSIDE * off.sin()).powi(2)).max(0.0).sqrt()
    } else {
        let off = TURN * 0.5 - off;
        OUTSIDE * off.cos() - (ARC * ARC - (OUTSIDE * off.sin()).powi(2)).max(0.0).sqrt()
    }
}
