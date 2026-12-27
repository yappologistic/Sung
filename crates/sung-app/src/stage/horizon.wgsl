// The sound as a landscape: each ridge is the spectrum of one moment, drawn as a line of light. New
// ones rise at the feet of whoever looks and travel away to the horizon, where the cover stands as
// the sun. A sound without low notes is a plain, silence is water.
//
// Parameters
//   0      where the horizon is, from the top, in points
//   1 2 3  the sun: its middle and its radius
//   4      how far the newest ridge has gone toward the place of the next, from 0 to 1
//   5      the row of the picture of the sound that holds the newest ridge
//   6      how strong the low notes are now
//   7      1 for night and 0 for day
//   24     where the title ends, from the top
//   8-11   the sky above, 12-15 the sky at the horizon, 16-19 the light, 20-23 the ground
// The picture of the sound has a row for each moment and a column for each band, the lowest first.

const RIDGES: f32 = 56.0;
const NEAR: f32 = 1.0;
const DEEP: f32 = 0.155;

fn sound(age: f32, band: f32) -> f32 {
    let size = rune_tex0_size();
    let row = fract((rune_param(5u) - age + 0.5) / size.y + 1.0);
    // A curve through the bands and not a line from one to the next.
    let at = clamp(band, 0.0, 1.0) * (size.x - 1.0);
    let cell = floor(at);
    let f = at - cell;
    let x = (cell + f * f * (3.0 - 2.0 * f) + 0.5) / size.x;
    return rune_tex0(vec2<f32>(x, row)).r;
}

fn hash(at: vec2<f32>) -> f32 {
    return fract(sin(dot(at, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn rough(at: f32, seed: f32) -> f32 {
    let cell = floor(at);
    let f = at - cell;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(hash(vec2<f32>(cell, seed)), hash(vec2<f32>(cell + 1.0, seed)), u) - 0.5;
}

// How high a ridge is at `x`, from -1 to 1 across the window at the feet of whoever looks.
fn height(age: f32, x: f32) -> f32 {
    // Round where the two halves meet, or every ridge would have a fold there.
    let out = sqrt(x * x + 0.0012) - 0.0346;
    // Down the middle runs a valley, or the hills would stand before the sun.
    let valley = smoothstep(0.05, 0.62, out);
    let band = pow(clamp(out / 1.55, 0.0, 1.0), 0.85);
    let loud = sound(age, band);
    let serial = floor(rune_param(5u) - age + 4096.0);
    let grain = rough(x * 9.0, serial) * 0.5 + rough(x * 23.0, serial + 7.0) * 0.28;
    return max((loud * (0.32 + 0.68 * valley) + 0.10 * valley) * (1.0 + 0.55 * grain), 0.0);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let pixel = in.uv * u_rune.size;
    let line = rune_param(0u);
    let sun = vec2<f32>(rune_param(1u), rune_param(2u));
    let radius = rune_param(3u);
    let beat = rune_param(6u);
    let night = rune_param(7u);
    let above = rune_linear_to_srgb(u_rune.params[2].rgb);
    let low = rune_linear_to_srgb(u_rune.params[3].rgb);
    let light = rune_linear_to_srgb(u_rune.params[4].rgb);
    let ground = rune_linear_to_srgb(u_rune.params[5].rgb);
    let depth = max(u_rune.size.y - line, 1.0);
    let wide = u_rune.size.x * 0.5;
    let grain = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;

    // The sky, with the light of the sun in it, which breathes with the low notes.
    let up = clamp((line - pixel.y) / max(line, 1.0), 0.0, 1.0);
    var colour = mix(low, above, pow(up, 0.62));
    let off = length((pixel - sun) * vec2<f32>(1.0, 1.12));
    let glow = exp(-max(off - radius, 0.0) / (radius * (0.62 + 0.42 * beat)));
    let wash = exp(-max(off - radius, 0.0) / (radius * 2.6));
    // The title stands at the top, and there the sky stays as dark, or as light, as it has to be.
    let clear = smoothstep(rune_param(24u), rune_param(24u) * 2.0, pixel.y);
    let lit = (glow * (0.42 + 0.22 * beat) + wash * 0.20) * mix(0.72, 1.0, night);
    // By day the light round the sun is white: its own colour would lie on the sky as a shadow.
    let halo = mix(mix(light, vec3<f32>(1.0), 0.9), light, night);
    colour = mix(colour, halo, lit * mix(0.12, 1.0, clear));
    let cover = rune_sample_srgb(in.uv);
    colour = mix(colour, cover.rgb, cover.a);
    // Haze over the foot of the sun.
    let haze = exp(-max(line - pixel.y, 0.0) / (radius * 0.30));
    colour = mix(colour, mix(low, light, 0.35), haze * 0.55);

    // The ridges, from the nearest to the farthest. The first that reaches above this pixel is what
    // is seen here. Those whose foot is far below cannot.
    let tall = depth * 0.62;
    let went = rune_param(4u);
    let below = pixel.y - line + tall * 0.03;
    if (below > -tall * 0.18) {
        for (var i = 0.0; i < RIDGES; i += 1.0) {
            let z = NEAR + (i + went) * DEEP;
            let foot = line + depth / z;
            let most = tall / z;
            if (foot - most * 1.25 > pixel.y) {
                continue;
            }
            let x = (pixel.x - sun.x) * z / wide;
            let age = i;
            // It rises where it comes in and sinks away before the horizon.
            let far = (i + went) / RIDGES;
            let size = smoothstep(0.0, 0.05, far + 0.012) * (1.0 - 0.45 * far);
            let h = height(age, x);
            let top = foot - h * most * size;
            let px = 1.0 / u_rune.scale;
            if (pixel.y < top - 9.0 * px - 14.0 / z) {
                continue;
            }
            // How steep the line is here, so that it is equally thick on a slope.
            let next = height(age, x + 2.0 * px * z / wide);
            let lean = (h - next) * most * size / (2.0 * px);
            let square = 1.0 / sqrt(1.0 + lean * lean);
            let from = (pixel.y - top) * square;
            let thick = mix(0.55, 1.35, 1.0 / z);
            let edge = 1.0 - smoothstep(thick, thick + px * 1.4, abs(from));
            // Slopes that face the sun take its light, and so does the valley before it.
            let facing = clamp(0.5 - 0.35 * lean * x / sqrt(x * x + 0.004), 0.0, 1.0);
            let path = exp(-x * x * 9.0);
            let shine = mix(0.42, 1.0, facing) * (0.55 + 0.55 * h) + 0.42 * path;
            let mist = 1.0 - exp(-2.3 * far);
            let ink = mix(light * mix(0.62, 1.12, night), mix(low, light, 0.55), mist * 0.75);
            if (from >= -px * 0.5) {
                // The ground falls off into its own shade, lit from the ridge down.
                let down = clamp((pixel.y - top) / (most * 0.55 + 6.0), 0.0, 1.0);
                var land = mix(mix(ground, light, (0.20 + 0.22 * path) * mix(0.6, 1.0, facing)), ground, pow(down, 0.55));
                land = mix(land, mix(low, light, 0.25), mist * 0.62);
                let body = mix(land, ink, clamp(edge * shine, 0.0, 1.0));
                colour = body;
                break;
            }
            // The light of the line reaches into the air above it.
            let air = exp(from / (2.5 + 7.0 / z)) * 0.32 * shine;
            colour = mix(colour, ink, clamp(max(edge * shine, air), 0.0, 1.0));
        }
    }
    return rune_from_srgb(vec4<f32>(colour + grain / 255.0, 1.0));
}
