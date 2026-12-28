@group(1) @binding(0) var moon_tex: texture_2d<f32>;
@group(1) @binding(1) var moon_samp: sampler;
@group(1) @binding(2) var earth_tex: texture_2d<f32>; // raíz del color, y luces de ciudades en alfa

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

// Corte del rayo con el astro del cielo: normal de la superficie y cobertura.
fn orb(dir: vec3<f32>) -> vec4<f32> {
    let md = G.orb.xyz;
    let d = G.orb.w;
    if (dot(dir, md) <= 0.0) { return vec4<f32>(0.0); }
    let w = cross(dir, md) * d;
    let rr = dot(w, w);
    let edge = 1.0 - smoothstep(1.0 - 1.5 * d / G.wind.w, 1.0, sqrt(rr));
    if (edge <= 0.0) { return vec4<f32>(0.0); }
    return vec4<f32>(normalize(cross(dir, w) - dir * sqrt(max(1.0 - rr, 0.0))), edge);
}

// Cráteres en la esfera, por si el mapa se queda corto: inclinación 3D.
fn crater_layer(p: vec3<f32>, seed: f32) -> vec3<f32> {
    var g = vec3<f32>(0.0);
    let c = floor(p - 0.5);
    for (var k = 0; k < 8; k++) {
        let q = c + vec3<f32>(f32(k & 1), f32((k >> 1u) & 1), f32((k >> 2u) & 1));
        let h = hash31(q + seed);
        if (h > 0.55) { continue; }
        let o = q + 0.5 + 0.3 * (vec3<f32>(fract(h * 37.0), fract(h * 91.0), fract(h * 173.0)) - 0.5);
        let r = 0.12 + 1.1 * h * h;
        let d = p - o;
        let x = length(d) / r;
        if (x > 1.5 || x < 1e-3) { continue; }
        g += d / (x * r) * select(-0.4 * (1.5 - x), 0.9 * x * x, x < 1.0);
    }
    return g;
}

// `md` y `dist`: hacia dónde queda su centro y a cuántos radios; `nt`, el punto
// de la superficie (con la normal `n0`) del que se toma el dibujo.
fn moon_surface(n0: vec3<f32>, nt: vec3<f32>, m3: mat3x3<f32>, md: vec3<f32>, dist: f32) -> vec3<f32> {
    let pole = m3 * vec3<f32>(0.0, 0.0, 1.0);
    let east = normalize(cross(pole, md));
    let north = cross(md, east);
    let p = vec3<f32>(dot(nt, east), dot(nt, north), dot(nt, -md));
    // El este lunar apunta al oeste del cielo.
    let uv = vec2<f32>(0.5 + atan2(-p.x, p.z) / (2.0 * PI), 0.5 - asin(clamp(p.y, -1.0, 1.0)) / PI);
    // Radios lunares que abarca un píxel.
    let foot = max(dist - 1.0, 0.02) / G.wind.w;
    let albedo = textureSampleLevel(moon_tex, moon_samp, uv, log2(max(foot * 2048.0 / (2.0 * PI), 1.0))).rgb;
    var n = n0;
    var relief = 1.0;
    if (foot < 0.02) {
        var g = vec3<f32>(0.0);
        var f = 9.0;
        for (var k = 0; k < 6; k++) {
            let vis = 1.0 - smoothstep(0.12, 0.4, foot * f);
            if (vis > 0.0) { g += crater_layer(p * f, f32(k) * 11.0) * vis; }
            f *= 2.7;
        }
        let gw = east * g.x + north * g.y - md * g.z;
        n = normalize(n0 - 0.20 * (gw - n0 * dot(gw, n0)));
        // Con el Sol de frente no hay sombras: los bordes se notan por su brillo.
        relief = clamp(1.0 + 1.1 * dot(n - n0, normalize(east + north)) , 0.5, 1.6);
    }
    let ndl = dot(n, G.sun_dir.xyz);
    let lit = smoothstep(-0.02, 0.10, ndl) * (0.55 + 0.45 * sqrt(max(ndl, 0.0)));
    // De cerca la exposición baja, para que se vea el relieve y no un foco.
    let gain = mix(2.6, 9.0, smoothstep(4.0, 60.0, dist));
    return albedo * (gain * lit * relief + vec3<f32>(0.004, 0.006, 0.009));
}

