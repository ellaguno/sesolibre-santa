// Cabecera común. El render es relativo a la cámara: las matrices no llevan
// traslación y los shaders restan `cam_pos` a las posiciones de mundo.
// Ejes: +X este, +Y arriba, -Z norte. Distancias de mundo en metros.
const PI: f32 = 3.14159265;

struct Globals {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    equ_to_world: mat4x4<f32>,   // ecuatorial J2000 -> mundo
    cam_pos: vec4<f32>,          // xyz posición, w tiempo (s)
    moon_dir: vec4<f32>,         // xyz hacia la luna, w exposición
    sun_dir: vec4<f32>,          // xyz hacia el sol, w radio angular de la luna (rad)
    resolution: vec4<f32>,       // xy píxeles, z cobertura de nubes, w pasos de nube
    wind: vec4<f32>,             // xy desplazamiento acumulado del viento (m), z nº de cuadro, w píxeles por radián
    cloud: vec4<f32>,            // x base, y cima de la capa de nubes (m), z altitud de la nieve (m), w calidez 0..1
    world: vec4<f32>,            // x radio del astro (m), y 0 Tierra 0.5 Oriente 1 Polo 2 Luna, z espacio 0..1, w cortinilla
    orb: vec4<f32>,              // xyz hacia el astro del cielo (Luna, o Tierra desde la Luna), w distancia en radios suyos
    planet: vec4<f32>,           // xyz centro de la Tierra respecto a la cámara, en radios
    site: vec4<f32>,             // x latitud, y longitud (rad), z aurora
    guide: vec4<f32>,            // xyz hacia la estrella de los Reyes, w cuánto brilla
};

@group(0) @binding(0) var<uniform> G: Globals;
@group(0) @binding(1) var trans_lut: texture_2d<f32>;
@group(0) @binding(2) var skyview_lut: texture_2d<f32>;
@group(0) @binding(3) var lut_samp: sampler; // lineal; repite en U, recorta en V
@group(0) @binding(4) var noise_tex: texture_2d<f32>; // ruido repetible, 4 octavas en RGBA
@group(0) @binding(5) var rep_samp: sampler;         // lineal, repite

