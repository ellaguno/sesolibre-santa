
// Lo que rodea a cada elfo: sombra de contacto, sombra de luna y vaho.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) @interpolate(flat) alpha: f32,
    @location(4) @interpolate(flat) seed: f32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec3<f32>, @location(1) look: vec4<f32>, @location(2) cloth: vec4<f32>) -> VsOut {
    let e = read_elf(pos, look, cloth);
    let c = corner(vi % 6u);
    let q = c * 2.0 - 1.0;
    var o: VsOut;
    o.kind = vi / 6u;
    o.seed = e.phase;
    if (o.kind == 0u) {
        o.rel = e.feet + vec3<f32>(q.x * 0.30 * e.tall, 0.025, q.y * 0.30 * e.tall);
        o.uv = q;
        o.alpha = 0.75;
    } else if (o.kind == 1u) {
        // La silueta que ve la luna, tendida sobre la nieve.
        let l = G.moon_dir.xyz;
        let to = normalize(l.xz + vec2<f32>(1e-4, 0.0));
        let v = view_from(e, to);
        let right = vec2<f32>(to.y, -to.x);
        let p = vec2<f32>(c.x - 0.5, c.y);
        let reach = min(length(l.xz) / max(l.y, 0.05), 5.0);
        let g = right * p.x * CELL_W * e.tall - to * (FEET - p.y) * CELL_H * e.tall * reach;
        o.rel = e.feet + vec3<f32>(g.x, 0.02, g.y);
        o.uv = strip_uv(select(v.a, v.b, v.mix > 0.5), e.who, p);
        let world = e.feet + G.cam_pos.xyz;
        let moon = moon_light(world.y).g * max(l.y, 0.0) / PI;
        let rest = sample_sky(vec3<f32>(0.0, 1.0, 0.0)).g + village_light(world, vec3<f32>(0.0, 1.0, 0.0)).g;
        o.alpha = moon / (moon + rest + 1e-5) * smoothstep(0.03, 0.15, l.y);
    } else {
        let t = G.cam_pos.w * 0.27 + e.phase * 7.0;
        let age = fract(t);
        let f = vec3<f32>(cos(e.face), 0.0, sin(e.face));
        let at = e.feet + vec3<f32>(0.0, e.tall * select(0.845, 0.765, e.who == 2.0) + age * 0.12, 0.0) + f * (0.13 + age * 0.30);
        let d = normalize(at);
        let rx = normalize(cross(d, vec3<f32>(0.0, 1.0, 0.0)));
        let r = 0.04 + 0.15 * sqrt(age);
        o.rel = at + (rx * q.x + cross(rx, d) * q.y) * r;
        o.uv = q;
        o.alpha = step(G.world.y, 1.5) * smoothstep(0.0, 0.08, age) * pow(1.0 - age, 2.0) * 0.30 * (1.0 - smoothstep(25.0, 45.0, length(at)));
        o.seed = e.phase + floor(t) * 0.37;
    }
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(strip, strip_samp, in.uv);
    if (in.kind == 1u) { return vec4<f32>(0.0, 0.0, 0.0, tex.a * in.alpha); }
    let r2 = dot(in.uv, in.uv);
    if (in.kind == 0u) {
        let s = max(1.0 - r2, 0.0);
        return vec4<f32>(0.0, 0.0, 0.0, s * s * in.alpha);
    }
    let wisp = textureSampleLevel(noise_tex, rep_samp, in.uv * 0.12 + in.seed, 0.0).r;
    let a = in.alpha * smoothstep(1.0, 0.1, r2 + (wisp - 0.5) * 0.9);
    let world = in.rel + G.cam_pos.xyz;
    let light = moon_light(world.y) * 0.16 + sample_sky(vec3<f32>(0.0, 1.0, 0.0)) * 1.6 + village_light(world, vec3<f32>(0.0, 1.0, 0.0)) * 0.7;
    return vec4<f32>(light * a, a);
}
