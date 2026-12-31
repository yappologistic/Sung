// The cover as something liquid. It is very soft already, and here its light is folded into itself:
// three pictures of it, each larger than the window and turning another way, run into one another
// where slow currents carry them.
//
// Whatever the currents do, a pixel is a mean of colours of the soft cover, taken as light,
// and then goes some way to black on a dark page and to white on a light one, away from the words.
// So words that can be read on those colours can be read everywhere, at every moment.
//
// Parameters: 0 how far the currents are, 1 how strong the low notes are, 2 whether the page is
// dark.

// The cover without an end: past an edge comes its mirror image, and it slows down before it turns
// round, so there is neither a seam nor a fold with an edge. The square of what a screen is told is
// close to its light, and costs far less than the exact way there and back.
fn cover_at(at: vec2<f32>) -> vec3<f32> {
    let there = abs(fract(at * 0.5 + 0.25) * 2.0 - 1.0);
    let light = rune_tex0_srgb(there * there * (3.0 - 2.0 * there)).rgb;
    return light * light;
}

fn turned_by(at: vec2<f32>, angle: f32) -> vec2<f32> {
    let along = vec2<f32>(cos(angle), sin(angle));
    return vec2<f32>(dot(at, along), dot(at, vec2<f32>(-along.y, along.x)));
}

// Currents: each one bends what the one before has bent, which is what makes folds out of waves.
fn carried(from_at: vec2<f32>, way: f32) -> vec2<f32> {
    var at = from_at;
    var wide = 1.3;
    var deep = 0.34;
    for (var turn = 0u; turn < 4u; turn++) {
        let k = f32(turn);
        // No two of them come round in the same time, so the picture never repeats.
        at += deep * vec2<f32>(
            sin(at.y * wide + way * (0.61 + 0.17 * k) + k * 2.1),
            cos(at.x * wide - way * (0.53 + 0.13 * k) + k * 1.3)
        );
        // By 40 degrees, so that no two of them run the same way.
        at = vec2<f32>(at.x * 0.766 + at.y * 0.643, at.y * 0.766 - at.x * 0.643);
        wide *= 1.55;
        deep *= 0.62;
    }
    return at;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let way = rune_param(0u);
    let swell = rune_param(1u);
    let short = max(min(u_rune.size.x, u_rune.size.y), 1.0);
    let at = (in.uv - 0.5) * u_rune.size / short;
    let flow = carried(at, way);
    let far = cover_at(turned_by(at + flow * 0.22, way * 0.21) * 0.62);
    let middle = cover_at(turned_by(flow, 1.9 - way * 0.17) * 0.55 + vec2<f32>(0.31, 0.12));
    let near = cover_at(turned_by(flow * 1.25 - at * 0.4, 4.1 + way * 0.13) * 0.5 - vec2<f32>(0.2, 0.37));
    // Where one lies over the others changes along the folds.
    let folds = vec3<f32>(
        0.0,
        sin(flow.x * 1.9 + way * 0.37),
        sin(flow.y * 2.3 - way * 0.43 + 1.7)
    );
    // Light gathers in some places and shade in others, and the low notes make it brighter: the
    // lightest of the three counts for more there, or the darkest.
    let gathers = 9.0 * sin(flow.x * 1.1 - flow.y * 1.4 + way * 0.29) + 16.0 * swell;
    let tones = sqrt(vec3<f32>(
        dot(far, vec3<f32>(0.2126, 0.7152, 0.0722)),
        dot(middle, vec3<f32>(0.2126, 0.7152, 0.0722)),
        dot(near, vec3<f32>(0.2126, 0.7152, 0.0722))
    ));
    let weights = exp(1.9 * folds + gathers * (tones - tones.x));
    let mixed = (far * weights.x + middle * weights.y + near * weights.z)
        / (weights.x + weights.y + weights.z);
    // The folds have a side to the light and one away from it, as silk and water do.
    let lean = sin(flow.x * 2.7 + flow.y * 1.9 + way * 0.23) + 0.5 * sin(flow.y * 3.9 - flow.x * 1.5);
    let shade = smoothstep(-0.5, 1.4, lean) * (0.62 - 0.2 * swell);
    let shaded = mix(mixed, vec3<f32>(1.0 - rune_param(2u)), shade);
    // Noise of one step of a byte, or a slow change of colour would stand in bands.
    let grain = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    return rune_from_srgb(vec4<f32>(sqrt(shaded) + grain / 255.0, 1.0));
}
