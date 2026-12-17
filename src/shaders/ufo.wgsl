// Platillos voladores: casco pulido, cúpula encendida, luces que giran y, de
// vez en cuando, un haz hacia el suelo.
struct Ship {
    @location(3) at: vec4<f32>,     // xyz relativo a la cámara, w radio (m)
    @location(4) tilt: vec4<f32>,   // xz inclinación, y brillo 0..1, w semilla
    @location(5) glow: vec4<f32>,   // rgb color, w largo del haz (m)
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) local: vec3<f32>,
    @location(3) @interpolate(flat) glow: vec4<f32>,
    @location(4) @interpolate(flat) seed: vec2<f32>,
    @location(5) @interpolate(flat) kind: f32,
};

fn lean(p: vec3<f32>, tilt: vec2<f32>) -> vec3<f32> {
    let up = normalize(vec3<f32>(tilt.x, 1.0, tilt.y));
    let x = normalize(cross(up, vec3<f32>(0.0, 0.0, 1.0)));
    return x * p.x + up * p.y + cross(x, up) * p.z;
}

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) kind: f32, s: Ship) -> VsOut {
    var o: VsOut;
    o.local = pos;
    o.rel = s.at.xyz + lean(pos, s.tilt.xz) * s.at.w;
    o.normal = lean(normal, s.tilt.xz);
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    o.glow = s.glow;
    o.seed = vec2<f32>(s.tilt.w, s.tilt.y);
    o.kind = kind;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let v = normalize(in.rel);
    let n = normalize(in.normal);
    let t = G.cam_pos.w;
    let a = atan2(in.local.z, in.local.x) / (2.0 * PI);
    let r = length(in.local.xz);
    let world_y = in.rel.y + G.cam_pos.y;
    let moon = moon_light(world_y);
    let refl = reflect(v, n);
    let fres = 0.35 + 0.65 * pow(1.0 - max(dot(n, -v), 0.0), 4.0);
    // Planchas del casco.
    let seam = min(abs(fract(a * 24.0) - 0.5) / 24.0 * 6.28 * r, abs(fract(r * 7.0) - 0.5) / 7.0);
    let plate = 0.55 + 0.45 * smoothstep(0.0, 0.012, seam);
    let metal = vec3<f32>(0.42, 0.45, 0.50) * plate;
    var col = metal * (moon * max(dot(n, G.moon_dir.xyz), 0.0) / PI + sample_sky(normalize(n + vec3<f32>(0.0, 0.8, 0.0))))
        + metal * (sample_sky(refl) * 1.4 + moon * pow(max(dot(refl, G.moon_dir.xyz), 0.0), 50.0) * 0.8) * fres;
    if (in.kind > 1.5) {
        // Panza: anillos de luz que laten hacia fuera.
        let wave = 0.5 + 0.5 * sin(r * 22.0 - t * 5.0 + in.seed.x * 20.0);
        let ring = exp(-pow((r - 0.30) / 0.07, 2.0)) + 1.6 * exp(-r * r * 60.0);
        col += in.glow.rgb * in.seed.y * (ring * (1.3 + wave) + 0.10 * wave * (1.0 - r));
    } else if (in.kind > 0.5) {
        // Cúpula de vidrio con alguien dentro.
        let face = max(dot(n, -v), 0.0);
        let pilot = smoothstep(0.10, 0.07, length(in.local - vec3<f32>(0.0, 0.26, 0.0)) * 0.35);
        col = in.glow.rgb * in.seed.y * (0.30 + 0.75 * face * face) * (1.0 - 0.6 * pilot) + sample_sky(refl) * fres + moon * pow(max(dot(refl, G.moon_dir.xyz), 0.0), 80.0);
    } else {
        // Luces del borde, dando vueltas.
        let k = a * 14.0;
        let id = floor(k);
        let q = vec2<f32>((fract(k) - 0.5) / 14.0 * 6.28 * r, r - 0.90);
        let lamp = smoothstep(0.055, 0.030, length(q));
        let chase = 0.25 + 0.75 * pow(0.5 + 0.5 * cos((id / 14.0 - t * 0.35) * 4.0 * PI + in.seed.x * 9.0), 3.0);
        let alt = abs(id) % 2.0;
        let tint = mix(in.glow.rgb, vec3<f32>(1.0, 0.75, 0.35), alt * 0.8);
        col = mix(col, tint * 4.5 * chase * in.seed.y, lamp);
        // Lo que esas luces dejan sobre el metal.
        col += metal * in.glow.rgb * 0.5 * in.seed.y * smoothstep(0.6, 1.0, r);
    }
    return vec4<f32>(aerial(col, in.rel), 1.0);
}

// Resplandor alrededor, para que se vean de lejos, y el haz.
struct SoftOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec3<f32>,
    @location(2) @interpolate(flat) beam: f32,
};

@vertex
fn vs_soft(@builtin(vertex_index) vi: u32, s: Ship) -> SoftOut {
    let k = vi % 6u;
    let c = vec2<f32>(select(0.0, 1.0, k == 1u || k == 2u || k == 4u), select(0.0, 1.0, k == 2u || k == 4u || k == 5u));
    let d = length(s.at.xyz);
    let dir = s.at.xyz / d;
    var o: SoftOut;
    o.beam = f32(vi / 6u);
    o.uv = c * 2.0 - 1.0;
    let right = normalize(cross(dir, vec3<f32>(0.0, 1.0, 0.0)));
    if (vi < 6u) {
        // Nunca menos de unos píxeles; lo que sobra de tamaño se paga en brillo.
        let px = s.at.w / d * G.wind.w;
        let size = max(px * 3.2, 5.0);
        o.pos = G.view_proj * vec4<f32>(curve(s.at.xyz), 1.0);
        o.pos = vec4<f32>(o.pos.xy + o.uv * size / G.resolution.xy * 2.0 * o.pos.w, o.pos.zw);
        let pulse = 0.75 + 0.25 * sin(G.cam_pos.w * 3.0 + s.tilt.w * 30.0);
        o.color = s.glow.rgb * s.tilt.y * mix(2.6, 0.22, smoothstep(2.0, 14.0, px)) * pulse * exp(-d / 12000.0);
    } else {
        let low = c.y;
        let rel = s.at.xyz - vec3<f32>(0.0, 1.0, 0.0) * (0.12 * s.at.w + low * s.glow.w) + right * o.uv.x * s.at.w * (0.32 + low * 1.1);
        o.pos = G.view_proj * vec4<f32>(curve(rel), 1.0);
        o.uv.y = low;
        o.color = s.glow.rgb * s.tilt.y * step(1.0, s.glow.w) * 0.30;
    }
    return o;
}

@fragment
fn fs_soft(in: SoftOut) -> @location(0) vec4<f32> {
    if (in.beam > 0.5) {
        let across = max(1.0 - in.uv.x * in.uv.x, 0.0);
        let bands = 0.8 + 0.2 * sin(in.uv.y * 60.0 + G.cam_pos.w * 6.0);
        return vec4<f32>(in.color * across * across * bands * (1.0 - 0.75 * in.uv.y), 1.0);
    }
    let r2 = dot(in.uv, in.uv);
    return vec4<f32>(in.color * max(exp(-r2 * 5.0) - 0.007, 0.0), 1.0);
}
