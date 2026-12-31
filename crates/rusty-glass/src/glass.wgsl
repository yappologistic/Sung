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
    more: vec4<f32>,   // side the lift goes to, rim, softness; the last is not used
    page: vec4<f32>,   // share of the page seen in all its pixels, how far the colour runs into the
                       // next piece; the rest is not used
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
    copied: vec4<f32>,       // part of the window that was copied: two corners
    frosted: f32,            // size of the frost texture, as a share of the region
    every: f32,              // for `detail`: pixels from one place to the next,
    apart: f32,              // from one end of a pair to the other,
    cells: f32,              // and cells along the side of a texel, 0 where it was not made
    shapes: array<Shape, 16>,
}

@group(0) @binding(0) var<uniform> g: Group;
@group(0) @binding(1) var sharp: texture_2d<f32>;
@group(0) @binding(2) var frost: texture_2d<f32>;
@group(0) @binding(3) var ambient: texture_2d<f32>;
@group(0) @binding(4) var smp: sampler;
@group(0) @binding(5) var page: texture_2d<f32>;  // what is behind, as it was copied
@group(0) @binding(6) var details: texture_2d<f32>;  // how much of it is words, from `detail`

struct Vertex {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) piece: u32,
    @location(1) @interpolate(flat) busy: f32,  // the same for all pieces
}

@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) piece: u32) -> Vertex {
    let s = g.shapes[piece];
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let at = (s.rect.xy + corner * (s.rect.zw + g.bleed) - g.origin) / g.extent * 2.0 - 1.0;
    return Vertex(vec4(at.x, -at.y, 0.0, 1.0), piece, busy());
}

// How much of a colour is brightness.
const LUMA: vec3<f32> = vec3(0.2126, 0.7152, 0.0722);

