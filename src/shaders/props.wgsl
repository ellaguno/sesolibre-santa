// Cajas orientadas: coches en marcha y regalos en caída.
@group(1) @binding(0) var<uniform> T: TileU;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) at: vec3<f32>,
      @location(3) half: vec3<f32>, @location(4) quat: vec4<f32>, @location(5) color: vec4<f32>) -> VsOut {
    var o: VsOut;
    o.rel = T.offset.xyz + at + rotate(quat, pos * half);
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    o.normal = rotate(quat, normal);
    o.color = color;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(in.rel);
    let albedo = in.color.rgb * in.color.rgb;
    let h = in.rel.y + G.cam_pos.y;
    let moon = moon_light(h);
    let ndl = max(dot(n, G.moon_dir.xyz), 0.0);
    // Algo de luz cálida de la calle, que es donde suelen estar.
    let street = vec3<f32>(1.0, 0.62, 0.3) * 0.5 * (0.5 + 0.5 * n.y);
    let ambient = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * (0.6 + 0.4 * n.y);
    let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, -v), 0.0), 5.0);
    let spec = (sample_sky(reflect(v, n)) * fres + moon * pow(max(dot(reflect(v, n), G.moon_dir.xyz), 0.0), 60.0)) * in.color.a;
    let col = albedo * ((moon * ndl + street) / PI + ambient) + spec;
    return vec4<f32>(aerial(col, in.rel), 1.0);
}
