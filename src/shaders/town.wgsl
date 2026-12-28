// Edificios, calles, farolas y árboles de parque.
@group(1) @binding(0) var<uniform> T: TileU;

const WALL: u32 = 0u;
const ROOF: u32 = 1u;
const ROAD: u32 = 2u;
const FOLIAGE: u32 = 4u;
const SIGN: u32 = 5u;
const SOLID: u32 = 3u;
const MAGIC: u32 = 6u;
const WARM: vec3<f32> = vec3<f32>(1.0, 0.62, 0.30);
const SNOW: vec3<f32> = vec3<f32>(0.86, 0.88, 0.93);

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) seed: vec4<u32>,
    // Vanos del muro; negativo en el que lleva la puerta.
    @location(5) @interpolate(flat) bays: f32,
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
    o.bays = round(normal.w * 127.0);
    return o;
}

// ------------------------------------------------------------------ fachadas
// Medidas por estilo: vano, piso, medio ancho de ventana, antepecho, dintel.
// 0 casa, 1 casa de madera, 2 casa moderna, 3 casco antiguo, 4 ladrillo,
// 5 bloque de viviendas, 6 oficinas, 7 torre de vidrio.
const BAY: array<f32, 8> = array<f32, 8>(3.0, 2.8, 3.6, 2.4, 2.5, 3.8, 3.2, 1.6);
const STOREY: array<f32, 8> = array<f32, 8>(2.8, 2.7, 2.9, 3.6, 3.3, 2.9, 3.5, 3.6);
const WIN_HALF: array<f32, 8> = array<f32, 8>(0.52, 0.50, 1.15, 0.56, 0.50, 1.15, 1.54, 0.76);
const WIN_SILL: array<f32, 8> = array<f32, 8>(0.90, 0.85, 0.55, 0.75, 0.80, 0.80, 0.95, 0.12);
const WIN_HEAD: array<f32, 8> = array<f32, 8>(2.15, 2.05, 2.30, 2.95, 2.60, 2.25, 2.95, 3.48);

// Color de la luz según la lámpara: foco cálido, neutro, casi blanco.
fn lamp_tint(h: f32) -> vec3<f32> {
    if (h < 0.6) { return mix(vec3<f32>(1.0, 0.50, 0.19), vec3<f32>(1.0, 0.64, 0.33), h / 0.6); }
    if (h < 0.9) { return mix(vec3<f32>(1.0, 0.64, 0.33), vec3<f32>(1.0, 0.80, 0.56), (h - 0.6) / 0.3); }
    return vec3<f32>(0.86, 0.93, 1.0);
}