// Irradiancia de la luna llena = 1 (unidad de luz de toda la escena), con un
// tinte frío leve: convención de "noche azul" del cine.
const MOON_E: vec3<f32> = vec3<f32>(0.64, 0.79, 1.0);

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn hash31(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn fullscreen(i: u32) -> vec2<f32> {
    return vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
}

fn view_dir(ndc: vec2<f32>) -> vec3<f32> {
    let h = G.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    return normalize(h.xyz / h.w);
}

// ---------------------------------------------------------------- atmósfera
// Modelo de Hillaire (2020), en kilómetros.
const R_GROUND: f32 = 6360.0;
const R_TOP: f32 = 6460.0;
const RAYLEIGH: vec3<f32> = vec3<f32>(5.802e-3, 13.558e-3, 33.1e-3);
const MIE_SCAT: f32 = 3.996e-3;
const MIE_ABS: f32 = 4.4e-3;
const OZONE: vec3<f32> = vec3<f32>(0.650e-3, 1.881e-3, 0.085e-3);

struct Medium {
    scat_r: vec3<f32>,
    scat_m: f32,
    ext: vec3<f32>,
};

fn medium(h_in: f32) -> Medium {
    let h = max(h_in, 0.0);
    let dm = exp(-h / 1.2);
    var m: Medium;
    m.scat_r = RAYLEIGH * exp(-h / 8.0);
    m.scat_m = MIE_SCAT * dm;
    m.ext = m.scat_r + vec3<f32>((MIE_SCAT + MIE_ABS) * dm) + OZONE * max(0.0, 1.0 - abs(h - 25.0) / 15.0);
    return m;
}

// Distancia a la esfera centrada en el origen; negativa si no hay cruce.
// `far` elige la salida en lugar de la entrada.
fn ray_sphere(ro: vec3<f32>, rd: vec3<f32>, rad: f32, far: bool) -> f32 {
    let b = dot(ro, rd);
    let disc = b * b - (dot(ro, ro) - rad * rad);
    if (disc < 0.0) { return -1.0; }
    let s = sqrt(disc);
    return select(-b - s, -b + s, far);
}

fn cam_radius() -> f32 {
    return R_GROUND + clamp(G.cam_pos.y, 2.0, 99000.0) * 0.001;
}

fn transmittance(r: f32, mu: f32) -> vec3<f32> {
    let u = clamp(mu * 0.5 + 0.5, 0.002, 0.998);
    let v = sqrt(clamp((r - R_GROUND) / (R_TOP - R_GROUND), 0.0, 1.0));
    return textureSampleLevel(trans_lut, lut_samp, vec2<f32>(u, v), 0.0).rgb;
}

// Luz de luna que llega a una altura dada (m) sobre el terreno.
fn moon_light(height_m: f32) -> vec3<f32> {
    let l = G.moon_dir.xyz;
    if (G.world.y > 1.5) { return vec3<f32>(5.6, 5.3, 4.9); } // luz del Sol, sin aire
    let vis = smoothstep(-0.03, 0.02, l.y);
    return MOON_E * transmittance(R_GROUND + max(height_m, 0.0) * 0.001, l.y) * vis;
}

// La que recibe el trineo: en el viaje va a contraluz, y el sol de la Luna lo
// alcanza poco a poco al bajar.
fn ship_light(height_m: f32) -> vec3<f32> {
    return moon_light(height_m) * (1.0 - G.world.z * step(1.5, G.world.y));
}

// Radiancia del cielo en una dirección, desde la altura de la cámara.
fn sample_sky(dir: vec3<f32>) -> vec3<f32> {
    if (G.world.y > 1.5) { return vec3<f32>(0.010, 0.0105, 0.012); }
    let dip = acos(R_GROUND / cam_radius());
    let el = asin(clamp(dir.y, -1.0, 1.0)) + dip;
    let c = sign(el) * sqrt(min(abs(el) / (PI * 0.5), 1.0));
    let u = atan2(dir.z, dir.x) / (2.0 * PI);
    return textureSampleLevel(skyview_lut, lut_samp, vec2<f32>(fract(u), clamp(c * 0.5 + 0.5, 0.005, 0.995)), 0.0).rgb * (1.0 - G.world.z) + vec3<f32>(0.016, 0.020, 0.028) * G.world.z;
}

// ---------------------------------------------------------------- mundo
// Cuánta nieve aguanta a una altitud: 0.5 justo en la línea de nieve del mes.
// `vary` (-0.5..0.5) rompe el borde.
fn snow_amount(height_m: f32, vary: f32) -> f32 {
    return clamp(0.5 + (height_m - G.cloud.z) / 500.0 + vary, 0.0, 1.0);
}

// Curvatura terrestre sobre posiciones relativas a la cámara: lo lejano se
// hunde bajo el horizonte.
fn curve(rel: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(rel.x, rel.y - dot(rel.xz, rel.xz) / (2.0 * G.world.x), rel.z);
}

// Perspectiva aérea: bruma que se adelgaza con la altura, integrada de forma
// analítica a lo largo del rayo cámara -> punto.
fn aerial(col: vec3<f32>, rel: vec3<f32>) -> vec3<f32> {
    if (G.world.y > 1.5) { return col; }
    let dist = length(rel);
    const H: f32 = 1400.0;
    let h0 = G.cam_pos.y;
    let dh = rel.y;
    var avg = exp(-h0 / H);
    if (abs(dh) > 1.0) { avg = H * (exp(-h0 / H) - exp(-(h0 + dh) / H)) / dh; }
    let od = dist * (avg / 30000.0 + 1.0 / 190000.0);
    let t = exp(-od);
    let dir = normalize(vec3<f32>(rel.x, max(rel.y, 0.03 * dist), rel.z));
    return col * t + sample_sky(dir) * (1.0 - t);
}

struct TileU {
    offset: vec4<f32>,  // xyz centro de la tesela relativo a la cámara, w lado (m)
    params: vec4<f32>,  // x alcance de los árboles (m), y nivel de zoom
};

// Charcos de luz de la aldea del Polo: los bastones de la avenida y de la
// plaza, el árbol gigante y los talleres.
fn lamp_pool(d: vec2<f32>, h: f32) -> f32 {
    let r2 = dot(d, d) + h * h;
    return h / (r2 * sqrt(r2));
}

fn village_light(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let p = world.xz - vec2<f32>(-58.0, 0.0);
    let r = length(p);
    if (r > 400.0) { return vec3<f32>(0.0); }
    var w = 0.0;
    // Seis pares de bastones a lo largo de la avenida.
    let k = clamp(round((p.x - 13.0) / 7.2), 0.0, 5.0);
    for (var i = -1.0; i <= 1.0; i += 1.0) {
        let x = 13.0 + (k + i) * 7.2;
        if (x < 12.0 || x > 50.0) { continue; }
        w += lamp_pool(vec2<f32>(p.x - x, abs(p.y) - 4.5), 3.2);
    }
    // Dieciocho en la plaza, menos los que tapan el taller y la avenida.
    let a = round(atan2(p.y, p.x) * 18.0 / (2.0 * PI)) * 2.0 * PI / 18.0;
    let d = vec2<f32>(cos(a), sin(a));
    if (d.x < 0.93 && d.x > -0.9) { w += lamp_pool(p - d * 25.9, 3.2); }
    // El árbol ilumina toda la plaza, y las casas su entorno.
    // En Oriente, en su lugar, la hoguera que tiembla.
    let fire = select(1.0, 1.15 + 0.12 * sin(G.cam_pos.w * 7.3) + 0.08 * sin(G.cam_pos.w * 17.1), G.world.y == 0.5);
    let tree = 30.0 * lamp_pool(p, 11.0) * fire;
    let homes = 0.012 * exp(-pow((r - 84.0) / 22.0, 2.0)) + 0.02 * exp(-dot(p + vec2<f32>(36.0, 0.0), p + vec2<f32>(36.0, 0.0)) / 900.0);
    return (vec3<f32>(1.0, 0.60, 0.28) * (w * 2.6 + homes * 2.0) + vec3<f32>(1.0, 0.72, 0.50) * tree * 0.5) * (0.4 + 0.6 * n.y);
}