// Sol con el que se pinta la Tierra. De lejos se la ve de día a medias, como en
// las fotos desde la Luna; al bajar cae la noche que hay de verdad abajo.
// `v`: de su centro a la cámara; `dist`, en radios.
fn earth_sun(v: vec3<f32>, dist: f32) -> vec3<f32> {
    let pole = vec3<f32>(0.0, sin(G.site.x), -cos(G.site.x));
    let side = normalize(cross(pole, v) + vec3<f32>(1e-4, 0.0, 0.0));
    let show = normalize(v * 0.50 + side * 0.85);
    return normalize(mix(G.sun_dir.xyz, show, smoothstep(1.25, 2.9, dist)) + vec3<f32>(0.0, 0.0, 1e-4));
}

// La Tierra desde fuera: mares, tierras, nubes y el lado de noche con sus luces.
fn earth_surface(n: vec3<f32>, dir: vec3<f32>, sun: vec3<f32>) -> vec3<f32> {
    let s = sin(G.site.x);
    let c = cos(G.site.x);
    let north = -n.z;
    let z = s * n.y + c * north;
    let x = c * n.y - s * north;
    let lon = G.site.y + atan2(n.x, x);
    let lat = asin(clamp(z, -1.0, 1.0));
    let t = textureSampleLevel(earth_tex, moon_samp, vec2<f32>(fract(0.5 + lon / (2.0 * PI)), 0.5 - lat / PI), 0.0);
    let q = vec3<f32>(cos(lat) * cos(lon), cos(lat) * sin(lon), z);
    let cl = smoothstep(0.50, 0.72, fbm(q * 4.0 + vec3<f32>(fbm(q * 9.0), 0.0, 1.7) * 0.9) + 0.10 * fbm(q * 31.0));
    let ndl = dot(n, sun);
    let day = smoothstep(-0.08, 0.25, ndl) * max(ndl, 0.03);
    var surf = mix(t.rgb * t.rgb, vec3<f32>(0.8), cl);
    let v = max(dot(n, -dir), 0.0);
    // Brillo del Sol en el mar.
    let glint = pow(max(dot(reflect(dir, n), sun), 0.0), 60.0) * step(t.r, 0.2) * (1.0 - cl);
    var col = surf * day * 1.5 + vec3<f32>(1.0, 0.9, 0.7) * glint * day * 0.8;
    // Aire azul, más grueso hacia el borde.
    col += vec3<f32>(0.10, 0.26, 0.65) * (0.10 + 0.9 * pow(1.0 - v, 3.0)) * smoothstep(-0.15, 0.4, ndl);
    // De noche: luz de luna sobre nubes y hielos, y las ciudades.
    col += surf * vec3<f32>(0.085, 0.105, 0.150) + vec3<f32>(1.0, 0.62, 0.28) * t.a * smoothstep(0.35, 0.75, fbm(q * 260.0)) * 1.6 * (1.0 - cl) * smoothstep(0.1, -0.1, ndl);
    col += vec3<f32>(0.015, 0.045, 0.10) * pow(1.0 - v, 4.0);
    return col;
}