// Habitación vista a través de una ventana ("interior mapping"): se traza el
// rayo dentro de una caja con una lámpara y se ilumina lo que toca.
fn room(p: vec2<f32>, size: vec2<f32>, rd_in: vec3<f32>, id: vec2<f32>) -> vec3<f32> {
    let h1 = hash21(id + 1.7);
    let h2 = hash21(id + 7.3);
    let rd = vec3<f32>(rd_in.xy, max(rd_in.z, 0.04));
    // La habitación es más ancha y alta que la ventana.
    let lo = vec2<f32>(-0.5 - 0.8 * h1, -0.9);
    let hi = vec2<f32>(size.x + 0.5 + 0.8 * h2, size.y + 0.45);
    let depth = 3.4 + 1.5 * h1;
    let inv = 1.0 / select(rd, vec3<f32>(1e-4), abs(rd) < vec3<f32>(1e-4));
    let tx = (select(lo.x, hi.x, rd.x > 0.0) - p.x) * inv.x;
    let ty = (select(lo.y, hi.y, rd.y > 0.0) - p.y) * inv.y;
    let tz = depth * inv.z;
    let t = min(tz, min(tx, ty));
    let hit = vec3<f32>(p, 0.0) + rd * t;
    var paint = mix(vec3<f32>(0.75, 0.66, 0.52), vec3<f32>(0.62, 0.68, 0.66), h2);
    var n = vec3<f32>(0.0, 0.0, -1.0);
    if (tz <= tx && tz <= ty) {
        // Pared del fondo: un cuadro, una puerta o un librero.
        let c = hit.xy - vec2<f32>(mix(lo.x, hi.x, 0.25 + 0.5 * h1), 0.0);
        if (h2 < 0.35 && abs(c.x) < 0.45 && c.y < 1.2) { paint = vec3<f32>(0.22, 0.12, 0.06); }
        else if (h2 < 0.7 && abs(c.x) < 0.4 && abs(c.y - 0.85) < 0.28) { paint = vec3<f32>(0.16, 0.2, 0.26); }
        else if (abs(c.x) < 0.6 && c.y < 1.1) {
            paint = vec3<f32>(0.18, 0.1, 0.06) + 0.3 * hash21(floor(vec2<f32>(c.x * 14.0, c.y * 3.0)) + id) * step(0.2, fract(c.y * 3.0));
        }
    } else if (ty < tx) {
        n = vec3<f32>(0.0, -sign(rd.y), 0.0);
        paint = select(vec3<f32>(0.22, 0.13, 0.08), vec3<f32>(0.85, 0.83, 0.78), rd.y > 0.0);
    } else {
        n = vec3<f32>(-sign(rd.x), 0.0, 0.0);
    }
    // Lámpara de techo o de pie.
    let floor_lamp = h1 > 0.6;
    let lamp = vec3<f32>(mix(lo.x, hi.x, 0.3 + 0.4 * h2), select(hi.y - 0.45, 0.55, floor_lamp), depth * 0.55);
    let to = lamp - hit;
    let d2 = dot(to, to);
    let lit = max(dot(n, to / sqrt(d2)), 0.0) * 1.7 / (0.35 + d2) + 0.13;
    // La pantalla de la lámpara, si el rayo pasa por ella.
    let a = lamp - vec3<f32>(p, 0.0);
    let along = dot(a, rd) / dot(rd, rd);
    let miss = length(a - rd * along);
    let shade = select(0.0, 1.0 - smoothstep(0.13, 0.17, miss), along > 0.0 && along < t);
    return paint * lit * 1.25 + vec3<f32>(shade * 1.6);
}

struct Facade {
    albedo: vec3<f32>,
    emit: vec3<f32>,
    spec: vec3<f32>,
};

