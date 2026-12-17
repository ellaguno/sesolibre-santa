// Carátulas, agujas y letras del tablero: calcas con alfa premultiplicado
// sobre el metal. Cada una trae su propia luz de fondo.
struct Team {
    bones: array<mat4x4<f32>, 250>,
    info: array<vec4<f32>, 10>,
    lights: array<vec4<f32>, 3>,
    flow: vec4<f32>,
};
@group(1) @binding(0) var<uniform> U: Team;
@group(2) @binding(0) var atlas: texture_2d<f32>;
@group(2) @binding(1) var atlas_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tint: vec4<f32>,
    @location(4) mat: vec2<f32>, // emisión, brillo
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>,
      @location(3) tint: vec4<f32>, @location(4) mat: vec2<f32>) -> VsOut {
    let m = U.bones[200];
    var o: VsOut;
    o.rel = (m * vec4<f32>(pos, 1.0)).xyz;
    o.pos = G.view_proj * vec4<f32>(o.rel, 1.0);
    o.normal = (m * vec4<f32>(normal, 0.0)).xyz;
    o.uv = uv;
    o.tint = tint;
    o.mat = mat;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(atlas, atlas_samp, in.uv) * in.tint.a;
    let base = t.rgb * in.tint.rgb;
    let n = normalize(in.normal);
    let v = normalize(-in.rel);
    let moon = ship_light(in.rel.y + G.cam_pos.y);
    var light = moon * max(dot(n, G.moon_dir.xyz), 0.0) / PI + sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * 1.5;
    var spec = moon * pow(max(dot(n, normalize(G.moon_dir.xyz + v)), 0.0), 120.0);
    for (var i = 0; i < 3; i++) {
        let to = U.lights[i].xyz - in.rel;
        let d2 = dot(to, to);
        let ld = to / sqrt(d2);
        light += vec3<f32>(1.0, 0.52, 0.2) * U.lights[i].w / (d2 + 0.15) * max(dot(n, ld), 0.0) / PI;
    }
    let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    spec += sample_sky(reflect(-v, n)) * fres;
    return vec4<f32>(base * (light + in.mat.x) + spec * in.mat.y * t.a, t.a);
}
