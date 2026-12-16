// Compone las nubes (media resolución) sobre la escena HDR:
// destino = destino * transmitancia + luz dispersada.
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

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // Filtro de 5 muestras: suaviza el grano del muestreo con jitter.
    let px = 1.0 / vec2<f32>(textureDimensions(src));
    var c = textureSampleLevel(src, samp, in.uv, 0.0) * 0.4;
    c += textureSampleLevel(src, samp, in.uv + vec2<f32>(1.2, 0.4) * px, 0.0) * 0.15;
    c += textureSampleLevel(src, samp, in.uv + vec2<f32>(-0.4, 1.2) * px, 0.0) * 0.15;
    c += textureSampleLevel(src, samp, in.uv + vec2<f32>(-1.2, -0.4) * px, 0.0) * 0.15;
    c += textureSampleLevel(src, samp, in.uv + vec2<f32>(0.4, -1.2) * px, 0.0) * 0.15;
    return c;
}
