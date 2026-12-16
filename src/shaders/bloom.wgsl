// Bloom por cadena de mips (Jimenez, "Next Generation Post Processing in CoD").
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VsOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

fn tap(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(src, samp, uv, 0.0).rgb;
}

// Reducción de 13 muestras.
@fragment
fn down(in: VsOut) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    let uv = in.uv;
    let a = tap(uv + px * vec2<f32>(-2.0, -2.0));
    let b = tap(uv + px * vec2<f32>(0.0, -2.0));
    let c = tap(uv + px * vec2<f32>(2.0, -2.0));
    let d = tap(uv + px * vec2<f32>(-2.0, 0.0));
    let e = tap(uv);
    let f = tap(uv + px * vec2<f32>(2.0, 0.0));
    let g = tap(uv + px * vec2<f32>(-2.0, 2.0));
    let h = tap(uv + px * vec2<f32>(0.0, 2.0));
    let i = tap(uv + px * vec2<f32>(2.0, 2.0));
    let j = tap(uv + px * vec2<f32>(-1.0, -1.0));
    let k = tap(uv + px * vec2<f32>(1.0, -1.0));
    let l = tap(uv + px * vec2<f32>(-1.0, 1.0));
    let m = tap(uv + px * vec2<f32>(1.0, 1.0));
    var col = e * 0.125 + (a + c + g + i) * 0.03125 + (b + d + f + h) * 0.0625 + (j + k + l + m) * 0.125;
    // Limita valores extremos para que un píxel suelto no parpadee.
    col = min(col, vec3<f32>(64.0));
    return vec4<f32>(col, 1.0);
}

// Ampliación con filtro de tienda 3x3; se suma al nivel destino.
@fragment
fn up(in: VsOut) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    let uv = in.uv;
    var col = tap(uv) * 4.0;
    col += (tap(uv + px * vec2<f32>(-1.0, 0.0)) + tap(uv + px * vec2<f32>(1.0, 0.0))
          + tap(uv + px * vec2<f32>(0.0, -1.0)) + tap(uv + px * vec2<f32>(0.0, 1.0))) * 2.0;
    col += tap(uv + px * vec2<f32>(-1.0, -1.0)) + tap(uv + px * vec2<f32>(1.0, -1.0))
         + tap(uv + px * vec2<f32>(-1.0, 1.0)) + tap(uv + px * vec2<f32>(1.0, 1.0));
    return vec4<f32>(col / 16.0, 1.0);
}
