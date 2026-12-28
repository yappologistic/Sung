// The queue as records that stand in a row on a dark, polished shelf. One picture is worked out from
// the front to the back: for every pixel, where the line of sight meets each sleeve, and what of it
// is seen there. The covers lie side by side in the element this is drawn over.
//
// Lengths are in points. The sleeve in the middle stands on the plane of the window, so it is as
// large as it says and exactly where an element of that size would be. Records are counted from the
// one the cells below are around.
//
// Parameters
//   0 1    the middle of the sleeve that faces the window
//   2      how long its side is
//   3      where the row ends on the right, or 0 where it runs out of the window
//   4      how far the row has gone past the first record, from -0.5 to 0.5 while it moves
//   5      how far the disc stands out of the sleeve, from 0 to 1
//   6      how far it has turned, in radians
//   7      whether the sleeve in the middle is drawn: 0 while the cover itself stands there
//   8 9 10 how large a large cell and a small one are, and whether they lie along the width
//   11 12  the first record there is, and the last
//   13     the one that plays
//   14 15  the one that played before it, and how far its disc still stands out
//   16-19  what far things fade into, as linear light
//   20-23  the colour of the light

const SIDES: i32 = 4;
const LIGHT: f32 = -0.95;

struct Hit {
    at: vec2<f32>,   // on the sleeve, from its middle, in points
    px: vec2<f32>,   // how much of it one pixel covers
    seen: f32,       // whether the line of sight meets the plane before the eye
};

fn ease(v: f32) -> f32 {
    let x = clamp(v, 0.0, 1.0);
    return x * x * (3.0 - 2.0 * x);
}

// Where a line of sight through a pixel meets a sleeve that stands `along` to the side, `deep` behind
// the window and turned by `turn`.
fn meet(eye: vec2<f32>, far: f32, pixel: vec2<f32>, along: f32, deep: f32, turn: f32) -> Hit {
    let way = pixel - eye;
    let s = sin(turn);
    let c = cos(turn);
    let across = way.x * s - far * c;
    var hit: Hit;
    let t = ((along - eye.x) * s - (far + deep) * c) / select(across, -0.001, abs(across) < 0.001);
    let place = vec3<f32>(eye + way * t, far * (t - 1.0));
    hit.at = vec2<f32>((place.x - along) * c + (place.z - deep) * s, place.y);
    let one = t / u_rune.scale;
    hit.px = vec2<f32>(one / max(abs(c - s * way.x / far), 0.12), one);
    hit.seen = select(0.0, 1.0, t > 0.05);
    return hit;
}

// The cell of a record in the element: left, top and side, in points.
fn cell(k: i32) -> vec3<f32> {
    let large = rune_param(8u);
    let small = rune_param(9u);
    var run = 0.0;
    var rest = 0.0;
    var side = large;
    if (abs(k) <= 1) {
        run = f32(k + 1) * large;
    } else {
        side = small;
        rest = large;
        run = f32(select(k + 1, k + SIDES, k < 0)) * small;
    }
    return select(vec3<f32>(rest, run, side), vec3<f32>(run, rest, side), rune_param(10u) > 0.5);
}

fn cover(place: vec3<f32>, uv: vec2<f32>) -> vec3<f32> {
    let edge = 0.75 / (place.z * u_rune.scale);
    let at = place.xy + clamp(uv, vec2<f32>(edge), vec2<f32>(1.0 - edge)) * place.z;
    return rune_sample_srgb(at / u_rune.size).rgb;
}

// The same as if seen without focus, `soft` in shares of its side.
fn blurred(place: vec3<f32>, uv: vec2<f32>, soft: vec2<f32>, spin: f32) -> vec3<f32> {
    if (max(soft.x, soft.y) * place.z * u_rune.scale < 0.6) {
        return cover(place, uv);
    }
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 9; i++) {
        let far = sqrt((f32(i) + 0.5) / 9.0);
        let turn = f32(i) * 2.399963 + spin;
        sum += cover(place, uv + soft * far * vec2<f32>(cos(turn), sin(turn)));
    }
    return sum / 9.0;
}

fn noise(at: f32) -> f32 {
    let whole = floor(at);
    let f = at - whole;
    let a = fract(sin(whole * 12.9898) * 43758.5453);
    let b = fract(sin((whole + 1.0) * 12.9898) * 43758.5453);
    return mix(a, b, f * f * (3.0 - 2.0 * f));
}