fn with_earth(dir: vec3<f32>, behind: vec3<f32>) -> vec3<f32> {
    let c = G.planet.xyz;
    let w = cross(dir, c);
    let rr = dot(w, w);
    if (dot(dir, c) <= 0.0) { return behind; }
    let sun = earth_sun(-normalize(c), length(c));
    if (rr < 1.0) {
        let n = normalize(cross(dir, w) - dir * sqrt(1.0 - rr));
        return earth_surface(n, dir, sun);
    }
    // Halo de la atmósfera sobre el borde.
    let h = sqrt(rr) - 1.0;
    let side = normalize(cross(dir, w));
    let day = smoothstep(-0.25, 0.3, dot(side, sun));
    return behind + (vec3<f32>(0.10, 0.30, 0.85) * (0.10 + 1.8 * day)) * exp(-h * 220.0);
}

fn aurora(dir: vec3<f32>, frag: vec2<f32>) -> vec3<f32> {
    let t = G.cam_pos.w;
    var sum = vec3<f32>(0.0);
    let jitter = fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
    for (var i = 0; i < 18; i++) {
        // Alturas de 95 a 260 km; unidades de 100 km.
        let k = (f32(i) + jitter) / 18.0;
        let h = 0.95 + 1.65 * k;
        let p = dir.xz * (h / (dir.y + 0.06));
        let w = textureSampleLevel(noise_tex, rep_samp, p * 0.021 + vec2<f32>(t * 0.0006, 0.0), 0.0).rg - 0.5;
        let q = p + w * 5.5;
        // Pliegues: la línea donde el ruido cruza su valor medio.
        let fold = textureSampleLevel(noise_tex, rep_samp, q * vec2<f32>(0.030, 0.075) + vec2<f32>(0.0, t * 0.0011), 0.0).r - 0.5;
        let sheet = exp(-pow(fold * 34.0, 2.0));
        let rays = 0.45 + 0.9 * textureSampleLevel(noise_tex, rep_samp, vec2<f32>(q.x * 0.55 + t * 0.006, q.y * 0.05), 0.0).g;
        let tall = exp(-k * 3.2) * smoothstep(0.0, 0.08, k);
        sum += mix(vec3<f32>(0.12, 1.0, 0.45), vec3<f32>(0.55, 0.18, 0.9), smoothstep(0.15, 0.8, k)) * sheet * rays * tall;
    }
    let far = length(dir.xz) / (dir.y + 0.06);
    return sum * 0.055 * exp(-far * 0.055) * smoothstep(0.02, 0.14, dir.y);
}

