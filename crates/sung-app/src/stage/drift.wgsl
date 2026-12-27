// Five fields of colour that wander over the window. Each pixel is a mean of the five, by how near
// they are, taken in linear light: no pixel is lighter or darker than the lightest and the darkest
// of them, so words that can be read on all five can be read everywhere, at every moment.
//
// Parameters: 0 to 19 the colours as linear light, 20 how far the wandering is, 21 how strong the
// low notes are.

fn near(at: vec2<f32>, field: u32, way: f32, swell: f32) -> f32 {
    let k = f32(field);
    // No two of them come round in the same time, so the picture never repeats.
    let turn = vec2<f32>(way * (0.31 + 0.043 * k) + k * 2.4, way * (0.23 + 0.057 * k) + k * 1.7);
    let middle = vec2<f32>(sin(turn.x) * 0.62, cos(turn.y) * 0.55 + 0.12 * sin(turn.x * 1.7));
    let reach = (0.44 - 0.035 * k) * (1.0 + swell * (0.42 - 0.07 * k));
    let off = at - middle;
    return exp(-dot(off, off) / (2.0 * reach * reach));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let way = rune_param(20u);
    let swell = rune_param(21u);
    let wide = u_rune.size.x / max(u_rune.size.y, 1.0);
    var at = in.uv * 2.0 - 1.0;
    // On a long window the fields lie farther apart, and stay round.
    at = at * vec2<f32>(max(wide, 1.0), max(1.0 / wide, 1.0)) / sqrt(max(wide, 1.0 / wide));
    // They are drawn into one another a little, as ink in water is.
    at += 0.16 * vec2<f32>(sin(at.y * 2.3 + way * 0.41), cos(at.x * 1.9 - way * 0.37));
    at += 0.07 * vec2<f32>(sin(at.y * 4.7 - way * 0.63), cos(at.x * 4.1 + way * 0.53));
    var sum = vec3<f32>(0.0);
    var all = 0.0;
    for (var field = 0u; field < 5u; field++) {
        // The most common colour of the cover is the ground the others lie on.
        let weight = near(at, field, way, swell) + select(0.0, 0.10, field == 0u);
        sum += u_rune.params[field].rgb * weight;
        all += weight;
    }
    let colour = rune_linear_to_srgb(sum / all);
    // Noise of one step of a byte, or a slow change of colour would stand in bands.
    let grain = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    return rune_from_srgb(vec4<f32>(colour + grain / 255.0, 1.0));
}
