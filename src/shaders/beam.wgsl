// Haz de los faros: una mancha de luz alargada sobre la calzada.
@group(1) @binding(0) var<uniform> T: TileU;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) power: f32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) at: vec3<f32>, @location(1) dir: vec4<f32>) -> VsOut {
    let uv = vec2<f32>(f32(vi & 1u), f32(vi >> 1u));
    let side = normalize(cross(dir.xyz, vec3<f32>(0.0, 1.0, 0.0)));
    let reach = 26.0;
    let rel = T.offset.xyz + at + dir.xyz * uv.y * reach + side * (uv.x - 0.5) * (2.5 + uv.y * 9.0);
    var o: VsOut;
    o.pos = G.view_proj * vec4<f32>(curve(rel), 1.0);
    o.uv = uv;
    o.power = dir.w * exp(-length(rel) / 9000.0);
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let across = 1.0 - smoothstep(0.0, 0.5, abs(in.uv.x - 0.5));
    let reach = smoothstep(0.0, 0.06, in.uv.y) * pow(1.0 - in.uv.y, 1.7);
    return vec4<f32>(vec3<f32>(1.0, 0.93, 0.8) * 0.11 * across * across * reach * in.power, 1.0);
}
