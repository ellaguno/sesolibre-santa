// Animales con textura: malla con textura, normales en el espacio del modelo y tiras de
// pelo recortadas por su opacidad.
@group(2) @binding(0) var coat_tex: texture_2d<f32>;
@group(2) @binding(1) var normal_tex: texture_2d<f32>; // a = brillo
@group(2) @binding(2) var hair_tex: texture_2d<f32>;
@group(2) @binding(3) var coat_samp: sampler;

// Igual que `CUT` en herd.rs.
const CUT: f32 = 0.42;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) mx: vec3<f32>,
    @location(4) my: vec3<f32>,
    @location(5) mz: vec3<f32>,
    @location(6) @interpolate(flat) tint: f32,
    @location(7) @interpolate(flat) bounce: f32,
};

@vertex
fn vs(@builtin(instance_index) body: u32, @location(0) pos: vec3<f32>, @location(1) normal: vec4<f32>,
      @location(2) bones: vec4<u32>, @location(3) weights: vec4<f32>, @location(4) uv: vec2<f32>) -> VsOut {
    let base = body * BONES;
    let m = U.bones[base + bones.x] * weights.x + U.bones[base + bones.y] * weights.y
          + U.bones[base + bones.z] * weights.z + U.bones[base + bones.w] * weights.w;
    var o: VsOut;
    o.rel = (m * vec4<f32>(pos, 1.0)).xyz;
    o.pos = G.view_proj * vec4<f32>(o.rel, 1.0);
    o.normal = (m * vec4<f32>(normal.xyz, 0.0)).xyz;
    o.uv = uv;
    o.mx = m[0].xyz;
    o.my = m[1].xyz;
    o.mz = m[2].xyz;
    o.tint = U.info[body].y;
    o.bounce = U.info[body].w;
    return o;
}

@fragment
fn fs_body(in: VsOut) -> @location(0) vec4<f32> {
    let albedo = textureSample(coat_tex, coat_samp, in.uv).rgb * in.tint;
    let t = textureSample(normal_tex, coat_samp, in.uv);
    // La textura viene con X al frente y Z arriba; aquí el frente es -Z.
    let q = t.xyz * 2.0 - 1.0;
    let n = normalize(in.mx * -q.y + in.my * q.z + in.mz * -q.x);
    let v = normalize(-in.rel);
    let lit = team_light(in.rel, n, v, 0.45);
    let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    let shine = lit.spec + sample_sky(reflect(-v, n)) * fres * 1.5;
    return vec4<f32>(albedo * (lit.light + snow_bounce(in.rel, n, in.bounce)) + shine * t.a * t.a, 1.0);
}

@fragment
fn fs_hair(in: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(hair_tex, coat_samp, in.uv);
    if (t.a < CUT) { discard; }
    let n = normalize(in.normal);
    let v = normalize(-in.rel);
    let lit = team_light(in.rel, n, v, 1.0);
    // Contraluz de luna en el borde, como en el pelaje de los renos.
    let l = G.moon_dir.xyz;
    let rim = pow(1.0 - abs(dot(n, v)), 3.0) * max(dot(l, -v) * 0.5 + 0.5, 0.0);
    let col = t.rgb * in.tint * (lit.light + snow_bounce(in.rel, n, in.bounce)) + ship_light(in.rel.y + G.cam_pos.y) * rim * 0.08 * (t.rgb + 0.08);
    return vec4<f32>(col, 1.0);
}