// La estrella que guía a los Reyes: núcleo, destellos en cruz y una estela que
// baja hacia el lugar que señala.
fn guide_star(dir: vec3<f32>) -> vec3<f32> {
    let s = G.guide.xyz;
    let ahead = dot(dir, s);
    if (G.guide.w <= 0.0 || ahead < 0.7) { return vec3<f32>(0.0); }
    let right = normalize(cross(s, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, s);
    let p = vec2<f32>(dot(dir, right), dot(dir, up)) / ahead;
    let r = length(p);
    let t = G.cam_pos.w;
    let beat = 1.0 + 0.10 * sin(t * 2.1) + 0.05 * sin(t * 5.7);
    let a = abs(p);
    let q = abs(vec2<f32>(p.x + p.y, p.x - p.y)) * 0.7071;
    // Destellos: finos y largos, más el de abajo.
    let down = select(0.085, 0.20, p.y < 0.0);
    var ray = exp(-a.x / (0.0016 * max(1.0 - a.y / (down * 2.2), 0.05))) * exp(-a.y / down * 2.4);
    ray += 0.7 * exp(-a.y / (0.0014 * max(1.0 - a.x / 0.15, 0.05))) * exp(-a.x / 0.034);
    ray += 0.35 * (exp(-q.x / 0.0012) * exp(-q.y / 0.013) + exp(-q.y / 0.0012) * exp(-q.x / 0.013));
    let core = exp(-r * r / (0.0042 * 0.0042));
    let halo = 0.055 * exp(-r / 0.020) + 0.012 * exp(-r / 0.085);
    // Estela: un velo que se abre y se apaga hacia el horizonte.
    let fall = max(-p.y, 0.0);
    let veil = 0.020 * exp(-pow(p.x / (0.004 + fall * 0.055), 2.0)) * exp(-fall / 0.16) * smoothstep(0.0, 0.01, fall);
    return (vec3<f32>(1.0, 0.95, 0.84) * (core * 26.0 + ray * 3.2 * beat) + vec3<f32>(1.0, 0.80, 0.50) * (halo * beat + veil) * 3.0) * G.guide.w;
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
    let is_moon = G.world.y > 1.5;
    let airless = select(0.0, 1.0, is_moon);
    if (is_moon) { col = vec3<f32>(0.0); }

    col *= 1.0 - G.world.z;
    let space = max(G.world.z, airless);
    col += milky_way(dir * m3) * space;

    // Aurora: cortinas verdes que ondulan, con la punta violeta.
    if (G.site.z > 0.0 && dir.y > 0.02 && G.world.z < 1.0) {
        col += aurora(dir, in.pos.xy) * G.site.z * (1.0 - G.world.z) * horizon;
    }

    if (!is_moon) {
        // El Sol, blanco y pequeño, cuando ya no hay aire de por medio.
        let sun = dot(dir, G.sun_dir.xyz);
        col += vec3<f32>(1.0, 0.96, 0.9) * (60.0 * smoothstep(0.99992, 0.99996, sun) + 0.25 * pow(max(sun, 0.0), 900.0)) * G.world.z;
        // La Luna, o su disco creciendo al acercarse.
        let hit = orb(dir);
        if (hit.w > 0.0) {
            let ext_o = mix(ext, vec3<f32>(1.0), G.world.z);
            col = mix(col, moon_surface(hit.xyz, hit.xyz, m3, G.orb.xyz, G.orb.w) * ext_o + sample_sky(dir) * 0.3, hit.w);
        }
        col += guide_star(dir) * mix(ext, vec3<f32>(1.0), 0.5) * horizon * (1.0 - G.world.z);
        if (G.world.z > 0.0) { col = mix(col, with_earth(dir, col), min(G.world.z * 4.0, 1.0)); }
    } else {
        // En la Luna: cielo negro, el Sol pequeño y blanco, y la Tierra azul.
        let sun = dot(dir, G.sun_dir.xyz);
        col += vec3<f32>(1.0, 0.96, 0.9) * (60.0 * smoothstep(0.99992, 0.99996, sun) + 0.25 * pow(max(sun, 0.0), 900.0));
        let hit = orb(dir);
        if (hit.w > 0.0) { col = mix(col, earth_surface(hit.xyz, dir, earth_sun(-G.orb.xyz, 60.0)), hit.w); }
        let rr = length(cross(dir, G.orb.xyz)) * G.orb.w;
        if (rr > 1.0 && dot(dir, G.orb.xyz) > 0.0) {
            let side = normalize(dir * dot(dir, G.orb.xyz) - G.orb.xyz);
            col += vec3<f32>(0.10, 0.28, 0.75) * exp(-(rr - 1.0) * 28.0) * smoothstep(-0.3, 0.5, dot(side, earth_sun(-G.orb.xyz, 60.0)));
        }
        // La esfera lunar, donde no alcanza el terreno o ya se deshizo.
        let d = -G.planet.y;
        let w = vec3<f32>(dir.z, 0.0, -dir.x) * d;
        let q = dot(w, w);
        if (dir.y < 0.0 && q < 1.0) {
            let n = normalize(dir * (-dir.y * d - sqrt(1.0 - q)) + vec3<f32>(0.0, d, 0.0));
            let nt = normalize(n + vec3<f32>(G.cam_pos.x, 0.0, G.cam_pos.z) / G.world.x);
            col = moon_surface(n, nt, m3, vec3<f32>(0.0, -1.0, 0.0), d);
        }
    }
    return vec4<f32>(col, 1.0);
}
