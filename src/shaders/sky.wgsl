@group(1) @binding(0) var moon_tex: texture_2d<f32>;
@group(1) @binding(1) var moon_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = fullscreen(i) * 2.0 - 1.0;
    var o: VsOut;
    o.pos = vec4<f32>(p, 0.0, 1.0); // z = 0 es el infinito con Z invertida
    o.ndc = p;
    return o;
}

fn vnoise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash31(i), hash31(i + vec3<f32>(1.0, 0.0, 0.0)), u.x),
            mix(hash31(i + vec3<f32>(0.0, 1.0, 0.0)), hash31(i + vec3<f32>(1.0, 1.0, 0.0)), u.x), u.y),
        mix(mix(hash31(i + vec3<f32>(0.0, 0.0, 1.0)), hash31(i + vec3<f32>(1.0, 0.0, 1.0)), u.x),
            mix(hash31(i + vec3<f32>(0.0, 1.0, 1.0)), hash31(i + vec3<f32>(1.0, 1.0, 1.0)), u.x), u.y),
        u.z);
}

fn fbm(p_in: vec3<f32>) -> f32 {
    var p = p_in;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < 5; i++) {
        s += a * vnoise(p);
        p = p * 2.03 + vec3<f32>(17.1, 3.7, 9.2);
        a *= 0.5;
    }
    return s;
}

// Polo y centro galácticos en coordenadas ecuatoriales J2000.
const GAL_POLE: vec3<f32> = vec3<f32>(-0.86767, -0.19808, 0.45598);
const GAL_CENTER: vec3<f32> = vec3<f32>(-0.05487, -0.87344, -0.48384);

// Vía Láctea procedural, colocada en su plano real.
fn milky_way(e: vec3<f32>) -> vec3<f32> {
    let b = asin(clamp(dot(e, GAL_POLE), -1.0, 1.0));
    let third = cross(GAL_POLE, GAL_CENTER);
    let l = atan2(dot(e, third), dot(e, GAL_CENTER));
    let band = exp(-pow(b / 0.17, 2.0)) * (0.45 + 0.55 * exp(-pow(l / 1.3, 2.0)));
    let bulge = exp(-(b * b * 9.0 + l * l) / 0.07);
    let clouds = fbm(e * 7.0);
    let dust = smoothstep(0.38, 0.62, fbm(e * 13.0 + 31.0)) * exp(-pow(b / 0.07, 2.0));
    let dens = (band * (0.35 + 1.3 * clouds * clouds) + bulge * 1.4) * (1.0 - 0.75 * dust);
    return mix(vec3<f32>(0.62, 0.72, 1.0), vec3<f32>(1.0, 0.86, 0.66), clamp(bulge * 2.0, 0.0, 1.0)) * dens * 0.05;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let dir = view_dir(in.ndc);
    var col = sample_sky(dir);

    // Extinción atmosférica de lo que está fuera de la atmósfera.
    let r = cam_radius();
    let horizon = smoothstep(-acos(R_GROUND / r) - 0.01, -acos(R_GROUND / r) + 0.01, asin(clamp(dir.y, -1.0, 1.0)));
    let ext = transmittance(r, dir.y) * horizon;

    let m3 = mat3x3<f32>(G.equ_to_world[0].xyz, G.equ_to_world[1].xyz, G.equ_to_world[2].xyz);
    col += milky_way(dir * m3) * ext;

    // Luna: esfera texturizada con el mapa real, iluminada por el sol (fase).
    let md = G.moon_dir.xyz;
    let rad = G.sun_dir.w;
    let pole = m3 * vec3<f32>(0.0, 0.0, 1.0);
    let east = normalize(cross(pole, md));
    let north = cross(md, east);
    let off = dir - md * dot(dir, md);
    let px = dot(off, east) / rad;
    let py = dot(off, north) / rad;
    let rr = px * px + py * py;
    let pz = sqrt(max(1.0 - rr, 0.0));
    // El este lunar apunta al oeste del cielo.
    let lon = atan2(-px, pz);
    let lat = asin(clamp(py, -1.0, 1.0));
    let uv = vec2<f32>(0.5 + lon / (2.0 * PI), 0.5 - lat / PI);
    let albedo = textureSampleLevel(moon_tex, moon_samp, uv, log2(max(512.0 / (rad * G.wind.w), 1.0))).rgb;
    let n = east * px + north * py - md * pz;
    let ndl = dot(n, G.sun_dir.xyz);
    let lit = smoothstep(-0.02, 0.10, ndl) * (0.55 + 0.45 * sqrt(max(ndl, 0.0)));
    let edge = 1.0 - smoothstep(1.0 - 1.5 / (rad * G.wind.w), 1.0, sqrt(rr));
    let in_disc = edge * step(0.0, dot(dir, md));
    let earthshine = vec3<f32>(0.004, 0.006, 0.009);
    let moon = (albedo * 9.0 * lit + albedo * earthshine) * ext;
    col = mix(col, moon + sample_sky(dir) * 0.3, in_disc);

    return vec4<f32>(col, 1.0);
}
