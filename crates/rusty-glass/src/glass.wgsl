// One group of glass. Every piece is an instance: a box a little larger than the piece. A pixel
// belongs to the box of its nearest piece, and the others discard it, so nothing blends twice.
//
// The module `shape` explains the outline and `render` the optics. Positions are device pixels of
// the window. `rune::render::CLIP_WGSL` stands in front of this file.

const MAX: u32 = 16u;

struct Shape {
    rect: vec4<f32>,   // centre, half size
    radii: vec4<f32>,  // top left, top right, bottom right, bottom left
    tone: vec4<f32>,   // encoded, density
    ink: vec4<f32>,    // encoded, lift
    fx: vec4<f32>,     // reach, presence, glow, clear
    touch: vec4<f32>,  // pointer, most luminance under the ink, chroma
    more: vec4<f32>,   // side the lift goes to, rim, softness, pool
}

struct Group {
    origin: vec2<f32>,       // of the target in the window
    extent: vec2<f32>,       // of the target
    region: vec4<f32>,       // part of the window in the textures: corner, size
    scale: f32,
    count: f32,
    encoded: f32,            // 1 when the target takes encoded colour
    lens: f32,
    rim: f32,
    shadow: f32,
    border: f32,             // width of the outline in ink, 0 for none
    bleed: f32,
    ambient: f32,            // size of the ambient texture, as a share of the region
    liquid: f32,             // 0 for frosted glass, 1 for liquid, 2 at full strength
    stops: vec2<f32>,
    clip: vec4<f32>,
    fade: vec4<u32>,
    soft: f32,               // size of the frost texture, as a share of the region
    shapes: array<Shape, 16>,
}

@group(0) @binding(0) var<uniform> g: Group;
@group(0) @binding(1) var sharp: texture_2d<f32>;
@group(0) @binding(2) var frost: texture_2d<f32>;
@group(0) @binding(3) var ambient: texture_2d<f32>;
@group(0) @binding(4) var smp: sampler;

struct Vertex {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) piece: u32,
}

