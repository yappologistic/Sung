// The light that runs through a line of words while it is sung. The line is drawn in the ink of
// what was sung, and what is not sung yet gets the quieter one here. So a letter keeps its edges
// and an emoji its colours.
//
// The way of the light goes along the rows of the line in the order they are read in. Each pixel
// looks for the piece of a row it is nearest to, and is lit by how far the light is past it.
//
// Parameters: 0 how far the light has come, 1 how long its edge is, 2 how many pieces there are, 4
// above this all is lit, 5 below this nothing is, 6 below this nobody sings and nothing is changed, 8 to 11 the ink of what was sung, 12 to 15 that of
// what was not, 16 to 47 for each piece its left, right, top and bottom, 48 to 55 for each how long
// the way to it is and one more, less than 0 where it goes to the left.

fn outside(at: f32, from: f32, to: f32) -> f32 {
    return max(max(from - at, at - to), 0.0);
}

fn lit_at(at: vec2<f32>) -> f32 {
    if at.y < rune_param(4u) || at.y > rune_param(6u) {
        return 1.0;
    }
    if at.y > rune_param(5u) {
        return 0.0;
    }
    var far = 0.0;
    var nearest = 1e9;
    let count = u32(rune_param(2u));
    for (var piece = 0u; piece < count; piece++) {
        let sides = u_rune.params[4u + piece];
        // The row counts for more than the place in it.
        let off = outside(at.y, sides.z, sides.w) * 1000.0 + outside(at.x, sides.x, sides.y);
        if off < nearest {
            nearest = off;
            let way = rune_param(48u + piece);
            let into = select(at.x - sides.x, sides.y - at.x, way < 0.0);
            far = abs(way) - 1.0 + into;
        }
    }
    return smoothstep(0.0, 1.0, (rune_param(0u) - far) / max(rune_param(1u), 0.01));
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let drawn = rune_sample_srgb(in.uv);
    if drawn.a <= 0.0 {
        return vec4<f32>(0.0);
    }
    let sung = rune_linear_to_srgb(u_rune.params[2].rgb);
    let still = rune_linear_to_srgb(u_rune.params[3].rgb);
    let there = 1.0 - lit_at(in.uv * u_rune.size);
    let ink = clamp(drawn.rgb + (still - sung) * there, vec3<f32>(0.0), vec3<f32>(1.0));
    return rune_from_srgb(vec4<f32>(ink, drawn.a));
}
