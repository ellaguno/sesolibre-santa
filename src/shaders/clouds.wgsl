// Nubes volumétricas por raymarching (Schneider/Hillaire), a media resolución.
// Salida: rgb = luz dispersada hacia la cámara, a = transmitancia.
@group(1) @binding(0) var noise_base: texture_3d<f32>;   // R Perlin-Worley, GBA Worley fBm
@group(1) @binding(1) var noise_detail: texture_3d<f32>; // R Worley fBm fino
@group(1) @binding(2) var depth_tex: texture_depth_2d;

const SIGMA: f32 = 0.028;      // extinción por metro a densidad 1
const MAX_DIST: f32 = 80000.0;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = fullscreen(i) * 2.0 - 1.0;
    var o: VsOut;
    o.pos = vec4<f32>(p, 0.0, 1.0);
    o.ndc = p;
    return o;
}

fn remap(v: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    return c + (v - a) / (b - a) * (d - c);
}

// Cobertura local 0..1: mapa de "tiempo" de baja frecuencia.
fn coverage(q: vec2<f32>) -> f32 {
    let w1 = textureSampleLevel(noise_base, rep_samp, vec3<f32>(q / 27000.0, 0.21), 0.0).r;
    let w2 = textureSampleLevel(noise_base, rep_samp, vec3<f32>(q.yx / 9700.0 + 0.37, 0.63), 0.0).r;
    let w = w1 * 0.65 + w2 * 0.35;
    return clamp((w - (0.87 - 0.42 * G.resolution.z)) * 3.5, 0.0, 1.0);
}

fn density(p: vec3<f32>, fine: bool) -> f32 {
    let h = (p.y - G.cloud.x) / (G.cloud.y - G.cloud.x);
    if (h <= 0.0 || h >= 1.0) { return 0.0; }
    let q = p.xz + G.wind.xy;
    let cov = coverage(q);
    if (cov <= 0.01) { return 0.0; }
    // Cúmulos: base plana, cima redondeada y más alta donde hay más cobertura.
    let top = 0.3 + 0.7 * cov;
    let grad = smoothstep(0.0, 0.07, h) * (1.0 - smoothstep(top * 0.5, top, h));
    let pn = vec3<f32>(q.x, p.y, q.y);
    let n = textureSampleLevel(noise_base, rep_samp, pn / 5600.0, 0.0);
    let wfbm = n.g * 0.625 + n.b * 0.25 + n.a * 0.125;
    let base = remap(n.r, wfbm - 1.0, 1.0, 0.0, 1.0);
    var d = clamp(remap(base * grad, 1.0 - cov, 1.0, 0.0, 1.0), 0.0, 1.0) * cov;
    if (d <= 0.0) { return 0.0; }
    if (fine) {
        // Erosión de bordes con ruido fino que se desplaza un poco distinto.
        let dn = textureSampleLevel(noise_detail, rep_samp, (pn + vec3<f32>(G.wind.xy * 0.3, 0.0).xzy) / 640.0, 0.0).r;
        let er = mix(dn, 1.0 - dn, clamp(h * 5.0, 0.0, 1.0));
        d = clamp(remap(d, er * 0.42, 1.0, 0.0, 1.0), 0.0, 1.0);
    }
    return d;
}

fn hg(c: f32, g: f32) -> f32 {
    return (1.0 - g * g) / (4.0 * PI * pow(1.0 + g * g - 2.0 * g * c, 1.5));
}

fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    if (G.world.y > 1.5 || G.cam_pos.y > 60000.0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }
    let dir = view_dir(in.ndc);
    let ro = G.cam_pos.xyz;

    // Distancia a la geometría ya dibujada (Z invertida: 0 = infinito).
    let dsize = vec2<f32>(textureDimensions(depth_tex));
    let duv = vec2<f32>(in.ndc.x * 0.5 + 0.5, 0.5 - in.ndc.y * 0.5);
    let depth = textureLoad(depth_tex, vec2<i32>(clamp(duv * dsize, vec2<f32>(0.0), dsize - 1.0)), 0);
    var scene_dist = MAX_DIST;
    if (depth > 0.0) {
        let h = G.inv_view_proj * vec4<f32>(in.ndc, depth, 1.0);
        scene_dist = min(length(h.xyz / h.w), MAX_DIST);
    }

    // Tramo del rayo dentro de la capa de nubes.
    var t0 = 0.0;
    var t1 = scene_dist;
    if (abs(dir.y) > 1e-4) {
        let ta = (G.cloud.x - ro.y) / dir.y;
        let tb = (G.cloud.y - ro.y) / dir.y;
        t0 = max(min(ta, tb), 0.0);
        t1 = min(max(ta, tb), scene_dist);
    } else if (ro.y < G.cloud.x || ro.y > G.cloud.y) {
        t1 = -1.0;
    }
    if (t1 <= t0) { return vec4<f32>(0.0, 0.0, 0.0, 1.0); }

    let l = G.moon_dir.xyz;
    let light = moon_light(0.5 * (G.cloud.x + G.cloud.y));
    let cos_t = dot(dir, l);
    let sky_up = sample_sky(vec3<f32>(0.0, 1.0, 0.0));
    let sky_side = sample_sky(normalize(vec3<f32>(dir.x, 0.15, dir.z)));

    let steps = i32(G.resolution.w);
    let quality = G.resolution.w / 64.0;
    var t = t0;
    var trans = 1.0;
    var scat = vec3<f32>(0.0);
    var t_mean = 0.0;
    var w_sum = 0.0;
    let jitter = ign(in.pos.xy + G.wind.z * 5.588238);
    var first = true;
    for (var i = 0; i < steps; i++) {
        // El paso crece con la distancia: detalle cerca, alcance lejos.
        let ds = max(45.0, t * 0.03) / quality;
        if (first) { t += ds * jitter; first = false; }
        if (t >= t1) { break; }
        let p = ro + dir * t;
        let d = density(p, true);
        if (d > 0.001) {
            // Profundidad óptica hacia la luna.
            var od = 0.0;
            var ls = 55.0;
            var lp = p;
            for (var j = 0; j < 5; j++) {
                lp += l * ls;
                od += density(lp, j < 2) * ls;
                ls *= 1.8;
            }
            od *= SIGMA;
            // Dispersión múltiple aproximada por octavas (Wrenninge).
            var lum = 0.0;
            var a = 1.0;
            var b = 1.0;
            for (var o = 0; o < 4; o++) {
                lum += b * exp(-od * a) * mix(hg(cos_t, 0.85 * b), hg(cos_t, -0.25 * b), 0.25);
                a *= 0.45;
                b *= 0.55;
            }
            let hgt = clamp((p.y - G.cloud.x) / (G.cloud.y - G.cloud.x), 0.0, 1.0);
            let ambient = mix(sky_side, sky_up, hgt) * (0.2 + 0.8 * hgt) * 0.4;
            let sigma = d * SIGMA;
            let s = (light * lum * 3.2 + ambient) * sigma;
            let step_t = exp(-sigma * ds);
            let contrib = trans * (1.0 - step_t);
            scat += contrib * s / sigma;
            t_mean += contrib * t;
            w_sum += contrib;
            trans *= step_t;
            if (trans < 0.01) { trans = 0.0; break; }
        }
        t += ds;
    }

    // Perspectiva aérea: las nubes lejanas se funden con el cielo.
    if (w_sum > 0.0) {
        let dist = t_mean / w_sum;
        let fade = exp(-dist / 38000.0);
        scat = mix(sample_sky(dir) * (1.0 - trans), scat, fade);
    }
    return vec4<f32>(scat, trans);
}