fn encode(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(1.055 * pow(v, vec3(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(pow((v + 0.055) / 1.055, vec3(2.4)), v / 12.92, v <= vec3(0.04045));
}

// ---- What the group lies over ----

// Mean difference of a pair of places under which a page is plain, and from which on it is full of
// words.
const PLAIN: f32 = 0.01;
const BUSY: f32 = 0.09;
// Pairs along the side of a cell.
const PAIRS: u32 = 8u;

// One triangle over the whole target.
@vertex fn everywhere(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(p * 2.0 - 1.0, 0.0, 1.0);
}

// Encoded brightness of the page.
fn level_of(p: vec2<f32>) -> f32 {
    let at = clamp(p, g.copied.xy + 0.5, g.copied.zw - 0.5);
    let c = textureSampleLevel(page, smp, at / vec2<f32>(textureDimensions(page)), 0.0).rgb;
    return dot(select(encode(c), c, g.encoded > 0.5), LUMA);
}

// How much a place counts. What lies around a piece counts less and less as far as its shadow falls:
// with a hard edge every line of a text that scrolls in or out would be a jolt.
fn weight_of(p: vec2<f32>) -> f32 {
    var sum = 0.0;
    for (var i = 0u; i < min(u32(g.count), MAX); i++) {
        let s = g.shapes[i];
        let near = 1.0 - smoothstep(s.rect.zw, s.rect.zw + g.bleed, abs(p - s.rect.xy));
        sum += max(s.fx.y, 0.0) * near.x * near.y;
    }
    return sum;
}

// How much detail the page has around the pieces: the mean difference of a pair of places, one down
// and across from the other. They are looked at in cells of 8 by 8 pairs, and a texel stands for one
// cell, or for several of a large group. No pixel is left out, or a text that scrolls would beat with
// the places. The second number is the share of the pairs that lie on the page.
@fragment fn detail(@builtin(position) pos: vec4<f32>) -> @location(0) vec2<f32> {
    let side = f32(PAIRS) * g.every;
    let cells = u32(g.cells);
    var sum = vec2(0.0);
    for (var c = 0u; c < cells * cells; c++) {
        let cell = floor(pos.xy) * g.cells + vec2<f32>(f32(c % cells), f32(c / cells));
        let corner = g.region.xy + cell * side;
        let weight = weight_of(corner + 0.5 * side);
        if (weight <= 0.0) { continue; }
        for (var i = 0u; i < PAIRS * PAIRS; i++) {
            let p = corner + (vec2<f32>(f32(i % PAIRS), f32(i / PAIRS)) + 0.5) * g.every;
            if (any(p < g.copied.xy + 0.5) || any(p > g.copied.zw - 0.5)) { continue; }
            sum += weight * vec2(abs(level_of(p) - level_of(p + g.apart)), 1.0);
        }
    }
    return sum / (g.cells * g.cells * f32(PAIRS * PAIRS));
}

// Whether the pieces of a group lie over words and other fine detail, 0 to 1. One answer for the
// group, or its shadow would have a seam between two pieces. `busy` in cpu.rs is the same.
fn busy() -> f32 {
    if (g.cells <= 0.0) { return 0.0; }
    let texels = ceil(g.region.zw / (g.cells * f32(PAIRS) * g.every));
    var sum = vec2(0.0);
    // Read between four texels, it is their mean. Beyond the last there is nothing.
    for (var y = 1.0; y <= texels.y; y += 2.0) {
        for (var x = 1.0; x <= texels.x; x += 2.0) {
            sum += textureSampleLevel(details, smp, vec2(x, y) / vec2<f32>(textureDimensions(details)), 0.0).rg;
        }
    }
    return smoothstep(PLAIN, BUSY, sum.x / max(sum.y, 1e-5));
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

// The nearest piece, and its outline alone.
fn nearest(p: vec2<f32>) -> Field {
    let count = min(u32(g.count), MAX);
    var best = vec3(1e6, 0.0, 0.0);
    var lead = 0u;
    for (var i = 0u; i < count; i++) {
        let one = alone(p, i);
        if (one.x < best.x) { best = one; lead = i; }
    }
    return Field(best.x, best.yz, lead);
}

fn field(p: vec2<f32>) -> Field {
    return joined(p, nearest(p));
}

// Every pair is joined on its own. One pair that fills something is all there is to know. What
// several fill is added with the power 4, so that the outline has no ridge where one fill ends on a
// piece and the next begins. It is measured from the outline in which every pair is joined over
// half its reach already: measured from the nearest piece, a crease would stay where two are
// equally near. Pairs out of reach, or that cannot come below the nearest piece, are left out early.
fn joined(p: vec2<f32>, first: Field) -> Field {
    let count = min(u32(g.count), MAX);
    if (count < 2u) { return first; }
    var longest = 0.0;
    for (var i = 0u; i < count; i++) { longest = max(longest, g.shapes[i].fx.x); }
    if (longest < 0.5) { return first; }
    var from = first.d;
    var slope = first.n;
    // First over half the reach, then, if there are several, over all of it.
    for (var round = 0u; round < 2u; round++) {
        var sum = 0.0;
        var weight = 0.0;
        var turn = vec2(0.0);
        var found = 0u;
        var only = 0.0;
        for (var i = 0u; i < count; i++) {
            let a = alone(p, i);
            // This far from the nearest piece one neither joins it nor comes below it with another.
            // Those that are left are few, and only of them every pair is looked at.
            if (a.x >= first.d + longest) { continue; }
            for (var j = i + 1u; j < count; j++) {
                let reach = max(g.shapes[i].fx.x, g.shapes[j].fx.x);
                if (reach < 0.5) { continue; }
                let b = alone(p, j);
                // The deepest fill is a third of the reach.
                if (abs(a.x - b.x) >= reach || min(a.x, b.x) - reach / 3.0 >= first.d) { continue; }
                let swap = b.x < a.x;
                let pair = join(p, select(i, j, swap), select(j, i, swap),
                    select(a, b, swap), select(b, a, swap), reach, first.d);
                let whole = first.d - pair.whole;
                if (whole <= 0.0) { continue; }
                found += 1u;
                only = pair.whole;
                let fill = max(from - select(pair.eased, pair.whole, round == 1u), 0.0);
                sum += fill * fill * fill * fill;
                let cube = whole * whole * whole;
                weight += cube;
                turn += cube * (pair.slope - first.n);
            }
        }
        if (found == 0u) { return first; }
        // The mean of what the pairs say, where the exact gradient of the sum would add them up:
        // along an edge that three pieces share it would lean to one side, and then at once to the
        // other.
        slope = first.n + turn / max(weight, 1e-12);
        if (found == 1u) { return Field(only, slope, first.lead); }
        from -= sqrt(sqrt(sum));
    }
    return Field(from, slope, first.lead);
}

struct Pair {
    eased: f32,              // distance, joined over half the reach
    whole: f32,              // and over all of it
    slope: vec2<f32>,        // about the gradient of that
}

// The line with the normal v that has both pieces on one side, if it is farther away than `best`.
fn farther(best: vec3<f32>, p: vec2<f32>, a: u32, b: u32, v: vec2<f32>) -> vec3<f32> {
    let d = dot(p, v) - max(reach_along(a, v), reach_along(b, v));
    return select(best, vec3(d, v), d > best.x);
}

// Joins piece `ia`, which is the nearer one, with `ib`.
//
// A joined outline is never nearer than the fill alone, and never nearer than any line with both
// pieces on one side. Where one of those that cost little is no less than `least` already, all that
// is said is that the pair fills nothing. In a crowd that is nearly every pair.
fn join(p: vec2<f32>, ia: u32, ib: u32, da: vec3<f32>, db: vec3<f32>, reach: f32, least: f32) -> Pair {
    let nothing = Pair(da.x, da.x, da.yz);
    let near = 1.0 - (db.x - da.x) / reach;
    let filled = da.x - near * sqrt(near) * reach / 3.0;
    if (filled >= least) { return nothing; }
    let a = g.shapes[ia].rect;
    let b = g.shapes[ib].rect;
    // The sides of the box around both.
    let low = p - min(a.xy - a.zw, b.xy - b.zw);
    let high = p - max(a.xy + a.zw, b.xy + b.zw);
    var hull = vec3(high.x, 1.0, 0.0);
    if (-low.x > hull.x) { hull = vec3(-low.x, -1.0, 0.0); }
    if (high.y > hull.x) { hull = vec3(high.y, 0.0, 1.0); }
    if (-low.y > hull.x) { hull = vec3(-low.y, 0.0, -1.0); }
    if (hull.x >= least) { return nothing; }
    // A direction to look for the hull in.
    let across = unit(mix(da.yz, db.yz, 0.5 * sqrt(near)));
    hull = farther(hull, p, ia, ib, da.yz);
    hull = farther(hull, p, ia, ib, db.yz);
    hull = farther(hull, p, ia, ib, across);
    if (hull.x >= least) { return nothing; }
    // The convex hull of the pair holds the fill back. Its distance is the largest over all lines
    // that have both on one side. On a flat side `across` does not say which corners the common
    // tangent touches, so the corners mirrored on either axis are tried as well.
    let wide = across * vec2(-1.0, 1.0);
    let tall = across * vec2(1.0, -1.0);
    hull = farther(hull, p, ia, ib, tangent(corner_of(ia, across), corner_of(ib, across), across));
    hull = farther(hull, p, ia, ib, tangent(corner_of(ia, wide), corner_of(ib, wide), wide));
    hull = farther(hull, p, ia, ib, tangent(corner_of(ia, tall), corner_of(ib, tall), tall));
    // Close to the gradient of the filled field. The exact one goes with the root of `near`: it
    // turns so fast where the fill begins that the lens would fold the picture there.
    let slope = mix(da.yz, db.yz, 0.5 * near);
    let half = max(1.0 - (db.x - da.x) / (EASED * reach), 0.0);
    let eased = da.x - half * sqrt(half) * EASED * reach / 3.0;
    // Where fill and hull take over from each other the lens turns over a few points.
    let ease = 4.0 * g.scale;
    return Pair(
        min(max(eased, hull.x), da.x),
        min(max(filled, hull.x), da.x),
        mix(slope, hull.yz, smoothstep(-ease, ease, hull.x - filled)),
    );
}

// Share of the reach over which pairs are joined before the fills of several are added up.
const EASED: f32 = 0.5;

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

// The same for how softly pieces go over into each other: as far as one drop lets the next one come.
const BESIDE: f32 = 24.0;

// Share of the shadow over a plain page and over one full of words. Apple's glass "increases the
// opacity of its shadow when it is over text" and lowers it over a solid light page
// (<https://developer.apple.com/videos/play/wwdc2025/219/>, 11:32). Frosted glass has no dark edge to
// set it off from a page as bright as it is, and keeps more of its shadow.
const CALM: f32 = 0.45;
const CALM_FROST: f32 = 0.9;
const DEEP: f32 = 1.7;

struct Matter {
    tone: vec4<f32>,
    ink: vec4<f32>,
    fx: vec4<f32>,
    more: vec4<f32>,
    chroma: f32,
    half: f32,
    round: f32,
    glow: f32,
    limit: f32,
    swell: f32,              // 1 under a full press
    cast: f32,               // how strong a shadow falls here, of the pieces about as near
    high: f32,               // and how high the piece lies that casts it
    fine: f32,               // share of the page seen in all its pixels
}

// Pieces are painted back to front. Where two of them join, one goes over into the other along a
// ramp that is centred between them, or on the outline of the upper one where they overlap. It is
// as wide as the colour of a piece on its way runs, and at rest it is a hard edge. It follows all
// that is about as near as the rival is: a drop that only begins to come lies under one that is on
// its way, and the edge of both may not change with the one that happens to be nearer.
fn matter(p: vec2<f32>) -> Matter {
    let count = min(u32(g.count), MAX);
    var one = 1e6;
    var two = 1e6;
    var lead = 0u;
    for (var i = 0u; i < count; i++) {
        let d = alone(p, i).x;
        if (d < one) { two = one; one = d; lead = i; }
        else if (d < two) { two = d; }
    }
    // How far colour runs beside the nearest piece, and beside all others. What covers this place counts
    // as near, however deep it is in another piece: one that has only begun to come lies deepest in the
    // button, and would hide the one that is on its way.
    var by_lead = 0.0;
    var by_rest = 0.0;
    for (var i = 0u; i < count; i++) {
        let run = g.shapes[i].page.y;
        if (run <= 0.0) { continue; }
        let d = alone(p, i).x;
        by_rest = max(by_rest, run * (1.0 - smoothstep(0.0, BESIDE * g.scale, d - max(one, 0.0))));
        if (i != lead) {
            by_lead = max(by_lead, run * (1.0 - smoothstep(0.0, BESIDE * g.scale, d - max(two, 0.0))));
        }
    }
    var m = Matter(vec4(0.0), vec4(0.0), vec4(0.0), vec4(0.0), 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0);
    for (var i = 0u; i < count; i++) {
        let s = g.shapes[i];
        let d = alone(p, i).x;
        let ramp = max(max(s.page.y, select(by_rest, by_lead, i == lead)), 0.75) * 0.5;
        // The larger of the rival's distance and 0, without the corner where they are equal.
        let other = select(one, two, i == lead);
        let ahead = d - 0.5 * (other + sqrt(other * other + ramp * ramp));
        let from = (p - s.touch.xy) / (GLOW_RADIUS * g.scale);
        // Light under a press goes on into the pieces beside it, as far as it reaches.
        m.glow = max(m.glow, s.fx.z * exp(-dot(from, from)));
        let half = min(s.rect.z, s.rect.w);
        // Not of the nearest alone: a drop that is only coming would take away the shadow of the
        // button it hangs on.
        let near = clamp(1.0 - (d - one) / (NEAR * g.scale), 0.0, 1.0);
        m.cast = max(m.cast, near * s.fx.y);
        m.high = max(m.high, near * smoothstep(40.0, 68.0, half / g.scale));
        // Past the ramp a piece adds nothing of its own, and most of a crowd lies there.
        if (i > 0u && ahead >= ramp) { continue; }
        // The lowest lies under all others. With one piece there is no rival.
        let w = select(1.0 - smoothstep(-ramp, ramp, ahead), 1.0, i == 0u);
        m.tone = mix(m.tone, s.tone, w);
        m.ink = mix(m.ink, s.ink, w);
        m.fx = mix(m.fx, s.fx, w);
        m.more = mix(m.more, s.more, w);
        m.chroma = mix(m.chroma, s.touch.w, w);
        m.half = mix(m.half, half, w);
        let round = min(min(s.radii.x, s.radii.y), min(s.radii.z, s.radii.w));
        m.round = mix(m.round, min(round, half), w);
        m.limit = mix(m.limit, s.touch.z, w);
        m.fine = mix(m.fine, s.page.x, w);
        m.swell = mix(m.swell, s.fx.z / 0.16, w);
    }
    return m;
}

// Near the edge of the window, or of what cuts the group off, the lens looks past what was copied of
// the page. There it sees the page in a mirror. The last row drawn on and on would be a smear.
fn mirrored(p: vec2<f32>) -> vec2<f32> {
    let lo = g.copied.xy;
    let hi = g.copied.zw;
    return max(hi - abs(hi - lo - abs(p - lo)), lo);
}

fn look_up(tex: texture_2d<f32>, p: vec2<f32>, share: f32) -> vec4<f32> {
    let texel = clamp((mirrored(p) - g.region.xy) * share, vec2(0.5), g.region.zw * share - 0.5);
    return textureSampleLevel(tex, smp, texel / vec2<f32>(textureDimensions(tex)), 0.0);
}

// The page in all its pixels. The other textures have half of them at most.
fn exactly(p: vec2<f32>) -> vec4<f32> {
    let at = clamp(mirrored(p), g.copied.xy + 0.5, g.copied.zw - 0.5);
    let s = textureSampleLevel(page, smp, at / vec2<f32>(textureDimensions(page)), 0.0);
    return vec4(select(s.rgb, decode(colour_of(s)) * s.a, g.encoded > 0.5), s.a);
}

// The colour of what is there, however little of it.
fn colour_of(s: vec4<f32>) -> vec3<f32> {
    return s.rgb / max(s.a, 1e-3);
}

// The page at a place where `half` is what it looks like in half of its pixels, with `fine` of all.
fn clearer(half: vec4<f32>, p: vec2<f32>, fine: f32) -> vec4<f32> {
    if (fine <= 0.001) { return half; }
    return mix(half, exactly(p), fine);
}

// Light, and for each colour how much of anything was there.
struct Light {
    rgb: vec3<f32>,
    a: vec3<f32>,
}

// The mean of the page along the way from `far` before `p` to `far` behind it, or of its frost. Read
// at `steps` places to each side of the middle. `apart` of it is red before and blue behind.
fn swept(p: vec2<f32>, far: vec2<f32>, apart: f32, steps: i32, fine: f32, frosted: bool) -> Light {
    // With few places the outermost would count for too much, so they lie nearer: the picture is as
    // wide with any number of them.
    let spread = select(select(select(1.0, 0.98, steps == 3), 0.952, steps == 2), 0.896, steps == 1);
    var sum = vec3(0.0);
    var all = vec3(0.0);
    var weight = vec3(0.0);
    for (var i = -steps; i <= steps; i++) {
        let t = f32(i) / f32(max(steps, 1));
        let even = 1.0 - 0.75 * abs(t);
        let w = mix(vec3(even), vec3(max(0.0, 0.62 - t), even, max(0.0, 0.62 + t)), apart);
        let at = p - far * t * spread;
        var s = vec4(0.0);
        if (frosted) {
            s = look_up(frost, at, g.frosted);
        } else {
            s = clearer(look_up(sharp, at, 0.5), at, fine);
        }
        sum += s.rgb * w;
        all += s.a * w;
        weight += w;
    }
    return Light(sum / weight, all / weight);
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

// The same for liquid glass: a slab whose edge is a quarter of a circle, as light sees it from above.
// The shift grows without bound of slope toward the outline, where the picture is squeezed and the
// other way round, and is nothing at `depth`. Shape, depth and reach are measured in Apple's own
// film of its glass (<https://developer.apple.com/videos/play/wwdc2025/219/>, from 15:16 on). Pressed,
// it is thicker in the middle.
const FAR: f32 = 2.4;
const FAR_BEYOND: f32 = 0.6;
const FAR_PRESSED: f32 = 1.0;

fn drop_shift(inside: f32, depth: f32, m: Matter) -> f32 {
    let u = clamp(1.0 - inside / depth, 0.0, 1.0);
    return depth * (FAR + FAR_BEYOND * beyond() + FAR_PRESSED * m.swell) * (1.0 - sqrt(1.0 - u * u));
}

// Depth of the bent rim: a quarter of the height of a bar, and of a panel four times as high 1.7
// times that. In a corner with a small radius the outline has a ridge along the diagonal, where the
// normal turns at once. A lens that reaches far past it would show a crease.
fn shoulder(m: Matter) -> f32 {
    let k = g.scale;
    let frosted = min(min(m.half * 0.62, 30.0 * k), m.round);
    let drop = min(m.half * 0.5, 9.4 * k + 0.108 * m.half) * (1.0 + 0.25 * beyond());
    let depth = mix(frosted, min(drop, max(1.35 * m.round, 10.0 * k)), liquid());
    return min(max(depth, 5.0 * k), 0.85 * m.half);
}

fn shift_at(inside: f32, m: Matter) -> f32 {
    let depth = shoulder(m);
    return mix(sideways(inside, depth), drop_shift(inside, depth, m), liquid()) * m.fx.y;
}

// From a pixel to the one behind the glass that it shows.
fn pull(f: Field, m: Matter) -> vec2<f32> {
    return -f.n * shift_at(max(-f.d, 0.0), m);
}

// The page as a pixel of the glass shows it: soft, and bent toward the rim. `here` is what lies right
// behind.
fn through(p: vec2<f32>, here: vec4<f32>, f: Field, m: Matter) -> vec3<f32> {
    let inside = max(-f.d, 0.0);
    let u = clamp(1.0 - inside / shoulder(m), 0.0, 1.0);
    let bent = u > 0.02 && g.lens > 0.0;
    let turn = smoothstep(0.0, 0.85, u);
    // Frosted glass is mostly frost at the rim: the lens stretches the picture there, and fine lines
    // would streak. Liquid glass squeezes it, and takes the mean over what a pixel covers instead.
    let softness = mix(m.more.z, mix(0.75, m.more.z, liquid()), turn * g.lens);
    // Where the lens squeezes the page, half of its pixels are enough.
    let fine = m.fine * (1.0 - turn);
    if (!bent) {
        let clear = clearer(here, p, fine);
        if (softness <= 0.001) { return colour_of(clear); }
        return colour_of(mix(clear, look_up(frost, p, g.frosted), softness));
    }
    let shift = shift_at(inside, m) * g.lens;
    // What this pixel covers of the picture, along the bend.
    let wide = abs(shift_at(inside + 0.5, m) - shift_at(max(inside - 0.5, 0.0), m)) * g.lens;
    // Red bends least. In Apple's glass that shows on clear pieces only, and there faintly.
    let fan = shift * mix(0.07, 0.05 * m.fx.w, liquid());
    // Only what the colours are apart may part them. What a pixel covers it covers in each.
    let far = fan + wide * 0.6;
    let apart = fan / max(far, 1e-4);
    let from = p - f.n * shift;
    // A read for every pixel that is covered is as good as any more, and of the frost, which has no
    // detail, three are. In the outermost row, where a pixel covers the most, nine have to do.
    var light = Light(vec3(0.0), vec3(0.0));
    if (softness < 0.999) {
        light = swept(from, f.n * far, apart, clamp(i32(ceil(far - 0.25)), 0, 4), fine, false);
    }
    if (softness > 0.001) {
        let soft = swept(from, f.n * far, apart, clamp(i32(ceil(far - 1.0)), 0, 1), 0.0, true);
        light = Light(mix(light.rgb, soft.rgb, softness), mix(light.a, soft.a, softness));
    }
    return light.rgb / max(light.a, vec3(1e-3));
}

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

// Moves brightness to `side`, away from the ink. Light glass and frosted glass move every value by
// the same share, and that is the line on which Apple's light glass lies. Its dark glass dims a
// bright page more than a dark one, so there liquid glass squeezes the more the nearer a colour is
// to the ink, and has a little grey of its own over black. One share for all three
// channels keeps hue and saturation. It follows from how bright the eye takes the colour to be, so a
// strong red is dimmed less than white and still comes no nearer to the ink than white does:
// `Look::extremes` holds for every colour.
const SQUEEZE: f32 = 1.7;
const SMOKE: f32 = 0.12;

// `clear` glass has dimmed a white page before this, and has no grey of its own.
fn squeeze(e: vec3<f32>, side: f32, lift: f32, clear: f32) -> vec3<f32> {
    let l = min(lift, 0.99);
    // With all of this, what is farthest from the ink would not move at all.
    let q = SQUEEZE * (1.0 - side) * liquid() * l / (1.0 - l);
    let away = e - side;
    let most = min(sqrt(dot(away * away, LUMA)) / (1.0 - 0.36 * clear), 1.0);
    let smoke = 4.0 * SMOKE * l * (1.0 - l) * (1.0 - side) * (1.0 - clear) * (1.0 - most);
    return side + (e - side) * (1.0 - l) * (1.0 + q) / (1.0 + q * most) + smoke;
}

// A yellow that only gets darker is an olive, which reads as dirt and not as yellow behind smoked
// glass. The darker it gets, the more it goes toward amber, by giving up green. On light glass
// nothing gets darker. What it takes away is light behind light ink, so contrast only grows.
const AMBER: f32 = 0.35;

fn amber(e: vec3<f32>, before: vec3<f32>, side: f32) -> vec3<f32> {
    let was = max(before.r, max(before.g, before.b));
    let lost = clamp(1.0 - max(e.r, max(e.g, e.b)) / max(was, 1e-3), 0.0, 1.0);
    let yellow = max(min(e.r, e.g) - e.b, 0.0);
    return e - vec3(0.0, AMBER * yellow * lost * (1.0 - side) * liquid(), 0.0);
}

// How far an outline with this gradient faces the light, -1 to 1. Between two pieces that part it is
// level and faces nowhere: there the direction goes through nothing on its way to the opposite one,
// or the light would end in a line.
fn toward_light(n: vec2<f32>) -> f32 {
    return dot(n / max(length(n), 0.5), normalize(vec2(-0.2, -0.98)));
}

// What lies around a pixel, and how the glass there stands to it.
struct Air {
    colour: vec3<f32>,
    bright: f32,             // luminance of it
    pale: f32,               // about the luminance of the tone
    drowned: f32,            // how much of its light the rim loses to the page
}

fn air_of(colour: vec3<f32>, m: Matter) -> Air {
    let bright = clamp(dot(colour, LUMA), 0.0, 1.0);
    let pale = dot(m.tone.rgb, LUMA);
    // Dark glass on a bright page has its edge from the page. Light there would only blur it.
    return Air(colour, bright, pale, smoothstep(0.2, 0.8, bright) * (1.0 - pale));
}

// How much light the group takes from the page beside it: a wide shadow from light above, and a narrow
// one of contact. The outline blurred by a Gaussian is close to a logistic step across its distance. On
// a bright page a black film shows more than on a dark one, so it is thinner there. A piece as large as
// a menu lies higher than a bar: from 80 points to 136, where the middle begins to scatter too, its
// shadow falls farther and gets softer. Material 3 gives a menu more elevation than what it opens from.
fn shadow(p: vec2<f32>, f: Field, m: Matter, air: Air, crowd: f32) -> f32 {
    let k = g.scale;
    let below = field(p - vec2(0.0, mix(5.0, 8.0, m.high) * k)).d;
    var shade = mix(0.10, 0.16, m.high) / (1.0 + exp(below / (mix(4.6, 7.0, m.high) * k))) + 0.05 * exp(-max(f.d, 0.0) / (1.3 * k));
    shade *= mix(mix(CALM_FROST, CALM, liquid()), DEEP, crowd);
    // The dark edge: strongest at the sides, where no light runs along the rim. Dark glass on a
    // bright page needs none: there it would only make the piece wider than it is high.
    let far = max(f.d, 0.0) / (0.6 * k);
    shade += 0.26 * liquid() * f.n.x * f.n.x * exp(-far * far) * (1.0 - 0.8 * air.drowned);
    return shade * m.cast * g.shadow * mix(1.7, 1.0, sqrt(air.bright)) * smoothstep(g.bleed, g.bleed * 0.6, f.d);
}

// The material over what is seen through it, on encoded values: strengthen colour, move brightness to
// the tone's side, lay the tone over it. At the shoulder, where nothing is written, more of the picture
// shows. Less where page and glass are opposites, or the edge would only look smudged.
fn tinted(seen: vec3<f32>, inside: f32, m: Matter, air: Air) -> vec3<f32> {
    let fluid = liquid();
    let depth = shoulder(m);
    var e = seen;
    let against = max(air.drowned, (1.0 - air.bright) * air.pale);
    let brim = clamp(1.0 - inside / (depth * (1.0 - 0.3 * fluid - 0.1 * beyond())), 0.0, 1.0);
    let open = 1.0 - mix(0.34, 0.5, fluid) * brim * brim * g.lens * (1.0 - m.fx.w) * (1.0 - mix(0.6, 0.92, fluid) * against);
    let grey = dot(e, LUMA);
    e = strengthen(e, grey, mix(1.0, m.chroma, m.fx.y));
    // Clear glass takes brightness from bright content only. `Look::extremes` has the same numbers.
    e *= 1.0 - 0.36 * m.fx.w * smoothstep(0.3, 1.0, grey);
    e = amber(squeeze(e, m.more.x, m.ink.a * open * m.fx.y, m.fx.w), e, m.more.x);
    e = mix(e, m.tone.rgb, m.tone.a * open * m.fx.y);
    return e;
}

// Light runs along the edge where it faces the light above and to the left, and once more
// opposite, where it leaves the glass. A thin bright line, and a wider soft one under it. It
// is light from around the piece: strong beside something bright, weak beside something dark.
fn lit(seen: vec3<f32>, p: vec2<f32>, inside: f32, n: vec2<f32>, m: Matter, air: Air) -> vec3<f32> {
    let k = g.scale;
    let fluid = liquid();
    var e = seen;
    let facing = toward_light(n);
    // On dark glass the line goes out at the sides, or it would read as an outline.
    let turned = 1.0 - facing * facing;
    let floor_light = mix(0.3, 0.1, air.pale);
    let lobe = floor_light + (1.0 - floor_light) * (1.0 - turned * turned) * select(0.82, 1.0, facing > 0.0);
    let line = exp(-inside / (mix(0.9, 1.0, fluid) * k)) * mix(0.66, mix(0.5, 1.25, air.pale), fluid)
        + exp(-inside / (mix(4.0, mix(1.8, 3.0, air.pale), fluid) * k)) * mix(0.15, 0.30, fluid);
    var beside = air.colour;
    if (inside < 14.0 * k) { beside = colour_of(look_up(frost, p + n * (inside + 6.0 * k), g.frosted)); }
    let hue = encode(beside);
    let caught = mix(mix(0.55, 0.95, fluid), 1.3, clamp(dot(hue, LUMA), 0.0, 1.0));
    // It has some of the colour of what is beside the glass, and of the glass it runs through. Next to
    // black there is less of it, and it is no grey.
    let strongest = max(hue.r, max(hue.g, hue.b));
    let some = min(strongest / 0.2, 1.0);
    let own = mix(vec3(1.0), (e + 0.02) / (max(e.r, max(e.g, e.b)) + 0.02), 0.5);
    let tint = own * mix(vec3(1.0), hue / max(strongest, 1e-3), 0.3 * some);
    let light = line * lobe * caught * g.rim * m.more.y * m.fx.y * mix(0.7, 1.0, some) * (1.0 - mix(0.75, 0.95, fluid) * air.drowned);
    // Just inside the line the shoulder turns away from the light. White glass has no room for a
    // brighter line, so there this shade is what the line stands out from. It goes no deeper than the
    // corners are round, or they would have a crease along their diagonal, like a picture frame.
    let under = exp(-inside / (clamp(m.round / k, 1.3, 6.0) * k)) - exp(-inside / (1.2 * k));
    e -= mix(0.03, 0.13, air.pale) * under * (0.35 + 0.65 * lobe) * caught * g.rim * m.fx.y * (1.0 - 0.6 * fluid);
    // A drop is a thick lens for the light as well. It enters on the side that faces it, where the
    // body lies in the shade of its own shoulder, and is gathered on the inside of the other. Both
    // end half way to the middle, before anything is written, and no deeper than the corners are
    // round: beyond that the outline faces another way at once, and the light would end in a crease.
    let dome = clamp(1.0 - inside / min(0.5 * m.half, max(m.round, 1.0)), 0.0, 1.0);
    let lit_side = facing * dome * fluid * m.fx.y * g.rim;
    let shade_in = max(lit_side, 0.0) * dome * mix(0.10, 0.05, air.pale);
    let gather = pow(max(-lit_side, 0.0), mix(3.0, 1.5, air.pale)) * mix(0.13, 0.45, air.pale) * (1.0 - 0.95 * air.drowned);
    e = max(e - shade_in, vec3(0.0));
    e = e + (own - e) * gather;
    // On a page as bright as the glass no light can be seen. What draws a real drop there is the
    // thin dark line in which it bends the page away.
    let hairline = exp(-pow((inside - mix(0.4, 0.3, fluid) * k) / (mix(0.7, 0.5, fluid) * k), 2.0)) * air.bright * air.pale * mix(0.6, 1.0, fluid) * g.rim * m.fx.y;
    e = e + (tint - e) * clamp(light * 1.25, 0.0, 1.0) * (1.0 - hairline);
    e -= 0.07 * hairline * (1.25 - 0.5 * facing);
    return e;
}

// Light under a press. Light glass has little room above it, and takes less.
fn pressed(e: vec3<f32>, m: Matter) -> vec3<f32> {
    let more = min(e + (vec3(1.0) - e * 0.85) * m.glow * (1.0 - 0.5 * m.fx.w), vec3(1.0));
    // Under light ink it goes as far as the ink can still be read. Luminance bends upward
    // between the two, so this share of the way is never too much.
    let before = dot(decode(e), LUMA);
    let after = dot(decode(more), LUMA);
    return mix(e, more, clamp((m.limit - before) / max(after - before, 1e-5), 0.0, 1.0));
}

fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2(0.06711056, 0.00583715))));
}

@fragment fn fs(in: Vertex) -> @location(0) vec4<f32> {
    let p = in.pos.xy + g.origin;
    // Boxes overlap, and most of what they share belongs to another. That is known before the joins.
    let near = nearest(p);
    if (near.lead != in.piece) { discard; }
    let f = joined(p, near);
    if (f.d > g.bleed) { discard; }
    let clip = clip_alpha_stops(p, g.clip, g.fade, g.stops);
    if (clip <= 0.0) { discard; }
    // Glass shows what is behind it, and where nothing is it is not to be seen, nor its shadow. A
    // window is opaque; the surface a page is painted on while it fades need not be.
    let here = look_up(sharp, p, 0.5);
    let there = here.a;
    if (there <= 0.0) { discard; }
    let m = matter(p);
    let cover = clamp(0.5 - f.d, 0.0, 1.0);
    let air = air_of(colour_of(look_up(ambient, p, g.ambient)), m);

    var shade = 0.0;
    if (cover < 1.0) { shade = shadow(p, f, m, air, in.busy); }
    // Two draws of interleaved noise make a triangular dither of one step either way.
    let grain = (noise(in.pos.xy) + noise(in.pos.xy + 5.588238) - 1.0) / 255.0;
    if (cover <= 0.0) {
        // So faint a shadow over so wide a way would end in rings, each one step darker. A step of the
        // page is a larger one of the shadow where the page is dark.
        let level = max(sqrt(air.bright), 0.1);
        shade += grain * min(shade * 255.0, 1.0 / level);
        return vec4(0.0, 0.0, 0.0, shade * clip * there);
    }

    let inside = max(-f.d, 0.0);
    var e = encode(through(p, here, f, m));
    e = tinted(e, inside, m, air);
    e = lit(e, p, inside, f.n, m, air);
    if (m.glow > 0.0005) { e = pressed(e, m); }
    if (g.border > 0.0) {
        e = mix(e, m.ink.rgb, clamp(g.border - inside + 0.5, 0.0, 1.0));
    }
    e += grain;
    e = clamp(e, vec3(0.0), vec3(1.0));
    let paint = select(decode(e), e, g.encoded > 0.5);
    let alpha = cover * smoothstep(0.0, 0.3, m.fx.y);
    return vec4(paint * alpha, alpha + (1.0 - alpha) * shade) * clip * there;
}