@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) piece: u32) -> Vertex {
    let s = g.shapes[piece];
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let at = (s.rect.xy + corner * (s.rect.zw + g.bleed) - g.origin) / g.extent * 2.0 - 1.0;
    return Vertex(vec4(at.x, -at.y, 0.0, 1.0), piece);
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(1.055 * pow(v, vec3(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, v <= vec3(0.04045));
}

// ---- Outline: the same distance as in shape.rs, with a smoother normal for the lens ----
//
// Distances are worked out again where they are needed and never kept in an array. An array that is
// read by a changing index lies in the card's memory and not in its registers, for every pixel of
// every piece: on an RTX 3060 that took longer than all else in a frame together.

fn radius_of(i: u32, side: vec2<f32>) -> f32 {
    let radii = g.shapes[i].radii;
    let half = g.shapes[i].rect.zw;
    let top = select(radii.x, radii.y, side.x > 0.0);
    let bottom = select(radii.w, radii.z, side.x > 0.0);
    return min(select(top, bottom, side.y > 0.0), min(half.x, half.y));
}

fn signs(v: vec2<f32>) -> vec2<f32> {
    return select(vec2(-1.0), vec2(1.0), v >= vec2(0.0));
}

fn unit(v: vec2<f32>) -> vec2<f32> {
    return v / max(length(v), 1e-4);
}

// Distance, then outward normal.
fn alone(p: vec2<f32>, i: u32) -> vec3<f32> {
    let rect = g.shapes[i].rect;
    let from = p - rect.xy;
    let side = signs(from);
    let r = radius_of(i, side);
    let q = abs(from) - rect.zw + r;
    if (q.x > 0.0 && q.y > 0.0) {
        let l = length(q);
        return vec3(l - r, side * q / max(l, 1e-5));
    }
    if (q.x > q.y) { return vec3(q.x - r, side.x, 0.0); }
    return vec3(q.y - r, 0.0, side.y);
}

// Corner circle on the side of v: centre, radius.
fn corner_of(i: u32, v: vec2<f32>) -> vec3<f32> {
    let rect = g.shapes[i].rect;
    let side = signs(v);
    let r = radius_of(i, side);
    return vec3(rect.xy + side * (rect.zw - r), r);
}

fn reach_along(i: u32, v: vec2<f32>) -> f32 {
    let c = corner_of(i, v);
    return dot(c.xy, v) + c.z;
}

fn tangent(a: vec3<f32>, b: vec3<f32>, v: vec2<f32>) -> vec2<f32> {
    let l = length(b.xy - a.xy);
    let c = (a.z - b.z) / max(l, 1e-3);
    if (l < 1e-3 || abs(c) >= 1.0) { return v; }
    let t = (b.xy - a.xy) / l;
    let q = vec2(-t.y, t.x);
    return t * c + q * sqrt(1.0 - c * c) * select(-1.0, 1.0, dot(q, v) >= 0.0);
}

struct Field {
    d: f32,          // of the joined outline
    n: vec2<f32>,    // gradient: shorter than 1 on the saddle between two pieces, where it is level
    lead: u32,
}

// Every pair is joined on its own, and what the pairs fill is added with the power 4: where one
// fill ends on a piece and the next begins, the outline has no ridge. Pairs out of reach, or
// that cannot come below the nearest piece, are left out early.
fn field(p: vec2<f32>) -> Field {
    let count = min(u32(g.count), MAX);
    var best = vec3(1e6, 0.0, 0.0);
    var lead = 0u;
    var longest = 0.0;
    for (var i = 0u; i < count; i++) {
        let one = alone(p, i);
        longest = max(longest, g.shapes[i].fx.x);
        if (one.x < best.x) { best = one; lead = i; }
    }
    if (longest < 0.5) { return Field(best.x, best.yz, lead); }
    var sum = 0.0;
    var weight = 0.0;
    var turn = vec2(0.0);
    for (var i = 0u; i < count; i++) {
        let a = alone(p, i);
        // This far from the nearest piece it neither joins it nor comes below it with another.
        if (a.x >= best.x + longest) { continue; }
        for (var j = i + 1u; j < count; j++) {
            let reach = max(g.shapes[i].fx.x, g.shapes[j].fx.x);
            if (reach < 0.5) { continue; }
            let b = alone(p, j);
            // The deepest fill is a third of the reach.
            if (abs(a.x - b.x) >= reach || min(a.x, b.x) - reach / 3.0 >= best.x) { continue; }
            let swap = b.x < a.x;
            let pair = join(p, select(i, j, swap), select(j, i, swap),
                select(a, b, swap), select(b, a, swap), reach);
            let fill = best.x - pair.x;
            if (fill > 0.0) {
                let cube = fill * fill * fill;
                sum += cube * fill;
                weight += cube;
                turn += cube * (pair.yz - best.yz);
            }
        }
    }
    if (sum <= 0.0) { return Field(best.x, best.yz, lead); }
    // The mean of what the pairs say, where the exact gradient of the sum would add them up: along
    // an edge that three pieces share it would lean to one side, and then at once to the other.
    return Field(best.x - sqrt(sqrt(sum)), best.yz + turn / max(weight, 1e-12), lead);
}

// How far `p` lies outside the line across `v` that has pieces `a` and `b` on one side, then `v`: or
// what is known already, if that is farther.
fn farther(known: vec3<f32>, p: vec2<f32>, a: u32, b: u32, v: vec2<f32>) -> vec3<f32> {
    let far = dot(p, v) - max(reach_along(a, v), reach_along(b, v));
    return select(known, vec3(far, v), far > known.x);
}

fn bitangent(a: u32, b: u32, v: vec2<f32>) -> vec2<f32> {
    return tangent(corner_of(a, v), corner_of(b, v), v);
}

// Joins piece `ia`, which is the nearer one, with `ib`: distance, then gradient.
fn join(p: vec2<f32>, ia: u32, ib: u32, da: vec3<f32>, db: vec3<f32>, reach: f32) -> vec3<f32> {
    let near = 1.0 - (db.x - da.x) / reach;
    // Close to the gradient of the filled field. The exact one goes with the root of `near`: it
    // turns so fast where the fill begins that the lens would fold the picture there.
    let slope = mix(da.yz, db.yz, 0.5 * near);
    // A direction to look for the hull in.
    let across = unit(mix(da.yz, db.yz, 0.5 * sqrt(near)));
    let filled = da.x - near * sqrt(near) * reach / 3.0;
    // The convex hull of the pair holds the fill back. Its distance is the largest over all lines
    // that have both on one side. On a flat side `across` does not say which corners the common
    // tangent touches, so the corners mirrored on either axis are tried as well.
    var hull = vec3(-1e6, da.yz);
    hull = farther(hull, p, ia, ib, da.yz);
    hull = farther(hull, p, ia, ib, db.yz);
    hull = farther(hull, p, ia, ib, across);
    hull = farther(hull, p, ia, ib, bitangent(ia, ib, across));
    hull = farther(hull, p, ia, ib, bitangent(ia, ib, across * vec2(-1.0, 1.0)));
    hull = farther(hull, p, ia, ib, bitangent(ia, ib, across * vec2(1.0, -1.0)));
    hull = farther(hull, p, ia, ib, vec2(1.0, 0.0));
    hull = farther(hull, p, ia, ib, vec2(-1.0, 0.0));
    hull = farther(hull, p, ia, ib, vec2(0.0, 1.0));
    hull = farther(hull, p, ia, ib, vec2(0.0, -1.0));
    // Where fill and hull take over from each other the lens turns over a few points.
    let ease = 4.0 * g.scale;
    return vec3(min(max(filled, hull.x), da.x), mix(slope, hull.yz, smoothstep(-ease, ease, hull.x - filled)));
}

// ---- Material ----

// How liquid the glass is, and how far it goes beyond what it was designed as.
fn liquid() -> f32 {
    return min(g.liquid, 1.0);
}

fn beyond() -> f32 {
    return max(g.liquid - 1.0, 0.0);
}

// Points over which the light under a press fades.
const GLOW_RADIUS: f32 = 40.0;

// Points by which a piece may be farther away than the nearest one and still have a say in the shadow.
const NEAR: f32 = 10.0;

struct Matter {
    tone: vec4<f32>,
    ink: vec4<f32>,
    fx: vec4<f32>,
    more: vec4<f32>,
    chroma: f32,
    half: f32,
    round: f32,
    glow: f32,
    pool: f32,
    limit: f32,
    reach: f32,              // the longest in the group
    swell: f32,              // 1 under a full press
    cast: f32,               // how strong a shadow falls here, of the pieces about as near
    high: f32,               // and how high the piece lies that casts it
}

// Pieces are painted back to front. Where two of them join, one goes over into the other along a
// ramp that is centred between them, or on the outline of the upper one where they overlap. The
// ramp is narrower than the neck, so at rest it is a hard edge.
fn matter(p: vec2<f32>) -> Matter {
    let count = min(u32(g.count), MAX);
    var one = 1e6;
    var two = 1e6;
    var lead = 0u;
    var next = 0u;
    for (var i = 0u; i < count; i++) {
        let d = alone(p, i).x;
        if (d < one) { two = one; next = lead; one = d; lead = i; }
        else if (d < two) { two = d; next = i; }
    }
    var m = Matter(vec4(0.0), vec4(0.0), vec4(0.0), vec4(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    for (var i = 0u; i < count; i++) {
        let s = g.shapes[i];
        let here = alone(p, i).x;
        let rival = select(lead, next, i == lead);
        let there = select(one, two, i == lead);
        let reach = max(s.fx.x, g.shapes[rival].fx.x);
        let ramp = max(min(reach * 0.4, 20.0 * g.scale), 0.75) * 0.5;
        // The larger of the rival's distance and 0, without the corner where they are equal.
        let ahead = here - 0.5 * (there + sqrt(there * there + ramp * ramp));
        // The lowest lies under all others. With one piece there is no rival.
        let w = select(1.0 - smoothstep(-ramp, ramp, ahead), 1.0, i == 0u);
        m.tone = mix(m.tone, s.tone, w);
        m.ink = mix(m.ink, s.ink, w);
        m.fx = mix(m.fx, s.fx, w);
        m.more = mix(m.more, s.more, w);
        m.chroma = mix(m.chroma, s.touch.w, w);
        let half = min(s.rect.z, s.rect.w);
        m.half = mix(m.half, half, w);
        let round = min(min(s.radii.x, s.radii.y), min(s.radii.z, s.radii.w));
        m.round = mix(m.round, min(round, half), w);
        let from = (p - s.touch.xy) / (GLOW_RADIUS * g.scale);
        m.glow = mix(m.glow, s.fx.z * exp(-dot(from, from)), w);
        m.pool = mix(m.pool, s.more.w, w);
        m.limit = mix(m.limit, s.touch.z, w);
        m.reach = max(m.reach, s.fx.x);
        m.swell = mix(m.swell, s.fx.z / 0.16, w);
        // Not of the nearest alone: a drop that is only coming would take away the shadow of the
        // button it hangs on.
        let near = clamp(1.0 - (here - one) / (NEAR * g.scale), 0.0, 1.0);
        m.cast = max(m.cast, near * s.fx.y);
        m.high = max(m.high, near * smoothstep(40.0, 68.0, half / g.scale));
    }
    return m;
}

fn look_up(tex: texture_2d<f32>, p: vec2<f32>, share: f32) -> vec4<f32> {
    let texel = clamp((p - g.region.xy) * share, vec2(0.5), g.region.zw * share - 0.5);
    return textureSampleLevel(tex, smp, texel / vec2<f32>(textureDimensions(tex)), 0.0);
}

// The colour of what is there, however little of it.
fn colour_of(s: vec4<f32>) -> vec3<f32> {
    return s.rgb / max(s.a, 1e-3);
}

fn behind(p: vec2<f32>, softness: f32) -> vec4<f32> {
    if (softness <= 0.001) { return look_up(sharp, p, 0.5); }
    let soft = look_up(frost, p, g.soft);
    if (softness >= 0.999) { return soft; }
    return mix(look_up(sharp, p, 0.5), soft, softness);
}

// How far toward the middle frosted glass takes the picture from, `inside` pixels from the edge.
// Across the shoulder the shift falls by EDGE of a pixel per pixel, and eases out over its last
// part.
const EDGE: f32 = 0.7;
const EASE: f32 = 0.5;

fn sideways(inside: f32, depth: f32) -> f32 {
    let u = clamp(1.0 - inside / depth, 0.0, 1.0);
    let s = min(u / EASE, 1.0);
    // The integral of a smoothstep from 0 to EASE.
    return EDGE * depth * (EASE * s * s * s * (1.0 - 0.5 * s) + max(u - EASE, 0.0));
}

// The same for liquid glass: a thick drop with a round shoulder. At its edge light is turned so
// far that the picture comes from beyond the shoulder, squeezed and the other way round. The
// shift falls off steeply from the edge inwards. Pressed, it is thicker in the middle.
const TURN: f32 = 2.7;
const FAR: f32 = 5.0;
const FAR_BEYOND: f32 = 0.6;
const FAR_PRESSED: f32 = 2.0;

fn drop_shift(inside: f32, depth: f32, m: Matter) -> f32 {
    let u = clamp(1.0 - inside / depth, 0.0, 1.0);
    let far = depth * (FAR + FAR_BEYOND * beyond() + FAR_PRESSED * m.swell) * pow(u, TURN);
    // A drop shows what lies under it. Bent farther than it is thick, the light would bring what
    // stands beside it on the other side, and at rest that is a smudge along the edge. Glass 40
    // thick takes the picture from 31 away at its edge, and from 26 a little further in.
    let thick = 2.0 * m.half;
    return thick * (1.0 - exp(-far / thick));
}

// Depth of the bent rim. In a corner with a small radius the outline has a ridge along the
// diagonal, where the normal turns at once. A lens that reaches far past it would show a crease.
fn shoulder(m: Matter) -> f32 {
    let k = g.scale;
    let frosted = min(min(m.half * 0.62, 30.0 * k), m.round);
    let drop = min(m.half * 0.5, 8.0 * k + 0.18 * m.half) * (1.45 + 0.25 * beyond());
    let depth = mix(frosted, min(drop, max(1.35 * m.round, 10.0 * k)), liquid());
    return min(max(depth, 5.0 * k), 0.85 * m.half);
}

fn shift_at(inside: f32, m: Matter) -> f32 {
    let depth = shoulder(m);
    return mix(sideways(inside, depth), drop_shift(inside, depth, m), liquid()) * m.fx.y;
}

// How much colour there is behind a pixel of the shoulder, against the brightest it takes in, before
// light is split there, and from where on all of the split is seen. A surface that is tinted a
// little, as with a colour chosen for the window, lies below or near the first.
const HUED: vec2<f32> = vec2(0.02, 0.12);

// Strengthens colour. Cut off at the ends a sky blue would turn into a teal, so liquid glass, which
// shows the picture as it is, approaches the strongest colour of that hue and brightness instead.
fn strengthen(e: vec3<f32>, grey: f32, by: f32) -> vec3<f32> {
    let from = e - grey;
    let up = max(from.r, max(from.g, from.b));
    let down = -min(from.r, min(from.g, from.b));
    // How much more would reach an end.
    let room = max(min((1.0 - grey) / max(up, 1e-3), grey / max(down, 1e-3)) - 1.0, 0.0);
    let more = max(by - 1.0, 0.0);
    let gain = mix(by, 1.0 + more * room / max(more + room, 1e-3), liquid());
    return clamp(grey + from * gain, vec3(0.0), vec3(1.0));
}

// Moves brightness to `side`, away from the ink. Frosted glass moves every value by the same share.
// Liquid glass squeezes the more the nearer a colour is to the ink, and leaves what is far from it
// closer to what it is: a clear smoke in the picture's own colours. The strongest channel decides
// for all three, so hue and saturation stay, and none of them can come nearer to the ink than
// plain white does on dark glass, or black on light glass: `Look::extremes` holds for both.
const SQUEEZE: f32 = 0.6;

fn squeeze(e: vec3<f32>, side: f32, lift: f32) -> vec3<f32> {
    let l = min(lift, 0.99);
    // With all of this, what is farthest from the ink would not move at all.
    let q = SQUEEZE * liquid() * l / (1.0 - l);
    let away = abs(e - side);
    let most = max(away.r, max(away.g, away.b));
    return side + (e - side) * (1.0 - l) * (1.0 + q) / (1.0 + q * most);
}

// A yellow that only gets darker is an olive, which reads as dirt and not as yellow behind smoked
// glass. The darker it gets, the more it goes toward amber, by giving up green. On light glass
// nothing gets darker. What it takes away is light behind light ink, so contrast only grows.
const AMBER: f32 = 0.7;

fn amber(e: vec3<f32>, before: vec3<f32>, side: f32) -> vec3<f32> {
    let was = max(before.r, max(before.g, before.b));
    let lost = clamp(1.0 - max(e.r, max(e.g, e.b)) / max(was, 1e-3), 0.0, 1.0);
    let yellow = max(min(e.r, e.g) - e.b, 0.0);
    return e - vec3(0.0, AMBER * yellow * lost * (1.0 - side) * liquid(), 0.0);
}

fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

@fragment fn fs(in: Vertex) -> @location(0) vec4<f32> {
    let k = g.scale;
    let p = in.pos.xy + g.origin;
    let f = field(p);
    if (f.lead != in.piece || f.d > g.bleed) { discard; }
    let clip = clip_alpha_stops(p, g.clip, g.fade, g.stops);
    if (clip <= 0.0) { discard; }
    // Glass shows what is behind it, and where nothing is it is not to be seen, nor its shadow. A
    // window is opaque; the surface a page is painted on while it fades need not be.
    let there = look_up(sharp, p, 0.5).a;
    if (there <= 0.0) { discard; }
    let m = matter(p);
    let presence = m.fx.y;
    let cover = clamp(0.5 - f.d, 0.0, 1.0);
    let around = colour_of(look_up(ambient, p, g.ambient));
    let bright = clamp(dot(around, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0);

    // Shadow: a wide one from light above, and a narrow one of contact. The outline blurred by a
    // Gaussian is close to a logistic step across its distance. On a bright page a black film
    // shows more than on a dark one, so it is thinner there. A piece as large as a menu lies higher
    // than a bar: from 80 points to 136, where the middle begins to scatter too, its shadow falls
    // farther and gets softer. Material 3 gives a menu more elevation than what it opens from.
    var shade = 0.0;
    if (cover < 1.0) {
        let below = field(p - vec2(0.0, mix(5.0, 8.0, m.high) * k)).d;
        shade = mix(0.15, 0.20, m.high) / (1.0 + exp(below / (mix(4.6, 7.0, m.high) * k))) + 0.10 * exp(-max(f.d, 0.0) / (1.3 * k));
        shade *= m.cast * g.shadow * mix(1.7, 1.0, sqrt(bright)) * smoothstep(g.bleed, g.bleed * 0.6, f.d);
    }
    if (cover <= 0.0) { return vec4(0.0, 0.0, 0.0, shade * clip * there); }

    // The lens. Its depth follows the size of the piece.
    let inside = max(-f.d, 0.0);
    let depth = shoulder(m);
    // Not the name of the function: Metal refuses that.
    let fluid = liquid();
    let u = clamp(1.0 - inside / depth, 0.0, 1.0);
    let turn = smoothstep(0.0, 0.85, u);
    // Frosted glass is mostly frost at the rim: the lens stretches the picture there, and fine lines
    // would streak. Liquid glass squeezes it, and takes the mean over what a pixel covers instead.
    let softness = mix(m.more.z, 0.75 * (1.0 - fluid), turn * g.lens);
    var c = vec3(0.0);
    if (u <= 0.02 || g.lens <= 0.0) {
        c = colour_of(behind(p, softness));
    } else {
        let shift = shift_at(inside, m) * g.lens;
        // What this pixel covers of the picture, along the bend.
        let wide = abs(shift_at(inside + 0.5, m) - shift_at(max(inside - 0.5, 0.0), m)) * g.lens;
        // Red bends least.
        let fan = shift * mix(0.07, 0.10, fluid);
        var sum = vec3(0.0);
        var all = vec3(0.0);
        var most = 1e-3;
        var spread = 0.0;
        for (var i = 0; i < 9; i++) {
            let t = (f32(i) - 4.0) / 4.0;
            let w = vec3(max(0.0, 0.62 - t), 1.0 - 0.75 * abs(t), max(0.0, 0.62 + t));
            let s = behind(p - f.n * (shift + t * (fan + wide * 0.6)), softness);
            sum += s.rgb * w;
            all += s.a * w;
            let up = max(s.r, max(s.g, s.b));
            most = max(most, up);
            spread = max(spread, up - min(s.r, min(s.g, s.b)));
        }
        c = sum / max(all, vec3(1e-3));
        // Black words on white would come out orange and blue. What is behind it brings the colour:
        // where it has none, only the brightness of the split is kept.
        let hued = smoothstep(HUED.x, HUED.y, spread / most);
        c = mix(vec3(dot(c, vec3(0.2126, 0.7152, 0.0722))), c, hued);
    }

    // Dark glass on a bright page has its edge from the page. Light there would only blur it.
    let pale = dot(m.tone.rgb, vec3(0.2126, 0.7152, 0.0722));
    let drowned = bright * (1.0 - pale);

    // The material, on encoded values: strengthen colour, move brightness to the tone's side, lay
    // the tone over it. At the shoulder, where nothing is written, more of the picture shows.
    // Less where page and glass are opposites, or the edge would only look smudged.
    let against = max(drowned, (1.0 - bright) * pale);
    let brim = clamp(1.0 - inside / (depth * (1.0 - 0.3 * fluid - 0.1 * beyond())), 0.0, 1.0);
    let open = 1.0 - mix(0.34, 0.5, fluid) * brim * brim * g.lens * (1.0 - m.fx.w) * (1.0 - mix(0.6, 0.92, fluid) * against);
    // The pool under a symbol follows the outline, as the thickness of a lens does, and is even
    // before the diagonals of a rounded box begin, where the distance has a ridge. Glass with a pool
    // is thin, and on a page that is its opposite, with little to see, it would be a dull grey. There
    // it gets denser all over.
    let pool = m.pool * (smoothstep(0.0, 0.6, inside / m.half) + 2.4 * pow(against, 4.0));
    var e = encode(c);
    let grey = dot(e, vec3(0.2126, 0.7152, 0.0722));
    e = strengthen(e, grey, mix(1.0, m.chroma, presence));
    // Clear glass takes brightness from bright content only. `Look::extremes` has the same numbers.
    e *= 1.0 - 0.36 * m.fx.w * smoothstep(0.3, 1.0, grey);
    e = amber(squeeze(e, m.more.x, m.ink.a * open * presence), e, m.more.x);
    e = mix(e, m.tone.rgb, min(m.tone.a + pool, 1.0) * open * presence);

    // Light runs along the edge where it faces the light above and to the left, and once more
    // opposite, where it leaves the glass. A thin bright line, and a wider soft one under it. It
    // is light from around the piece: strong beside something bright, weak beside something dark.
    let facing = dot(unit(f.n), normalize(vec2(-0.55, -0.83)));
    // On dark glass the line goes out at the sides, or it would read as an outline.
    let floor_light = mix(0.16, mix(0.06, 0.24, pale), fluid);
    let lobe = floor_light + (1.0 - floor_light) * facing * facing * select(0.72, 1.0, facing > 0.0);
    let line = exp(-inside / (mix(0.9, 1.0, fluid) * k)) * mix(0.66, 1.25, fluid)
        + exp(-inside / (mix(4.0, mix(1.8, 3.0, pale), fluid) * k)) * mix(0.15, 0.30, fluid);
    var beside = around;
    if (inside < 14.0 * k) { beside = colour_of(look_up(frost, p + f.n * (inside + 6.0 * k), g.soft)); }
    let hue = encode(beside);
    let caught = mix(mix(0.55, 0.95, fluid), 1.3, clamp(dot(hue, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0));
    let tint = mix(vec3(1.0), hue / max(max(hue.r, hue.g), max(hue.b, 0.2)), 0.3);
    let light = line * lobe * caught * g.rim * m.more.y * presence * (1.0 - mix(0.75, 0.45, fluid) * drowned);
    // Just inside the line the shoulder turns away from the light. White glass has no room for a
    // brighter line, so there this shade is what the line stands out from.
    let under = exp(-inside / (6.0 * k)) - exp(-inside / (1.2 * k));
    e -= mix(0.03, 0.13, pale) * under * (0.35 + 0.65 * lobe) * caught * g.rim * presence * (1.0 - 0.6 * fluid);
    // A drop is a thick lens for the light as well. It enters on the side that faces it, where the
    // body lies in the shade of its own shoulder, and is gathered on the inside of the other. Both
    // end half way to the middle, before anything is written, and no deeper than the corners are
    // round: beyond that the outline faces another way at once, and the light would end in a crease.
    let dome = clamp(1.0 - inside / min(0.5 * m.half, max(m.round, 1.0)), 0.0, 1.0);
    let lit_side = facing * dome * fluid * presence * g.rim;
    let shade_in = max(lit_side, 0.0) * dome * mix(0.10, 0.12, pale);
    let gather = pow(max(-lit_side, 0.0), mix(3.0, 1.5, pale)) * mix(0.13, 0.45, pale) * (1.0 - 0.6 * drowned);
    e = max(e - shade_in, vec3(0.0));
    e = e + (vec3(1.0) - e) * gather;
    // On a page as bright as the glass no light can be seen. What draws a real drop there is the
    // thin dark line in which it bends the page away.
    let fine = exp(-pow((inside - 0.4 * k) / (0.7 * k), 2.0)) * bright * pale * fluid * g.rim * presence;
    e = e + (tint - e) * clamp(light * 1.25, 0.0, 1.0) * (1.0 - fine);
    e -= 0.10 * fine * (1.25 - 0.5 * facing);

    // Light glass has little room above it, and takes less.
    if (m.glow > 0.0005) {
        let lit = min(e + (vec3(1.0) - e * 0.85) * m.glow * (1.0 - 0.5 * m.fx.w), vec3(1.0));
        // Under light ink it goes as far as the ink can still be read. Luminance bends upward
        // between the two, so this share of the way is never too much.
        let weights = vec3(0.2126, 0.7152, 0.0722);
        let before = dot(decode(e), weights);
        let after = dot(decode(lit), weights);
        e = mix(e, lit, clamp((m.limit - before) / max(after - before, 1e-5), 0.0, 1.0));
    }
    if (g.border > 0.0) {
        e = mix(e, m.ink.rgb, clamp(g.border - inside + 0.5, 0.0, 1.0));
    }
    // Two draws of interleaved noise make a triangular dither of one step either way.
    e += (noise(in.pos.xy) + noise(in.pos.xy + 5.588238) - 1.0) / 255.0;
    e = clamp(e, vec3(0.0), vec3(1.0));
    let paint = select(decode(e), e, g.encoded > 0.5);
    let alpha = cover * smoothstep(0.0, 0.3, presence);
    return vec4(paint * alpha, alpha + (1.0 - alpha) * shade) * clip * there;
}
