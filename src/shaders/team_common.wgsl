// Lo que comparten las mallas del tiro: huesos, faroles y su luz.
const BONES: u32 = 31u;
const BODIES: u32 = 10u;

struct Team {
    bones: array<mat4x4<f32>, 310>, // BODIES * BONES, ya relativas a la cámara
    info: array<vec4<f32>, 10>,     // y tinte, z semilla, w rebote
    lights: array<vec4<f32>, 3>,    // faroles y tablero: xyz relativo a la cámara, w intensidad
};
@group(1) @binding(0) var<uniform> U: Team;

struct Lit {
    light: vec3<f32>,
    spec: vec3<f32>,
};

// Luna, cielo y faroles sobre un punto; `furry` suaviza la luz como en el pelo.
fn team_light(rel: vec3<f32>, n: vec3<f32>, v: vec3<f32>, furry: f32) -> Lit {
    let world_y = rel.y + G.cam_pos.y;
    let moon = ship_light(world_y);
    let l = G.moon_dir.xyz;

    // Luz envolvente para el pelo, directa para lo duro.
    let ndl = mix(max(dot(n, l), 0.0), max(dot(n, l) * 0.65 + 0.35, 0.0), furry);
    let sky = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * (0.55 + 0.45 * (n.y * 0.5 + 0.5));
    var light = moon * ndl / PI + sky * 1.7;

    // Faroles del trineo: luz cálida que cae con la distancia.
    var spec = vec3<f32>(0.0);
    let warm = vec3<f32>(1.0, 0.52, 0.2);
    for (var i = 0; i < 3; i++) {
        let to = U.lights[i].xyz - rel;
        let d2 = dot(to, to);
        let ld = to / sqrt(d2);
        let fall = U.lights[i].w / (d2 + 0.15);
        light += warm * fall * mix(max(dot(n, ld), 0.0), max(dot(n, ld) * 0.6 + 0.4, 0.0), furry) / PI;
        spec += warm * fall * pow(max(dot(n, normalize(ld + v)), 0.0), 60.0) * 0.6;
    }
    spec += moon * pow(max(dot(n, normalize(l + v)), 0.0), 90.0) * 1.2;
    return Lit(light, spec);
}

// Luz de luna que devuelve la nieve de abajo; `k` 0 la apaga.
fn snow_bounce(rel: vec3<f32>, n: vec3<f32>, k: f32) -> vec3<f32> {
    return ship_light(rel.y + G.cam_pos.y) * k * (0.65 - 0.35 * n.y);
}

