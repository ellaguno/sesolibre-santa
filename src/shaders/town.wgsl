// Edificios, calles, farolas y árboles de parque.
@group(1) @binding(0) var<uniform> T: TileU;

const WALL: u32 = 0u;
const ROOF: u32 = 1u;
const ROAD: u32 = 2u;
const FOLIAGE: u32 = 4u;
const SIGN: u32 = 5u;
const SOLID: u32 = 3u;
const WARM: vec3<f32> = vec3<f32>(1.0, 0.62, 0.30);
const SNOW: vec3<f32> = vec3<f32>(0.86, 0.88, 0.93);

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) seed: vec4<u32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) normal: vec4<f32>, @location(2) uv: vec2<f32>,
      @location(3) color: vec4<f32>, @location(4) seed: vec4<u32>) -> VsOut {
    var o: VsOut;
    o.rel = T.offset.xyz + pos;
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    o.normal = normal.xyz;
    o.uv = uv;
    o.color = color;
    o.seed = seed;
    return o;
}

// Habitación vista a través de una ventana ("interior mapping"): se traza el
// rayo dentro de una caja y se sombrea la pared, el techo o el suelo que toca.
fn room(p: vec2<f32>, rd_in: vec3<f32>, id: vec2<f32>) -> vec3<f32> {
    let h1 = hash21(id);
    let h2 = hash21(id + 7.3);
    var tint = mix(WARM, vec3<f32>(1.0, 0.82, 0.58), h1);
    if (h2 > 0.93) { tint = vec3<f32>(0.45, 0.6, 1.0) * (0.6 + 0.4 * sin(G.cam_pos.w * (3.0 + h1 * 5.0) + h1 * 30.0)); }
    // Una de cada tres tiene la cortina echada: luz pareja y más tenue.
    if (h2 < 0.3) { return tint * (0.55 + 0.2 * sin(p.x * 25.0)) * 0.7; }
    let rd = vec3<f32>(rd_in.xy, max(rd_in.z, 0.05));
    let depth = 1.3;
    let tx = (step(0.0, rd.x) - p.x) / (rd.x + sign(rd.x) * 1e-4 + 1e-5);
    let ty = (step(0.0, rd.y) - p.y) / (rd.y + sign(rd.y) * 1e-4 + 1e-5);
    let tz = depth / rd.z;
    let t = min(tz, min(tx, ty));
    let hit = vec3<f32>(p, 0.0) + rd * t;
    var shade = 0.6;
    if (tz <= tx && tz <= ty) {
        // Pared del fondo, con un mueble o cuadro oscuro.
        shade = 0.85;
        let f = abs(hit.xy - vec2<f32>(0.25 + 0.5 * h1, 0.3)) - vec2<f32>(0.18, 0.25);
        if (max(f.x, f.y) < 0.0) { shade = 0.4; }
    } else if (ty < tx) {
        shade = select(0.35, 1.1, rd.y > 0.0);
    }
    return tint * shade * (1.0 - 0.35 * hit.z / depth);
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let kind = u32(in.color.a * 255.0 + 0.5);
    var albedo = in.color.rgb * in.color.rgb;
    var n = normalize(in.normal);
    let world = in.rel + G.cam_pos.xyz;
    let dist = length(in.rel);
    let v = normalize(in.rel);
    var emit = vec3<f32>(0.0);
    var extra = vec3<f32>(0.0);   // irradiancia añadida (farolas)
    var spec = vec3<f32>(0.0);
    let grain = textureSampleLevel(noise_tex, rep_samp, world.xz / 9.0, 0.0);
    let snowy = smoothstep(0.35, 0.65, snow_amount(world.y, (textureSampleLevel(noise_tex, rep_samp, world.xz / 2300.0, 0.0).r - 0.5) * 0.5));

    if (kind == WALL) {
        let hb = f32(in.seed.x) / 255.0;
        let hc = f32(in.seed.y) / 255.0;
        let height = f32(in.seed.w) * 0.5;
        let dark = (in.seed.z & 2u) != 0u;
        let gable = (in.seed.z & 128u) != 0u;
        let bay = 2.5 + hb * 0.9;
        let cell = vec2<f32>(floor(in.uv.x / bay), floor(in.uv.y / 3.0));
        let f = vec2<f32>(fract(in.uv.x / bay), fract(in.uv.y / 3.0));
        let lit_frac = select(0.14 + 0.42 * hc, 0.0, dark);
        // De lejos las ventanas no se resuelven: se pasa a su brillo medio.
        let detail = 1.0 - smoothstep(0.45, 1.3, fwidth(in.uv.y) + fwidth(in.uv.x));
        let body = in.uv.y > 0.3 && in.uv.y < height - 0.25 && !gable;
        albedo *= 0.85 + 0.3 * grain.r;
        // Zócalo más oscuro.
        albedo *= mix(0.6, 1.0, smoothstep(0.2, 0.5, in.uv.y));
        if (body) {
            let w = (f - vec2<f32>(0.24, 0.30)) / vec2<f32>(0.52, 0.50);
            let in_win = w.x > 0.0 && w.x < 1.0 && w.y > 0.0 && w.y < 1.0;
            let id = cell + vec2<f32>(hb * 91.0, hc * 57.0);
            let lit = hash21(id + 3.1) < lit_frac;
            var near_col = vec3<f32>(0.0);
            if (in_win) {
                let bars = step(abs(w.x - 0.5), 0.035) + step(abs(w.y - 0.55), 0.03);
                if (lit) {
                    let t = vec3<f32>(-n.z, 0.0, n.x);
                    let rd = vec3<f32>(dot(v, t), v.y, -dot(v, n));
                    near_col = room(w, rd, id) * 4.5 * (1.0 - 0.85 * min(bars, 1.0));
                    albedo = vec3<f32>(0.0);
                } else {
                    albedo = vec3<f32>(0.012);
                    let fres = 0.05 + 0.95 * pow(1.0 - max(dot(n, -v), 0.0), 5.0);
                    spec = sample_sky(reflect(v, n)) * fres;
                }
            }
            let far_col = WARM * 4.5 * 0.6 * lit_frac * 0.26 * 0.22;
            emit = mix(far_col, near_col, detail);
            albedo = mix(in.color.rgb * in.color.rgb, albedo, detail);
        }
        // Guirnalda de luces bajo el alero.
        if ((in.seed.z & 1u) != 0u && !gable) {
            let band = 1.0 - smoothstep(0.03, 0.09, abs(in.uv.y - (height - 0.16)));
            let k = floor(in.uv.x / 0.42);
            let d = length(vec2<f32>(fract(in.uv.x / 0.42) - 0.5, (in.uv.y - (height - 0.16)) / 0.42));
            let scheme = (in.seed.z >> 2u) & 3u;
            var c = vec3<f32>(1.0, 0.72, 0.38);
            if (scheme >= 2u) {
                let pick = hash21(vec2<f32>(k, hb * 50.0));
                c = vec3<f32>(1.0, 0.15, 0.1);
                if (pick > 0.25) { c = vec3<f32>(0.15, 1.0, 0.2); }
                if (pick > 0.5) { c = vec3<f32>(0.2, 0.4, 1.0); }
                if (pick > 0.75) { c = vec3<f32>(1.0, 0.75, 0.1); }
            }
            let tw = 0.7 + 0.3 * sin(G.cam_pos.w * 2.5 + k * 1.7);
            emit += c * tw * mix(band * 0.5, smoothstep(0.2, 0.05, d) * 9.0, detail);
        }
        // Resplandor de la calle en la parte baja de las fachadas.
        extra = WARM * 0.22 * exp(-max(in.uv.y, 0.0) / 7.0);
    } else if (kind == ROOF) {
        let patchy = textureSampleLevel(noise_tex, rep_samp, world.xz / 31.0, 0.0);
        let cover = smoothstep(0.25, 0.6, n.y + (patchy.g - 0.5) * 0.35) * (0.86 + 0.14 * patchy.r);
        albedo = mix(albedo * (0.7 + 0.6 * grain.g), SNOW, cover * snowy);
    } else if (kind == ROAD) {
        let half = f32(in.seed.x) / 8.0;
        let is_path = (in.seed.y & 4u) != 0u;
        let across = abs(in.uv.y);
        let lane = 1.0 - smoothstep(half - 0.35, half + 0.35, across + (grain.b - 0.5) * 0.9);
        // Asfalto mojado con nieve pisada; por las rodadas queda más limpio.
        let slush = textureSampleLevel(noise_tex, rep_samp, vec2<f32>(in.uv.x / 14.0, in.uv.y / 3.0), 0.0);
        let tracks = smoothstep(0.55, 0.2, abs(fract(across / max(half, 1.0) * 1.0) - 0.5) * 2.0);
        var surface = mix(vec3<f32>(0.06, 0.06, 0.065), SNOW * 0.55, clamp(slush.r * 1.1 - 0.25 - 0.3 * tracks, 0.0, 1.0) * snowy);
        if (is_path) { surface = mix(vec3<f32>(0.17, 0.15, 0.13), SNOW, snowy) * (0.5 + 0.2 * slush.g); }
        if ((in.seed.y & 2u) != 0u) {
            let dash = step(across, 0.09) * step(fract(in.uv.x / 9.0), 0.45);
            surface = mix(surface, vec3<f32>(0.45), dash * 0.7);
        }
        // La orilla: nieve amontonada, o banqueta de piedra donde no nieva.
        albedo = mix(mix(vec3<f32>(0.10, 0.095, 0.085) * (0.7 + 0.6 * grain.g), SNOW, snowy), surface, lane);
        // Charco de luz bajo cada farola.
        if ((in.seed.y & 1u) != 0u) {
            let spacing = f32(in.seed.z);
            let du = (fract(in.uv.x / spacing) - 0.5) * spacing;
            let tall = select(8.0, 3.8, is_path);
            let r2 = du * du + in.uv.y * in.uv.y + tall * tall;
            extra = WARM * select(5.0, 2.5, is_path) * tall * tall * tall / (r2 * sqrt(r2));
        }
        // Brillo del asfalto húmedo hacia la luz.
        spec = extra * lane * 0.05 * pow(max(dot(reflect(v, n), normalize(vec3<f32>(v.x, 0.6, v.z))), 0.0), 6.0);
    } else if (kind == SIGN) {
        let p = in.uv;
        let which = in.seed.x;
        if (which == 4u) {
            // Paso de cebra: franjas gastadas, medio tapadas de nieve.
            if (fract(p.x / 1.0 + 0.25) > 0.5 || grain.r > 0.72) { discard; }
            albedo = vec3<f32>(0.5);
        } else if (which == 0u) {
            // Alto: octágono rojo con filo blanco.
            let o = max(max(abs(p.x), abs(p.y)), (abs(p.x) + abs(p.y)) * 0.7071);
            if (o > 0.96) { discard; }
            albedo = mix(vec3<f32>(0.55, 0.02, 0.02), vec3<f32>(0.8), step(0.84, o));
            if (abs(p.y) < 0.2 && abs(p.x) < 0.62 && fract(p.x * 3.2 + 0.5) > 0.22) { albedo = vec3<f32>(0.8); }
        } else {
            // Ceda el paso: triángulo invertido blanco con borde rojo.
            let t = max(p.y, max(-p.y * 0.5 + p.x * 0.866, -p.y * 0.5 - p.x * 0.866));
            if (t > 0.5) { discard; }
            albedo = mix(vec3<f32>(0.8), vec3<f32>(0.55, 0.02, 0.02), step(0.3, t));
        }
        extra = WARM * 0.5;
    } else if (kind == SOLID) {
        // Nieve posada sobre los coches estacionados.
        if (in.seed.x == 1u) { albedo = mix(albedo, SNOW, smoothstep(0.5, 0.9, n.y) * 0.85 * snowy); spec = sample_sky(reflect(v, n)) * 0.04; }
    } else if (kind == FOLIAGE) {
        let cover = smoothstep(0.1, 0.55, n.y + (grain.g - 0.5) * 0.5) * 0.6 * snowy;
        albedo = mix(albedo * (0.7 + 0.6 * grain.r), SNOW, cover);
    }

    let ndl = max(dot(n, G.moon_dir.xyz), 0.0);
    // Los muros reciben además la luz que devuelve la nieve del suelo.
    let ambient = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * (0.6 + 0.4 * n.y) + moon_light(world.y) * 0.05 * (1.0 - abs(n.y));
    let col = albedo * ((moon_light(world.y) * ndl + extra) / PI + ambient) + spec + emit;
    return vec4<f32>(aerial(col, in.rel), 1.0);
}