fn facade(in: VsOut, base: vec3<f32>, n: vec3<f32>, v: vec3<f32>, snowy: f32, grain: vec4<f32>) -> Facade {
    var o: Facade;
    let hb = f32(in.seed.x) / 255.0;
    let hc = f32(in.seed.y) / 255.0;
    let height = f32(in.seed.w) * 0.5;
    let dark = (in.seed.z & 2u) != 0u;
    let gable = (in.seed.z & 128u) != 0u;
    let style = (in.seed.z >> 4u) & 7u;
    let bays = abs(in.bays);
    let y = in.uv.y;
    let px = fwidth(in.uv.x) + fwidth(in.uv.y);
    // De lejos las ventanas no se resuelven: se pasa a su brillo medio.
    let detail = 1.0 - smoothstep(0.40, 1.2, px);
    let fine = 1.0 - smoothstep(0.03, 0.10, px);
    let bay = BAY[style];
    let storey = STOREY[style];
    let floors = max(floor((height - 0.5) / storey), 1.0);
    let cell = floor(vec2<f32>(in.uv.x / bay, y / storey));
    // Un número propio de cada muro: los cuatro lados no se repiten.
    let wall = floor(atan2(n.z, n.x) * 5.0) * 13.0 + hb * 91.0 + hc * 57.0;

    // ---------------------------------------------------------- material
    var albedo = base * (0.82 + 0.3 * grain.r);
    // Escurrimientos y mugre bajo aleros y cornisas.
    albedo *= 1.0 - 0.22 * smoothstep(0.35, 0.75, grain.g) * smoothstep(height - 2.5, height, y);
    if (style == 4u) {
        let row = floor(y / 0.078);
        let b = vec2<f32>(in.uv.x / 0.23 + 0.5 * (row - 2.0 * floor(row * 0.5)), y / 0.078);
        let mortar = max(step(0.94, fract(b.x)), step(0.84, fract(b.y)));
        let brick = base * (0.7 + 0.6 * hash21(floor(b)));
        albedo = mix(albedo, mix(brick, vec3<f32>(0.34, 0.32, 0.29), mortar), fine);
    } else if (style == 1u && (y > storey - 0.1 || gable)) {
        // Tablones de madera a partir del primer piso.
        let k = y / 0.17;
        albedo = vec3<f32>(0.20, 0.115, 0.06) * (0.6 + 0.5 * hash21(vec2<f32>(floor(k), wall)) + 0.25 * grain.b);
        albedo *= mix(1.0, 1.0 - 0.6 * step(0.88, fract(k)), fine);
    } else if (style == 3u) {
        let f = fract(y / storey) * storey;
        if (y > 0.5 && (f < 0.10 || f > storey - 0.16)) { albedo = mix(albedo, vec3<f32>(0.62, 0.59, 0.53), 0.7); }
        // Planta baja almohadillada.
        if (y < storey - 0.16) { albedo *= 1.0 - 0.3 * fine * step(0.93, fract(y / 0.45)); }
    } else if (style == 5u || style == 6u) {
        let joint = min(fract(y / storey) * storey, fract(in.uv.x / bay) * bay);
        albedo *= 1.0 - 0.35 * (1.0 - smoothstep(0.015, 0.03, joint)) * fine;
    }
    // Zócalo más oscuro y húmedo.
    albedo *= mix(0.55, 1.0, smoothstep(0.15, 0.55, y));
    o.albedo = albedo;
    o.emit = vec3<f32>(0.0);
    o.spec = vec3<f32>(0.0);
    if (gable || cell.x < 0.0 || cell.x >= bays || cell.y < 0.0 || cell.y >= floors) { return o; }

    // ------------------------------------------------------ hueco de ventana
    let col_h = hash21(vec2<f32>(cell.x * 3.1 + 5.0, wall));
    let p = vec2<f32>((fract(in.uv.x / bay) - 0.5) * bay, y - cell.y * storey);
    var half = WIN_HALF[style] * (0.9 + 0.2 * hb);
    var sill = WIN_SILL[style];
    var head = WIN_HEAD[style];
    if (style >= 6u) { half = WIN_HALF[style]; }
    let ground = cell.y < 0.5;
    var shop = false;
    var door = false;
    var blind = false;
    if (style == 2u || style == 0u) {
        // Baños y pasillos: ventanita; salas: ventanal.
        if (col_h > 0.82) { half = 0.32; sill = 1.25; }
        else if (col_h < 0.22 && ground) { half = min(half * 1.6, 1.4); }
    } else if (style == 3u || style == 4u) {
        if (col_h > 0.93) { blind = true; }
        if (ground && height > 8.5 && hc > 0.3) { shop = true; half = bay * 0.5 - 0.17; sill = 0.45; head = 2.75; }
    } else if (style == 5u) {
        if (col_h > 0.72) { half = 0.45; sill = 1.1; }
        else if (col_h < 0.35) { sill = 0.08; }
    }
    if (in.bays < 0.0 && ground && cell.x == floor(bays * (0.15 + 0.7 * hb))) {
        door = true; shop = false; blind = false;
        sill = 0.0;
        half = select(0.5, 0.95, style >= 3u);
        head = select(2.08, 2.55, style >= 3u);
    }
    let size = vec2<f32>(2.0 * half, head - sill);

    // ---------------------------------------------------------- quién está
    // Cada vivienda ocupa varios vanos: o no hay nadie, o unas cuantas
    // habitaciones encendidas con luces distintas.
    var group = 50.0;
    if (style == 3u) { group = 3.0; } else if (style == 4u || style == 5u) { group = 2.0; } else if (style == 6u) { group = 4.0; } else if (style == 7u) { group = 6.0; }
    let unit = vec2<f32>(floor((cell.x + floor(hc * 3.0)) / group) + cell.y * 17.0, wall + 3.0);
    let uh = hash21(unit);
    let uh2 = hash21(unit + 21.7);
    let id = cell + vec2<f32>(wall, hc * 43.0);
    let w1 = hash21(id + 3.1);
    let w2 = hash21(id + 11.9);
    let w3 = hash21(id + 29.3);
    var home = 0.42 + 0.34 * hc;             // viviendas con alguien despierto
    var rooms = 0.62;
    if (style >= 6u) { home = 0.16 + 0.22 * hc; rooms = 0.85; }
    if (style < 3u) { home = 0.85; rooms = 0.5; }
    if (dark) { home = 0.0; }
    let awake = uh < home;
    let lit = select(w1 < 0.025 && !dark, w1 < rooms, awake);
    // La mayoría son luces tenues; pocas, la sala bien iluminada.
    var power = 0.16 + 1.0 * pow(w2, 1.8);
    var tint = lamp_tint(fract(uh2 * 0.7 + w3 * 0.3));
    if (style >= 6u) { power = 0.35 + 0.35 * uh2; tint = mix(vec3<f32>(1.0, 0.86, 0.68), vec3<f32>(0.85, 0.95, 1.0), uh2); }
    let tv = awake && style < 6u && w3 > 0.91;
    if (tv) {
        let fl = 0.6 + 0.25 * sin(G.cam_pos.w * 3.1 + w1 * 40.0) + 0.15 * sin(G.cam_pos.w * 11.0 + w2 * 70.0);
        tint = vec3<f32>(0.35, 0.55, 1.0);
        power = 0.35 * fl;
    }
    let glow = tint * power * 4.2;

    // De lejos: promedio de todo lo anterior.
    let area = size.x * size.y / (bay * storey);
    let far_emit = mix(vec3<f32>(1.0, 0.62, 0.32), vec3<f32>(0.95, 0.9, 0.85), step(5.5, f32(style))) * home * rooms * area * 0.75;
    o.emit = far_emit * (1.0 - detail);
    if (blind || detail <= 0.0) { return o; }

    let half_t = half + 0.0;
    let q = vec2<f32>(p.x + half_t, p.y - sill);
    let inside = q.x > 0.0 && q.x < size.x && q.y > 0.0 && q.y < size.y;
    var near_albedo = albedo;
    var near_emit = vec3<f32>(0.0);

    if (!inside) {
        // Marco, repisa con nieve y contraventanas.
        let dx = abs(p.x) - half;
        let stone = vec3<f32>(0.55, 0.52, 0.47);
        if (style == 3u && dx < 0.15 && q.y > -0.12 && q.y < size.y + 0.2 && !shop) { near_albedo = stone * (0.8 + 0.3 * grain.r); }
        if (style == 4u && dx < 0.12 && q.y >= size.y && q.y < size.y + 0.24) { near_albedo = stone; }
        if (!door && style < 6u && dx < 0.09 && q.y < 0.0 && q.y > -0.09) { near_albedo = stone; }
        if (!door && style < 6u && dx < 0.07 && q.y < 0.0 && q.y > -0.035 && snowy > 0.5) { near_albedo = SNOW; }
        let has_shutters = (style == 1u || (style == 0u && hb > 0.3) || (style == 3u && hb > 0.6)) && !shop && !door && half > 0.4 && half < 0.8;
        if (has_shutters && dx > 0.02 && dx < half * 0.95 && q.y > 0.0 && q.y < size.y) {
            var paint = vec3<f32>(0.03, 0.10, 0.06);
            if (hc > 0.25) { paint = vec3<f32>(0.16, 0.035, 0.025); }
            if (hc > 0.5) { paint = vec3<f32>(0.10, 0.06, 0.035); }
            if (hc > 0.75) { paint = vec3<f32>(0.07, 0.11, 0.16); }
            let edge = min(min(dx - 0.02, half * 0.95 - dx), min(q.y, size.y - q.y));
            near_albedo = paint * mix(1.0, select(0.65 + 0.5 * fract(q.y / 0.07), 1.15, edge < 0.06), fine);
        }
        // Rótulo sobre los escaparates.
        if (shop && q.y > size.y + 0.08 && q.y < size.y + 0.5 && dx < 0.1) {
            let sign_h = hash21(vec2<f32>(unit.x, hb * 7.0));
            near_albedo = mix(vec3<f32>(0.08, 0.03, 0.02), vec3<f32>(0.03, 0.06, 0.08), sign_h);
            // Letras fingidas: manchas en una retícula, con huecos entre ellas.
            let lx = in.uv.x / 0.23;
            let dots = floor(vec2<f32>(fract(lx) * 5.0, (q.y - size.y) / 0.045));
            let ink = fract(lx) < 0.78 && hash21(dots + vec2<f32>(floor(lx) * 7.0, unit.y)) > 0.42 && hash21(vec2<f32>(floor(lx), hb)) > 0.2;
            if (sign_h > 0.55 && abs(q.y - size.y - 0.29) < 0.115 && ink) {
                near_emit = lamp_tint(fract(sign_h * 7.0)) * 1.1;
            }
        }
        // Farolito junto a la puerta.
        if (door && style < 3u) {
            let l = length(p - vec2<f32>(half + 0.28, 1.85));
            near_emit = vec3<f32>(1.0, 0.6, 0.28) * (6.0 * (1.0 - smoothstep(0.05, 0.08, l)) + 0.35 * exp(-l * 2.6)) * select(1.0, 0.0, dark);
        }
    } else {
        // El vidrio queda hundido en el muro: se ve el grueso del hueco.
        let t = vec3<f32>(-n.z, 0.0, n.x);
        let rd = vec3<f32>(dot(v, t), v.y, max(-dot(v, n), 0.02));
        let recess = select(0.13, 0.03, style >= 6u);
        let g = q + rd.xy / rd.z * recess;
        let on_glass = g.x > 0.0 && g.x < size.x && g.y > 0.0 && g.y < size.y;
        if (!on_glass) {
            near_albedo = albedo * 0.75 + 0.06;
            if (lit) { near_emit = glow * 0.06; }
        } else if (door && style < 3u) {
            // Puerta de tablas con su corona.
            near_albedo = mix(vec3<f32>(0.13, 0.03, 0.025), vec3<f32>(0.03, 0.08, 0.06), step(0.5, hc)) * (0.8 + 0.4 * step(0.08, fract(g.x / 0.17)));
            let r = length(g - vec2<f32>(size.x * 0.5, 1.45));
            if (r > 0.13 && r < 0.25) {
                near_albedo = vec3<f32>(0.02, 0.09, 0.03);
                if (hash21(floor(g * 22.0) + wall) > 0.8) { near_albedo = vec3<f32>(0.5, 0.02, 0.02); }
            }
        } else {
            // Bastidores de la ventana.
            var bars = 0.0;
            let e = min(min(g.x, size.x - g.x), min(g.y, size.y - g.y));
            let frame_w = select(0.065, 0.035, style >= 6u || shop);
            bars = step(e, frame_w);
            let cx = abs(g.x - size.x * 0.5);
            if (style < 2u || style == 3u) {
                if (size.x > 0.8) { bars = max(bars, step(cx, 0.04)); }
                let cross = select(0.62, 0.72, style == 3u) * size.y;
                bars = max(bars, step(abs(g.y - cross), 0.025));
                if (style == 1u) { bars = max(bars, step(abs(g.y - 0.3 * size.y), 0.018)); }
            } else if (style == 4u) {
                bars = max(bars, step(abs(g.y - size.y * 0.5), 0.035));
                bars = max(bars, step(cx, 0.016));
            } else if (style == 2u || style == 5u) {
                if (size.x > 1.2) { bars = max(bars, step(abs(g.x - size.x * select(0.5, 0.34, col_h > 0.5)), 0.035)); }
            } else if (style == 6u) {
                bars = max(bars, step(cx, 0.03));
            }
            if (shop) { bars = step(e, 0.05); }

            // Persianas enrollables y contraventanas cerradas: hueco ciego.
            let closed = !shop && !door && style < 6u && style != 4u && w3 < select(0.16, 0.06, lit);
            let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, -v), 0.0), 5.0);
            // Vidrio viejo: el reflejo se ondula un poco.
            let wob = (textureSampleLevel(noise_tex, rep_samp, g * 0.31 + id * 0.13, 0.0).rg - 0.5) * 0.10;
            let refl = reflect(v, normalize(n + t * wob.x + vec3<f32>(0.0, wob.y, 0.0)));
            let mirror = sample_sky(vec3<f32>(refl.x, abs(refl.y), refl.z)) * fres;
            let frame_col = select(vec3<f32>(0.55, 0.54, 0.50), vec3<f32>(0.13, 0.09, 0.06), hc > 0.62 || style >= 6u);
            if (closed) {
                near_albedo = mix(vec3<f32>(0.30, 0.29, 0.26), vec3<f32>(0.16, 0.11, 0.07), step(0.5, hb)) * mix(1.0, 0.6 + 0.5 * fract(g.y / 0.05), fine);
                // Se escapa una rendija de luz.
                if (lit && g.y < 0.035) { near_emit = glow * 0.8; }
            } else if (bars > 0.5) {
                near_albedo = frame_col;
                if (lit) { near_emit = glow * 0.035; }
            } else {
                // Lo que hay detrás del vidrio: cortinas, visillos, estores.
                var behind = vec3<f32>(0.0);
                var cloth = 0.0;       // cuánto tapa la tela
                var pass_l = 0.0;      // cuánta luz deja pasar
                let folds = 0.78 + 0.22 * sin(g.x * (38.0 + 20.0 * w2) + 2.0 * sin(g.x * 9.0 + w1 * 6.0));
                if (shop || door) {
                    cloth = 0.0;
                } else if (style >= 6u) {
                    if (w2 < 0.35 && g.y > size.y * (0.35 + w1)) { cloth = 1.0; pass_l = 0.3 * (0.7 + 0.3 * step(0.3, fract(g.y / 0.08))); }
                } else if (w3 < 0.34) {
                    // Cortinas recogidas a los lados.
                    let open = size.x * (0.16 + 0.16 * w1);
                    if (min(g.x, size.x - g.x) < open) { cloth = 1.0; pass_l = 0.34 * folds; }
                } else if (w3 < 0.60) {
                    // Visillo: difumina la habitación.
                    cloth = 0.72; pass_l = 0.60 * folds;
                } else if (w3 < 0.74) {
                    // Estor a media altura.
                    if (g.y > size.y * (0.25 + 0.6 * w1)) { cloth = 1.0; pass_l = 0.42; }
                } else if (w3 < 0.84) {
                    // Cortina gruesa corrida: casi no sale luz.
                    cloth = 1.0; pass_l = 0.13 * folds;
                }
                // Mancha de luz en la tela, más viva cerca de la lámpara.
                let spot = vec2<f32>(size.x * (0.2 + 0.6 * w2), size.y * (0.45 + 0.4 * w1));
                let hot = 0.45 + 0.9 * exp(-dot(g - spot, g - spot) * 1.1);
                if (shop || door) {
                    let sh = hash21(vec2<f32>(unit.x, hc * 31.0));
                    let on = select(sh < 0.45, true, door) && !dark;
                    if (on) { near_emit = room(g, size, rd, unit) * lamp_tint(0.4 + 0.6 * uh2) * select(2.2, 1.1, door); }
                    else { near_emit = vec3<f32>(0.03, 0.022, 0.014); }
                } else if (lit) {
                    behind = room(g, size, rd, id);
                    near_emit = glow * mix(behind, vec3<f32>(hot * pass_l), cloth);
                } else {
                    // Apagada: la tela clara se adivina; a veces llega algo de
                    // luz del pasillo o de la habitación de al lado.
                    near_emit = tint * select(0.0, 0.05 * power + 0.012, awake) * mix(0.6, 1.0, cloth * folds);
                }
                near_albedo = vec3<f32>(0.012) + vec3<f32>(0.16, 0.15, 0.13) * cloth * folds * select(1.0, 0.4, lit);
                // Serie de luces o arco de velas en algunas ventanas.
                if (awake && style < 6u && !shop && !door && w2 > 0.86) {
                    let k = floor(g.x / 0.11);
                    let arc = 0.12 + 0.34 * sqrt(max(1.0 - pow((g.x / size.x - 0.5) * 2.2, 2.0), 0.0));
                    let c = vec2<f32>((k + 0.5) * 0.11, arc);
                    near_emit += vec3<f32>(1.0, 0.66, 0.3) * 7.0 * (1.0 - smoothstep(0.018, 0.035, length(g - c))) * fine;
                }
                o.spec = mirror * detail;
            }
        }
    }
    o.albedo = mix(albedo, near_albedo, detail);
    o.emit = mix(far_emit, near_emit, detail);
    return o;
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
        let f = facade(in, albedo, n, v, snowy, grain);
        albedo = f.albedo;
        emit = f.emit;
        spec = f.spec;
        // Guirnalda del alero vista de lejos; de cerca son bombillas sueltas.
        let height = f32(in.seed.w) * 0.5;
        if ((in.seed.z & 1u) != 0u && (in.seed.z & 128u) == 0u) {
            let px = fwidth(in.uv.x) + fwidth(in.uv.y);
            let band = 1.0 - smoothstep(0.05, 0.12, abs(in.uv.y - (height - 0.3)));
            emit += vec3<f32>(1.0, 0.72, 0.38) * band * 0.4 * smoothstep(0.4, 1.2, px);
        }
        // Resplandor de la calle en la parte baja de las fachadas.
        extra = WARM * 0.22 * exp(-max(in.uv.y, 0.0) / 7.0);
    } else if (kind == ROOF) {
        let patchy = textureSampleLevel(noise_tex, rep_samp, world.xz / 31.0, 0.0);
        let cover = smoothstep(0.25, 0.6, n.y + (patchy.g - 0.5) * 0.35) * (0.86 + 0.14 * patchy.r);
        // Hiladas de tejas.
        let px = fwidth(world.y);
        let row = world.y / 0.17;
        albedo *= mix(1.0, 0.55 + 0.6 * fract(row), (1.0 - smoothstep(0.04, 0.12, px)) * step(n.y, 0.98));
        albedo = mix(albedo * (0.7 + 0.6 * grain.g), SNOW, cover * snowy);
        // Visto desde abajo es el entablado del alero.
        if (dot(n, v) > 0.0) { albedo = vec3<f32>(0.12, 0.075, 0.045); n = -n; }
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
    } else if (kind == MAGIC) {
        // La aldea del Polo: caramelo, vidrio encendido, hielo y juguetes.
        let which = in.seed.x;
        let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, -v), 0.0), 5.0);
        // En la Luna no hay faroles: solo el verde de las cúpulas.
        extra = select(WARM * 0.55, vec3<f32>(0.05, 0.50, 0.18), G.world.y > 1.5) * (0.55 + 0.45 * n.y);
        if (which == 0u) {
            // Rayas en diagonal, o en espiral alrededor de los postes.
            let k = select(in.uv.x * 1.1 + in.uv.y * 1.1, in.uv.x * 1.2 + in.uv.y * 1.6, in.seed.y == 1u);
            let aa = clamp(fwidth(k) * 1.2, 0.02, 0.5);
            let tri = abs(fract(k) - 0.5) * 2.0;
            albedo = mix(vec3<f32>(0.56, 0.02, 0.02), vec3<f32>(0.82, 0.80, 0.76), smoothstep(0.5 - aa, 0.5 + aa, tri));
            spec = sample_sky(reflect(v, n)) * fres * 0.6 + WARM * 0.25 * pow(max(dot(reflect(v, n), normalize(vec3<f32>(0.5, 0.7, 0.3))), 0.0), 30.0);
        } else if (which == 1u) {
            var pattern = 1.0;
            if (in.seed.z == 1u) {
                // Cúpula de cristal con nervios.
                let rib = min(abs(fract(in.uv.x * 0.55) - 0.5), abs(fract(in.uv.y * 0.8) - 0.5));
                pattern = 0.25 + 0.75 * smoothstep(0.02, 0.06, rib);
            }
            emit = albedo * f32(in.seed.y) / 255.0 * 5.0 * pattern * (0.75 + 0.25 * max(dot(n, -v), 0.0));
            albedo *= 0.3;
        } else if (which == 2u) {
            let sc = textureSampleLevel(noise_tex, rep_samp, world.xz / 3.1, 0.0);
            let marks = smoothstep(0.02, 0.0, abs(sc.r - 0.5)) + smoothstep(0.015, 0.0, abs(sc.g - 0.46));
            albedo = albedo * 0.35 + 0.25 * marks;
            spec = (sample_sky(vec3<f32>(reflect(v, n).x, abs(reflect(v, n).y), reflect(v, n).z)) + WARM * 0.08) * max(fres, 0.12);
        } else if (which == 5u) {
            // Tela a rayas que deja pasar la luz de dentro.
            if (in.seed.z == 1u) {
                let k = fract(in.uv.x) - 0.5;
                let aa = clamp(fwidth(in.uv.x), 0.01, 0.4);
                albedo = mix(vec3<f32>(0.62, 0.50, 0.34) * (0.35 + 0.65 * smoothstep(0.02, 0.2, max(albedo.r, max(albedo.g, albedo.b)))), albedo, smoothstep(0.25 - aa * 0.5, 0.25 + aa * 0.5, abs(k)));
            }
            albedo *= 0.75 + 0.5 * grain.g;
            if (dot(n, v) > 0.0) { n = -n; }
            extra *= 0.7;
            emit = (albedo + 0.02) * vec3<f32>(1.0, 0.52, 0.20) * f32(in.seed.y) / 255.0 * 1.7 * exp(-max(in.uv.y, 0.0) * 0.08);
        } else if (which == 6u) {
            let w1 = textureSampleLevel(noise_tex, rep_samp, world.xz / 9.0 + G.cam_pos.w * vec2<f32>(0.012, 0.007), 0.0).rg - 0.5;
            let w2 = textureSampleLevel(noise_tex, rep_samp, world.xz / 2.3 - G.cam_pos.w * vec2<f32>(0.02, 0.011), 0.0).ba - 0.5;
            let wn = normalize(vec3<f32>(w1.x * 0.07 + w2.x * 0.05, 1.0, w1.y * 0.07 + w2.y * 0.05));
            let refl = reflect(v, wn);
            let toward = vec3<f32>(refl.x, abs(refl.y), refl.z);
            let f = 0.03 + 0.97 * pow(1.0 - max(dot(wn, -v), 0.0), 5.0);
            // El cielo, la luna, la estrella y el fuego del campamento.
            spec = (sample_sky(toward) + moon_light(world.y) * 40.0 * pow(max(dot(toward, G.moon_dir.xyz), 0.0), 350.0)
                + vec3<f32>(1.0, 0.9, 0.7) * G.guide.w * 14.0 * pow(max(dot(toward, G.guide.xyz), 0.0), 900.0) + WARM * 0.05) * f;
            albedo *= 1.3;
            extra *= 0.6;
        } else {
            if (which == 4u) { spec = (sample_sky(reflect(v, n)) + WARM * 0.5 * pow(max(dot(reflect(v, n), vec3<f32>(0.3, 0.9, 0.3)), 0.0), 12.0)) * max(fres, 0.35); }
            // Papel de regalo con lunares.
            if (in.seed.y > 2u) {
                let q = fract(world.xz * 5.0 + world.y * 5.0) - 0.5;
                albedo = mix(albedo, vec3<f32>(0.75), 0.6 * (1.0 - smoothstep(0.18, 0.24, length(q))) * (1.0 - smoothstep(10.0, 40.0, dist)));
            }
            albedo = mix(albedo, SNOW, 0.0);
        }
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
