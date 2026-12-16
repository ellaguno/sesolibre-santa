// LUT de cielo (Hillaire): u = acimut, v = elevación respecto al horizonte
// geométrico con más resolución cerca de él. Se recalcula cada cuadro.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = fullscreen(i);
    var o: VsOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

// Resplandor propio de la atmósfera (airglow) y luz estelar integrada: el
// cielo nunca es negro, ni con la luna bajo el horizonte.
const NIGHT_FLOOR: vec3<f32> = vec3<f32>(0.0011, 0.0015, 0.0024);

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let az = in.uv.x * 2.0 * PI;
    let c = in.uv.y * 2.0 - 1.0;
    let r = cam_radius();
    let elev = sign(c) * c * c * PI * 0.5 - acos(R_GROUND / r);
    let rd = vec3<f32>(cos(elev) * cos(az), sin(elev), cos(elev) * sin(az));
    let ro = vec3<f32>(0.0, r, 0.0);
    let l = G.moon_dir.xyz;

    let t_ground = ray_sphere(ro, rd, R_GROUND, false);
    let tmax = select(ray_sphere(ro, rd, R_TOP, true), t_ground, t_ground > 0.0);

    let cos_t = dot(rd, l);
    let ph_r = 3.0 / (16.0 * PI) * (1.0 + cos_t * cos_t);
    const g: f32 = 0.8;
    let ph_m = 3.0 / (8.0 * PI) * ((1.0 - g * g) * (1.0 + cos_t * cos_t))
        / ((2.0 + g * g) * pow(1.0 + g * g - 2.0 * g * cos_t, 1.5));

    const N: i32 = 32;
    var lum = vec3<f32>(0.0);
    var trans = vec3<f32>(1.0);
    var t_prev = 0.0;
    for (var i = 0; i < N; i++) {
        // Muestras más densas cerca de la cámara.
        let f = (f32(i) + 1.0) / f32(N);
        let t_next = tmax * f * f;
        let dt = t_next - t_prev;
        let p = ro + rd * (t_prev + dt * 0.5);
        t_prev = t_next;
        let rp = length(p);
        let up = p / rp;
        let m = medium(rp - R_GROUND);
        let mu_l = dot(up, l);
        let t_l = transmittance(rp, mu_l);
        let lit = select(1.0, 0.0, ray_sphere(p, l, R_GROUND, false) > 0.0);
        // Dispersión múltiple aproximada como término isótropo.
        let ms = t_l * smoothstep(-0.25, 0.3, mu_l) * (0.35 / (4.0 * PI));
        let s = (m.scat_r * ph_r + vec3<f32>(m.scat_m * ph_m)) * t_l * lit + (m.scat_r + vec3<f32>(m.scat_m)) * ms;
        let step_t = exp(-m.ext * dt);
        lum += trans * (s - s * step_t) / max(m.ext, vec3<f32>(1e-7));
        trans *= step_t;
    }
    let moon_up = smoothstep(-0.12, 0.02, l.y);
    return vec4<f32>(lum * MOON_E * moon_up + NIGHT_FLOOR, 1.0);
}
