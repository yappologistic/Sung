//! A picture cut to one of Material's abstract shapes, or to anything between two.

use std::sync::LazyLock;

use rune::{El, ElementShader, Live, ShaderSpec};
use sung_theme::Form;

/// The two shapes are 25 distances each, then come how many lobes they have and how much of the
/// second there is. The edge is as soft as one pixel, square to the edge.
static CUT: LazyLock<ShaderSpec> = LazyLock::new(|| {
    ShaderSpec::new(
        r"
const PI: f32 = 3.14159265;

fn reach(first: u32, lobes: f32, turn: f32) -> f32 {
    let whole = 2.0 * PI / lobes;
    let off = abs(turn - round(turn / whole) * whole) / whole * 48.0;
    let step = min(u32(off), 23u);
    let near = rune_param(first + step);
    return near + (rune_param(first + step + 1u) - near) * (off - f32(step));
}

fn outline(turn: f32) -> f32 {
    let from = reach(0u, rune_param(50u), turn);
    return from + (reach(25u, rune_param(51u), turn) - from) * rune_param(52u);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let at = in.uv * 2.0 - 1.0;
    let far = length(at);
    let turn = atan2(at.x, -at.y);
    let lean = (outline(turn + 0.01) - outline(turn - 0.01)) / 0.02 / max(far, 0.1);
    let half = 0.5 * u_rune.size.x * u_rune.scale;
    let inside = (outline(turn) - far) * half / sqrt(1.0 + lean * lean);
    return rune_sample(in.uv) * clamp(inside + 0.5, 0.0, 1.0);
}
",
    )
});

/// What cuts, for a window to have ready before it is needed: made in the frame that shows the
/// first one it takes 30 ms.
pub fn cut_shader() -> ShaderSpec {
    CUT.clone()
}

/// `picture`, a square, cut to the shape that lies `morph` of the way between `from` and `to`.
/// It follows `morph` without the view being built again.
pub fn cut(picture: El, from: &Form, to: &Form, morph: &Live<f32>) -> El {
    let mut shader = ElementShader::new(&*CUT).hide_while_compiling();
    for far in from.reach.iter().chain(&to.reach) {
        shader = shader.uniform_f32(*far);
    }
    let shader = shader.uniform_f32(from.lobes).uniform_f32(to.lobes);
    picture.shader(shader.live_f32(morph))
}
