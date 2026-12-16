// Mallas con esqueleto: renos (con pelaje por capas), trineo y correas.
const BONES: u32 = 25u;
const BODIES: u32 = 10u;
const MAX_FUR: f32 = 0.12;

struct Team {
    bones: array<mat4x4<f32>, 250>, // BODIES * BONES, ya relativas a la cámara
    info: array<vec4<f32>, 10>,     // x capas de pelo, y tinte, z semilla
    lights: array<vec4<f32>, 3>,    // faroles y tablero: xyz relativo a la cámara, w intensidad
    flow: vec4<f32>,                // hacia dónde se peina el pelo (viento + gravedad)
};
@group(1) @binding(0) var<uniform> U: Team;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) bind_pos: vec3<f32>,
    @location(3) color: vec3<f32>,
    @location(4) mat: vec3<f32>,      // brillo, emisión, largo del pelo (m)
    @location(5) shell: vec2<f32>,    // x altura 0..1 dentro del pelo, y tinte
};

@vertex
fn vs(@builtin(instance_index) inst: u32, @location(0) pos: vec3<f32>, @location(1) normal: vec4<f32>,
      @location(2) bones: vec4<u32>, @location(3) weights: vec4<f32>,
      @location(4) color: vec4<f32>, @location(5) mat: vec4<f32>) -> VsOut {
    let body = inst / 32u;
    let layer = inst % 32u;
    let base = body * BONES;
    let m = U.bones[base + bones.x] * weights.x + U.bones[base + bones.y] * weights.y
          + U.bones[base + bones.z] * weights.z + U.bones[base + bones.w] * weights.w;
    var p = (m * vec4<f32>(pos, 1.0)).xyz;
    let n = normalize((m * vec4<f32>(normal.xyz, 0.0)).xyz);

    let layers = U.info[body].x;
    let h = f32(layer) / max(layers, 1.0);
    let fur = mat.z * MAX_FUR;
    // Cada capa sale un poco más y se va acostando en la dirección del viento.
    p += (n * h + U.flow.xyz * h * h * 0.7) * fur;

    var o: VsOut;
    o.rel = p;
    o.pos = G.view_proj * vec4<f32>(p, 1.0);
    o.normal = n;
    o.bind_pos = pos;
    o.color = color.rgb * color.rgb; // se guardó con raíz cuadrada
    o.mat = vec3<f32>(mat.x, mat.y * 8.0, fur);
    o.shell = vec2<f32>(h, U.info[body].y);
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let h = in.shell.x;
    var albedo = in.color;
    var occl = 1.0;

    if (in.mat.z > 0.0005) {
        // Mechones: celdas 3D en la pose de reposo, así no "nadan" al moverse.
        let q = in.bind_pos * 170.0 + sin(in.bind_pos.yzx * 23.0) * 1.3;
        let cell = floor(q);
        let rnd = hash31(cell);
        let rnd2 = hash31(cell + 17.0);
        if (h > 0.0) {
            let jit = vec3<f32>(rnd, rnd2, hash31(cell + 41.0));
            let d = length(fract(q) - (0.3 + 0.4 * jit));
            if (d > 0.62 * (1.0 - h * 0.85) * (0.55 + 0.45 * rnd) || h > 0.45 + 0.55 * rnd2) { discard; }
        }
        // Raíz oscura, punta más clara y variación entre mechones.
        occl = 0.5 + 0.5 * h;
        albedo *= (0.72 + 0.5 * rnd) * mix(0.85, 1.25, h) * in.shell.y;
        let patch_n = textureSampleLevel(noise_tex, rep_samp, in.bind_pos.zy * 1.7 + in.bind_pos.x, 0.0).r;
        albedo *= 0.8 + 0.4 * patch_n;
    } else if (h > 0.0) {
        discard; // las partes sin pelo solo existen en la capa base
    }

    let n = normalize(in.normal);
    let v = normalize(-in.rel);
    let world_y = in.rel.y + G.cam_pos.y;
    let moon = moon_light(world_y);
    let l = G.moon_dir.xyz;

    // Luz envolvente para el pelo, directa para lo duro.
    let furry = step(0.0005, in.mat.z);
    let ndl = mix(max(dot(n, l), 0.0), max(dot(n, l) * 0.65 + 0.35, 0.0), furry);
    let sky = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * (0.55 + 0.45 * (n.y * 0.5 + 0.5));
    var light = moon * ndl / PI + sky * 1.7;

    // Faroles del trineo: luz cálida que cae con la distancia.
    var spec = vec3<f32>(0.0);
    let warm = vec3<f32>(1.0, 0.52, 0.2);
    for (var i = 0; i < 3; i++) {
        let to = U.lights[i].xyz - in.rel;
        let d2 = dot(to, to);
        let ld = to / sqrt(d2);
        let fall = U.lights[i].w / (d2 + 0.15);
        light += warm * fall * mix(max(dot(n, ld), 0.0), max(dot(n, ld) * 0.6 + 0.4, 0.0), furry) / PI;
        spec += warm * fall * pow(max(dot(n, normalize(ld + v)), 0.0), 60.0) * 0.6;
    }
    spec += moon * pow(max(dot(n, normalize(l + v)), 0.0), 90.0) * 1.2;
    // Reflejo del cielo en lo lustroso (laca, cascabeles, ojos).
    let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    spec += sample_sky(reflect(-v, n)) * fres * 1.5;

    var col = albedo * light * occl + spec * in.mat.x;
    // Contraluz de luna en el borde del pelaje.
    let rim = pow(1.0 - max(dot(n, v), 0.0), 3.0) * max(dot(l, -v) * 0.5 + 0.5, 0.0);
    col += moon * rim * 0.10 * furry * h * (albedo + 0.08);
    col += in.color * in.mat.y;
    return vec4<f32>(col, 1.0);
}
