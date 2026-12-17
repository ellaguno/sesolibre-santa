// Letrero: rectángulos de color y letras del atlas, sobre la imagen final.
@group(0) @binding(0) var letters: texture_2d<f32>;
@group(0) @binding(1) var letters_samp: sampler;
@group(0) @binding(2) var pictures: texture_2d<f32>; // color ya multiplicado por su alfa

struct V {
    @builtin(position) pos: vec4f,
    @location(0) color: vec4f,
    @location(1) uv: vec2f,
}

@vertex
fn vs(@location(0) pos: vec2f, @location(1) color: vec4f, @location(2) uv: vec2f) -> V {
    return V(vec4f(pos, 0.0, 1.0), color, uv);
}

@fragment
fn fs(v: V) -> @location(0) vec4f {
    let cover = textureSampleBias(letters, letters_samp, v.uv, -0.4).r;
    let p = textureSampleBias(pictures, letters_samp, v.uv - vec2f(2.0, 0.0), -0.4);
    if (v.uv.x >= 2.0) { return vec4f(p.rgb / max(p.a, 1e-3), p.a); }
    return vec4f(v.color.rgb, v.color.a * select(cover, 1.0, v.uv.x < 0.0));
}
