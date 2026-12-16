// Humo de chimenea: bocanadas que suben, se abren y se las lleva el viento.
@group(1) @binding(0) var<uniform> T: TileU;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) height: f32,
    @location(3) seed: f32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec3<f32>, @location(1) misc: vec4<f32>) -> VsOut {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    let age = fract(G.cam_pos.w * 0.085 + misc.x);
    let scale = 0.6 + misc.y;
    let wind = vec3<f32>(0.92, 0.0, 0.4);
    var rel = T.offset.xyz + pos;
    rel += vec3<f32>(0.0, 1.0, 0.0) * (age * 11.0 - age * age * 3.0) * scale
         + wind * (age * age * 9.0 + age * 1.5)
         + vec3<f32>(sin(age * 9.0 + misc.z * 40.0), 0.0, cos(age * 7.0 + misc.z * 23.0)) * 0.35 * age;
    let d = length(rel);
    let radius = (0.3 + 2.7 * age) * scale;
    var o: VsOut;
    o.pos = G.view_proj * vec4<f32>(curve(rel), 1.0);
    let px = radius * G.wind.w / d;
    o.pos = vec4<f32>(o.pos.xy + corner * px / G.resolution.xy * 2.0 * o.pos.w, o.pos.zw);
    o.uv = corner;
    o.alpha = smoothstep(0.0, 0.07, age) * pow(1.0 - age, 1.4) * 0.8 * (1.0 - smoothstep(2200.0, 3200.0, d)) * step(0.6, px);
    o.height = rel.y + G.cam_pos.y;
    o.seed = misc.z + floor(G.cam_pos.w * 0.085 + misc.x);
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    let wisp = textureSampleLevel(noise_tex, rep_samp, in.uv * 0.21 + in.seed * 0.37, 0.0).r;
    let a = in.alpha * smoothstep(1.0, 0.15, r2 + (wisp - 0.5) * 0.7);
    let light = moon_light(in.height) * 0.2 + sample_sky(vec3<f32>(0.0, 1.0, 0.0)) * 2.4 + vec3<f32>(1.0, 0.62, 0.3) * 0.012;
    return vec4<f32>(vec3<f32>(0.62) * light * a, a);
}
