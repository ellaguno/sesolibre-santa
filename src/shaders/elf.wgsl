
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) uva: vec2<f32>,
    @location(2) uvb: vec2<f32>,
    @location(3) p: vec2<f32>,
    @location(4) @interpolate(flat) blend: f32,
    @location(5) @interpolate(flat) right: vec2<f32>,
    @location(6) @interpolate(flat) cloth: vec3<f32>,
    @location(7) @interpolate(flat) who: f32,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec3<f32>, @location(1) look: vec4<f32>, @location(2) cloth: vec4<f32>) -> VsOut {
    let e = read_elf(pos, look, cloth);
    let to = normalize(-e.feet.xz);
    let v = view_from(e, to);
    let right = vec2<f32>(to.y, -to.x);
    let c = corner(vi);
    let p = vec2<f32>(c.x - 0.5, c.y);
    let up = (FEET - p.y) * CELL_H;
    // Cambia el peso de un pie al otro, y respira.
    let t = G.cam_pos.w + e.phase * 40.0;
    let sway = (sin(t * 0.83) * 0.016 + sin(t * 0.37 + 2.0) * 0.020) * max(up, 0.0) * (1.0 + e.glide * 2.5);
    // En la Luna, de vez en cuando, un brinco de contento.
    let hop = fract(t * 0.052);
    let leap = step(1.5, G.world.y) * max(hop * 16.0 * (1.0 - hop * 8.0), 0.0) * 0.55;
    let breath = 1.0 + 0.005 * sin(t * 1.7) * max(up, 0.0);
    let side = (p.x * CELL_W + sway) * e.tall;
    var o: VsOut;
    o.rel = e.feet + vec3<f32>(right.x * side, up * e.tall * breath + leap, right.y * side);
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    o.uva = strip_uv(v.a, e.who, p);
    o.uvb = strip_uv(v.b, e.who, p);
    o.p = p;
    o.blend = v.mix;
    o.right = right;
    o.who = e.who;
    o.cloth = cloth.rgb * cloth.rgb;
    return o;
}

fn shade(in: VsOut) -> vec4<f32> {
    let t = mix(textureSample(strip, strip_samp, in.uva), textureSample(strip, strip_samp, in.uvb), in.blend);
    if (t.a < 0.01) { return vec4<f32>(0.0); }
    var albedo = t.rgb / t.a;
    // El paño es lo único tan rojo: se tiñe conservando su trama. El tercer
    // elfo lleva el abrigo verde y el pantalón rojo, que se queda como está.
    let red = vec2<f32>(1.0 - smoothstep(0.13, 0.24, albedo.g / max(albedo.r, 1e-4)), albedo.r / 0.127);
    let green = vec2<f32>(1.0 - smoothstep(0.62, 0.85, albedo.r / max(albedo.g, 1e-4)), albedo.g / 0.055);
    let wool = select(red, green, in.who == 2.0);
    albedo = mix(albedo, in.cloth * wool.y, wool.x * (1.0 - step(2.5, in.who)));

    // Volumen aproximado: un cilindro de cara a quien mira.
    let to = vec2<f32>(-in.right.y, in.right.x);
    let k = clamp(in.p.x * 3.0, -0.95, 0.95);
    let flat_n = in.right * k + to * sqrt(1.0 - k * k);
    let n = normalize(vec3<f32>(flat_n.x, 0.25, flat_n.y));
    let world = in.rel + G.cam_pos.xyz;
    let moon = moon_light(world.y) * max(dot(n, G.moon_dir.xyz), 0.0);
    let ambient = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * (0.6 + 0.4 * n.y);
    // Faroles y árbol: el árbol, en el centro de la plaza, marca el lado.
    let plaza = normalize(vec2<f32>(-58.0, 0.0) - world.xz + 0.001);
    let airless = G.world.y > 1.5;
    let lit = village_light(world, vec3<f32>(0.0, 1.0, 0.0)) * (1.3 + 1.2 * max(dot(n.xz, plaza), 0.0))
        + vec3<f32>(1.0, 0.66, 0.36) * 0.075;
    let warm = select(lit, vec3<f32>(0.10, 0.75, 0.28), airless);
    // La nieve devuelve luz desde abajo, y los pies quedan en penumbra.
    let low = mix(0.72, 1.0, smoothstep(0.0, 0.35, FEET - in.p.y));
    let bounce = (moon_light(world.y) * max(G.moon_dir.y, 0.0) * 0.45 / PI + warm * 0.15);
    let col = albedo * (moon / PI + ambient + warm + bounce) * low;
    return vec4<f32>(aerial(col, in.rel), t.a);
}

@fragment
fn fs_solid(in: VsOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    if (c.a < 0.6) { discard; }
    return vec4<f32>(c.rgb, 1.0);
}

@fragment
fn fs_fringe(in: VsOut) -> @location(0) vec4<f32> {
    let c = shade(in);
    return vec4<f32>(c.rgb * c.a, c.a);
}
