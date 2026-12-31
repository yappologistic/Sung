// Dual filter blur, after Marius Bjorge, "Bandwidth-Efficient Rendering", SIGGRAPH 2015:
// five taps on the way down to half size, eight on the way up. All positions are in texels of the
// texture read, because the textures are larger than the part in use.

struct Step {
    // Added to the source position. Only the first step down needs it: it reads the window.
    offset: vec2<f32>,
    // How much of `src` against `base`. 1 except on the deepest step up.
    share: f32,
    // 1 where `src` holds encoded sRGB. The textures of the glass hold linear light.
    encoded: f32,
    // Texel centres that may be read. What lies outside is stale or belongs to no one.
    lo: vec2<f32>,
    hi: vec2<f32>,
}

@group(0) @binding(0) var<uniform> pass_: Step;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var base: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(p * 2.0 - 1.0, 0.0, 1.0);
}

// Premultiplied, with the alpha of what is behind: on the surface of a page that fades there may be
// nothing in places.
fn tap(at: vec2<f32>) -> vec4<f32> {
    let p = clamp(at, pass_.lo, pass_.hi) / vec2<f32>(textureDimensions(src));
    let s = textureSampleLevel(src, smp, p, 0.0);
    if (pass_.encoded < 0.5) { return s; }
    // The window multiplied the encoded colour by the alpha. Light is what the colour itself stands for.
    let c = s.rgb / max(s.a, 1e-3);
    return vec4(select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045)) * s.a, s.a);
}

@fragment fn down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pos.xy * 2.0 + pass_.offset;
    let around = tap(p + vec2(-1.0, -1.0)) + tap(p + vec2(1.0, -1.0))
        + tap(p + vec2(-1.0, 1.0)) + tap(p + vec2(1.0, 1.0));
    return (tap(p) * 4.0 + around) / 8.0;
}

@fragment fn up(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pos.xy * 0.5;
    let far = tap(p + vec2(-1.0, 0.0)) + tap(p + vec2(1.0, 0.0))
        + tap(p + vec2(0.0, -1.0)) + tap(p + vec2(0.0, 1.0));
    let near = tap(p + vec2(-0.5, -0.5)) + tap(p + vec2(0.5, -0.5))
        + tap(p + vec2(-0.5, 0.5)) + tap(p + vec2(0.5, 0.5));
    let soft = (far + near * 2.0) / 12.0;
    // Every step but the deepest: `base` is as large as the target, and would be read for nothing.
    if (pass_.share >= 1.0) { return soft; }
    let sharp = textureLoad(base, vec2<i32>(pos.xy), 0);
    return mix(sharp, soft, pass_.share);
}