// The disc at `at` from its middle, in shares of its radius. The light stays where it is while the
// grooves go round under it; that is what makes a record glow in two fans.
fn disc(at: vec2<f32>, px: f32, spin: f32, label: vec3<f32>, light: vec3<f32>, grain: f32) -> vec4<f32> {
    let r = length(at);
    let soft = max(px, 0.0005);
    let whole = clamp((1.0 - r) / soft + 0.5, 0.0, 1.0);
    if (whole <= 0.0) {
        return vec4<f32>(0.0);
    }
    let around = atan2(at.y, at.x);
    let groove = 0.62 * noise(r * 95.0) + 0.38 * noise(r * 37.0 + 9.0);
    // A disc is never quite flat, so the light sways a little as it turns.
    let sway = 0.045 * sin(spin + r * 5.0) + 0.02 * sin(spin * 2.0 + r * 13.0);
    let fan = 0.5 + 0.5 * cos(2.0 * (around - LIGHT + sway));
    let second = 0.5 + 0.5 * cos(2.0 * (around - LIGHT - 1.15 - sway));
    var shine = pow(fan, 26.0) * 0.55 + pow(fan, 5.0) * 0.13 + pow(second, 40.0) * 0.16;
    shine *= 0.55 + 0.6 * groove;
    // Between two songs the grooves lie apart: narrow, smooth and darker.
    for (var i = 0; i < 4; i++) {
        let gap = 0.47 + 0.125 * f32(i) + 0.013 * f32((i * 7) % 3);
        shine *= 1.0 - 0.55 * (1.0 - smoothstep(0.003, 0.003 + soft + 0.004, abs(r - gap)));
    }
    let ground = vec3<f32>(0.045, 0.045, 0.052) + 0.018 * groove;
    var colour = ground + shine * mix(vec3<f32>(1.0), light, 0.45);
    // The thick rim takes the light.
    let rim = 1.0 - smoothstep(0.0, 0.010 + soft, abs(r - 0.985));
    colour += rim * (0.10 + 0.42 * pow(fan, 3.0)) * mix(vec3<f32>(1.0), light, 0.3);
    // The smooth part within the last groove, and the paper of the label.
    let run_out = 1.0 - smoothstep(0.415 - soft, 0.415 + soft, r);
    colour = mix(colour, vec3<f32>(0.05) + 0.24 * pow(fan, 9.0) * mix(vec3<f32>(1.0), light, 0.4), run_out);
    let paper = 1.0 - smoothstep(0.36 - soft, 0.36 + soft, r);
    let lit = label * (0.92 + 0.16 * pow(fan, 3.0));
    colour = mix(colour, lit, paper);
    let pressed = 1.0 - smoothstep(0.0, 0.006 + soft, abs(r - 0.335));
    colour *= 1.0 - 0.16 * pressed * paper;
    let hole = 1.0 - smoothstep(0.026 - soft, 0.026 + soft, r);
    colour = mix(colour, vec3<f32>(0.03), hole);
    return vec4<f32>(colour + grain / 255.0, 1.0) * whole;
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let pixel = in.uv * u_rune.size;
    let middle = vec2<f32>(rune_param(0u), rune_param(1u));
    let side = rune_param(2u);
    let half = side * 0.5;
    let went = rune_param(4u);
    let out_by = rune_param(5u);
    let spin = rune_param(6u);
    let first = i32(rune_param(11u));
    let last = i32(rune_param(12u));
    let haze = rune_linear_to_srgb(u_rune.params[4].rgb);
    let light = rune_linear_to_srgb(u_rune.params[5].rgb);
    let plays = i32(rune_param(13u));
    let played = i32(rune_param(14u));
    let far = side * 2.6;
    let eye = vec2<f32>(middle.x + side * 0.10, middle.y - side * 0.30);
    let grain = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    let floor_y = middle.y + half;

    var sum = vec4<f32>(0.0);
    // From the nearest to the farthest; what is covered is not worked out.
    for (var i = 0; i <= 2 * SIDES && sum.a < 0.996; i++) {
        // 0, 1, -1, 2, -2: with the row on its way to the left the right one comes first.
        let ahead = select(-1, 1, went >= 0.0);
        let k = ((i + 1) / 2) * select(-ahead, ahead, i % 2 == 1);
        if (k < first || k > last) {
            continue;
        }
        let d = f32(k) - went;
        let away = abs(d);
        let to = sign(d);
        // Out of the middle it steps back, turns to the middle and joins the row.
        let step = ease(away);
        let beyond = max(away - 1.0, 0.0);
        // The disc needs room on its right.
        let right = select(0.0, 0.30, d > 0.0);
        let along = middle.x + to * side * (step * (0.80 + right) + beyond * 0.40);
        let deep = side * (step * 0.62 + beyond * 0.34);
        let turn = -to * step * 0.98;
        let hit = meet(eye, far, pixel, along, deep, turn);
        if (hit.seen < 0.5) {
            continue;
        }
        var at = vec2<f32>(hit.at.x, hit.at.y - middle.y);
        // Below the shelf's edge is its polish, in which everything stands on its head.
        let mirrored = at.y > half;
        let below = (at.y - half) / side;
        var fade = 1.0;
        if (mirrored) {
            at.y = side - at.y;
            fade = 0.30 * pow(clamp(1.0 - below / 0.42, 0.0, 1.0), 2.0);
        }
        if (fade <= 0.002 || at.y < -half - hit.px.y) {
            continue;
        }
        let blur = 0.55 * max(away - 0.35, 0.0) + select(0.0, 1.5 + 26.0 * below, mirrored);
        let place = cell(k);
        // Nearer things are lit; the row runs off into the haze.
        let dim = 1.0 - exp(-0.62 * max(away - 0.15, 0.0));

        let edge = (vec2<f32>(half) - abs(at)) / (hit.px * (1.0 + blur * 0.6));
        // The corners of a sleeve are just not sharp.
        let round = 3.0;
        let q = abs(at) - (half - round);
        let corner = round - length(max(q, vec2<f32>(0.0)));
        var whole = clamp(min(edge.x, edge.y) + 0.5, 0.0, 1.0);
        if (q.x > 0.0 && q.y > 0.0) {
            whole = min(whole, clamp(corner / max(hit.px.x, hit.px.y) + 0.5, 0.0, 1.0));
        }
        if (k == 0 && rune_param(7u) < 0.5 && !mirrored) {
            whole = 0.0;
        }
        if (whole > 0.0) {
            let uv = at / side + 0.5;
            let soft = vec2<f32>(blur) * hit.px * 1.6 / side;
            var colour = blurred(place, uv, soft, grain * 3.0);
            // The light comes from above on the left, and a sleeve that turns throws it back.
            let face = 1.03 - 0.10 * uv.y - 0.05 * uv.x;
            let glint = uv.x - 0.5 + 0.35 * (uv.y - 0.5) + turn * 1.15 + 0.62;
            let sheen = exp(-glint * glint * 26.0) * 0.20 * step;
            colour = colour * mix(1.0, face, step) + sheen * mix(vec3<f32>(1.0), light, 0.25);
            // Its near edges are paper.
            let paper = 1.0 - clamp(min(half - abs(at.x), at.y + half) / 1.2, 0.0, 1.0);
            colour += paper * 0.10 * step;
            colour = mix(colour, haze, dim * 0.82);
            let part = whole * fade * (1.0 - sum.a);
            sum += vec4<f32>(colour * part, part);
        }

        // The disc stands behind the sleeve it comes out of.
        let pulled = select(select(0.0, rune_param(15u), k == played), out_by, k == plays);
        if (pulled > 0.002) {
            let radius = side * 0.475;
            let gone = pulled * (1.0 - ease(away * 1.35));
            let of = vec2<f32>(at.x - gone * side * 0.56, at.y);
            let far_out = length(of) / radius;
            if (gone > 0.002 && far_out < 1.02 && at.x > -half) {
                let on = of / radius;
                let c = cos(spin);
                let s = sin(spin);
                let turned = vec2<f32>(on.x * c + on.y * s, on.y * c - on.x * s);
                let label = blurred(place, turned / 0.36 * 0.5 + 0.5, vec2<f32>(0.004 + blur * 0.004), 0.0);
                var record = disc(on, hit.px.x / radius, spin, label, light, grain);
                // The sleeve lies in front of it and takes some of its light.
                let shadow = exp(-max(at.x - half, 0.0) / (side * 0.045));
                let kept = 1.0 - 0.72 * shadow;
                record = vec4<f32>(mix(record.rgb * kept, haze * record.a, dim * 0.6), record.a);
                sum += record * fade * (1.0 - sum.a);
            }
        }

        // Where it meets the shelf no light comes.
        if (mirrored && sum.a < 0.99) {
            let across = clamp((half + side * 0.05 - abs(at.x)) / (side * 0.10), 0.0, 1.0);
            let dark = 0.50 * exp(-below * 26.0) * across * (1.0 - 0.6 * dim) * (1.0 - sum.a);
            sum = vec4<f32>(sum.rgb, sum.a + dark);
        }
    }
    // Mixed as the eye sees it, handed over as the window wants it.
    if (sum.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    var ends = 1.0;
    if (rune_param(3u) > 0.0) {
        ends = 1.0 - smoothstep(rune_param(3u) - 72.0, rune_param(3u), pixel.x);
    }
    return rune_from_srgb(vec4<f32>(sum.rgb / sum.a, sum.a * ends));
}
