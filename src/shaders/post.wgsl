@group(1) @binding(0) var hdr_tex: texture_2d<f32>;
@group(1) @binding(1) var bloom_tex: texture_2d<f32>;
@group(1) @binding(2) var clamp_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = fullscreen(i);
    var o: VsOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

// Curva ACES ajustada (Narkowicz).
fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

const BLOOM_LEVELS: f32 = 6.0;
const BLOOM_MIX: f32 = 0.07;

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let hdr = textureSampleLevel(hdr_tex, clamp_samp, in.uv, 0.0).rgb;
    let bloom = textureSampleLevel(bloom_tex, clamp_samp, in.uv, 0.0).rgb / BLOOM_LEVELS;
    var col = aces(mix(hdr, bloom, BLOOM_MIX) * G.moon_dir.w);
    col *= G.world.w;
    // Tramado mínimo para evitar bandas en los degradados oscuros del cielo.
    let n = hash21(in.pos.xy + fract(G.cam_pos.w) * 61.0) - 0.5;
    col += n / 255.0;
    return vec4<f32>(col, 1.0);
}
