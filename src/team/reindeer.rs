//! Reno: esqueleto, cuerpo modelado por SDF, astas, arnés y animación.
//!
//! Pose de reposo: de pie, mirando hacia -Z, pezuñas en y = 0. Medidas en metros
//! (alzada ≈ 1.15 m, como un reno macho grande).

use glam::{Mat4, Quat, Vec3};

use super::sdf::{self, ball, tube, Material, Prim, Shape, SkinVertex};

pub const BONES: usize = 25;

// Índices de hueso.
const HIPS: usize = 0;
const SPINE1: usize = 1;
const SPINE2: usize = 2;
const NECK1: usize = 3;
const NECK2: usize = 4;
const HEAD: usize = 5;
const EAR_L: usize = 6;
const EAR_R: usize = 7;
const TAIL: usize = 8;
/// Patas: cuatro huesos seguidos (brazo/muslo, antebrazo/pierna, caña, pezuña).
const FRONT_L: usize = 9;
const FRONT_R: usize = 13;
const HIND_L: usize = 17;
const HIND_R: usize = 21;

const SIDE: f32 = 0.17;

/// (padre, posición de la articulación en reposo).
fn skeleton() -> [(Option<usize>, Vec3); BONES] {
    let v = Vec3::new;
    let mut b = [(None, Vec3::ZERO); BONES];
    b[HIPS] = (None, v(0.0, 1.08, 0.55));
    b[SPINE1] = (Some(HIPS), v(0.0, 1.10, 0.15));
    b[SPINE2] = (Some(SPINE1), v(0.0, 1.12, -0.30));
    b[NECK1] = (Some(SPINE2), v(0.0, 1.16, -0.58));
    b[NECK2] = (Some(NECK1), v(0.0, 1.40, -0.85));
    b[HEAD] = (Some(NECK2), v(0.0, 1.58, -1.00));
    b[EAR_L] = (Some(HEAD), v(0.09, 1.66, -0.97));
    b[EAR_R] = (Some(HEAD), v(-0.09, 1.66, -0.97));
    b[TAIL] = (Some(HIPS), v(0.0, 1.12, 0.92));
    for (first, sx) in [(FRONT_L, 1.0), (FRONT_R, -1.0)] {
        b[first] = (Some(SPINE2), v(SIDE * sx, 1.00, -0.42));
        b[first + 1] = (Some(first), v(SIDE * sx, 0.72, -0.34));
        b[first + 2] = (Some(first + 1), v(SIDE * sx, 0.40, -0.40));
        b[first + 3] = (Some(first + 2), v(SIDE * sx, 0.10, -0.40));
    }
    for (first, sx) in [(HIND_L, 1.0), (HIND_R, -1.0)] {
        b[first] = (Some(HIPS), v(0.16 * sx, 1.02, 0.62));
        b[first + 1] = (Some(first), v(SIDE * sx, 0.70, 0.48));
        b[first + 2] = (Some(first + 1), v(SIDE * sx, 0.42, 0.74));
        b[first + 3] = (Some(first + 2), v(SIDE * sx, 0.10, 0.68));
    }
    b
}

fn cone(tag: usize, k: f32, a: Vec3, b: Vec3, ra: f32, rb: f32) -> Prim {
    Prim { shape: Shape::Cone { a, b, ra, rb }, k, tag }
}

fn body_prims() -> Vec<Prim> {
    let v = Vec3::new;
    let mut p = vec![
        // Tronco: grupa, barril, pecho, cruz.
        cone(HIPS, 0.0, v(0.0, 1.05, 0.72), v(0.0, 1.08, 0.35), 0.235, 0.27),
        cone(SPINE1, 0.08, v(0.0, 1.04, 0.35), v(0.0, 1.02, -0.15), 0.27, 0.29),
        cone(SPINE2, 0.08, v(0.0, 1.02, -0.15), v(0.0, 1.06, -0.48), 0.29, 0.245),
        cone(SPINE2, 0.10, v(0.0, 1.23, -0.36), v(0.0, 1.23, -0.36), 0.13, 0.13),
        cone(SPINE2, 0.08, v(0.0, 0.98, -0.54), v(0.0, 0.98, -0.54), 0.185, 0.185),
        // Cuello y cabeza.
        cone(NECK1, 0.09, v(0.0, 1.12, -0.55), v(0.0, 1.38, -0.84), 0.175, 0.12),
        cone(NECK2, 0.05, v(0.0, 1.38, -0.84), v(0.0, 1.56, -0.98), 0.12, 0.105),
        cone(HEAD, 0.04, v(0.0, 1.60, -1.02), v(0.0, 1.53, -1.20), 0.105, 0.075),
        cone(HEAD, 0.03, v(0.0, 1.53, -1.20), v(0.0, 1.475, -1.36), 0.075, 0.058),
        cone(HEAD, 0.03, v(0.0, 1.50, -1.05), v(0.0, 1.44, -1.30), 0.06, 0.04),
        cone(HEAD, 0.015, v(0.0, 1.478, -1.405), v(0.0, 1.478, -1.405), 0.036, 0.036),
        cone(TAIL, 0.03, v(0.0, 1.14, 0.90), v(0.0, 1.02, 1.02), 0.055, 0.03),
    ];
    for sx in [1.0f32, -1.0] {
        let (ear, front, hind) = if sx > 0.0 { (EAR_L, FRONT_L, HIND_L) } else { (EAR_R, FRONT_R, HIND_R) };
        let s = SIDE * sx;
        p.extend([
            // Ojos (unión dura: sobresalen) y orejas.
            cone(HEAD, 0.0, v(0.086 * sx, 1.60, -1.10), v(0.086 * sx, 1.60, -1.10), 0.022, 0.022),
            cone(ear, 0.02, v(0.085 * sx, 1.65, -0.97), v(0.20 * sx, 1.74, -0.93), 0.036, 0.013),
            // Pata delantera.
            cone(front, 0.07, v(0.16 * sx, 1.02, -0.42), v(s, 0.74, -0.35), 0.12, 0.075),
            cone(front + 1, 0.04, v(s, 0.74, -0.35), v(s, 0.40, -0.40), 0.07, 0.04),
            cone(front + 1, 0.02, v(s, 0.40, -0.40), v(s, 0.40, -0.40), 0.046, 0.046),
            cone(front + 2, 0.02, v(s, 0.40, -0.40), v(s, 0.11, -0.40), 0.033, 0.03),
            cone(front + 2, 0.02, v(s, 0.10, -0.40), v(s, 0.10, -0.40), 0.04, 0.04),
            cone(front + 3, 0.02, v(s, 0.10, -0.40), v(s, 0.035, -0.45), 0.038, 0.052),
            // Pata trasera.
            cone(hind, 0.08, v(0.15 * sx, 1.04, 0.60), v(s, 0.72, 0.50), 0.15, 0.085),
            cone(hind + 1, 0.04, v(s, 0.72, 0.50), v(s, 0.43, 0.74), 0.08, 0.04),
            cone(hind + 1, 0.02, v(s, 0.43, 0.74), v(s, 0.43, 0.74), 0.046, 0.046),
            cone(hind + 2, 0.02, v(s, 0.43, 0.74), v(s, 0.11, 0.68), 0.035, 0.03),
            cone(hind + 2, 0.02, v(s, 0.10, 0.68), v(s, 0.10, 0.68), 0.04, 0.04),
            cone(hind + 3, 0.02, v(s, 0.10, 0.68), v(s, 0.035, 0.63), 0.038, 0.052),
        ]);
    }
    p
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Color y pelo de un punto de la piel según la zona del cuerpo.
fn coat(p: Vec3, bone: usize) -> Material {
    let v = Vec3::new;
    let cream = v(0.72, 0.67, 0.58);
    let dark = v(0.14, 0.105, 0.08);
    // Lomo oscuro que aclara hacia el vientre.
    let mut color = v(0.36, 0.27, 0.19).lerp(v(0.21, 0.155, 0.115), smoothstep(1.0, 1.28, p.y));
    let mut fur = 0.036;
    let mut gloss = 0.0;
    match bone {
        NECK1 | NECK2 => {
            // Melena clara del cuello, más larga por debajo.
            color = cream.lerp(color, smoothstep(1.30, 1.55, p.y) * 0.5);
            fur = 0.075 + 0.045 * (1.0 - smoothstep(1.05, 1.35, p.y));
        }
        HEAD => {
            fur = 0.012;
            color = v(0.30, 0.225, 0.165).lerp(dark, smoothstep(-1.22, -1.36, p.z));
            color = color.lerp(cream * 0.8, smoothstep(-1.30, -1.38, p.z) * smoothstep(1.47, 1.44, p.y));
            if (v(p.x.abs(), p.y, p.z) - v(0.086, 1.60, -1.10)).length() < 0.021 {
                return Material { color: v(0.006, 0.005, 0.004), gloss: 1.0, emissive: 0.0, fur: 0.0 };
            }
            if (p - v(0.0, 1.478, -1.405)).length() < 0.034 {
                return Material { color: v(0.012, 0.01, 0.01), gloss: 0.7, emissive: 0.0, fur: 0.0 };
            }
        }
        EAR_L | EAR_R => {
            fur = 0.009;
            color = v(0.27, 0.20, 0.15);
        }
        TAIL => {
            fur = 0.05;
            color = cream;
        }
        HIPS | SPINE1 | SPINE2 => {
            // Pecho y espejo caudal claros.
            let chest = smoothstep(-0.40, -0.56, p.z) * smoothstep(1.15, 0.95, p.y);
            let rump = smoothstep(0.80, 0.92, p.z) * smoothstep(0.85, 1.0, p.y);
            color = color.lerp(cream, chest.max(rump));
            fur += 0.04 * chest;
        }
        _ => {
            // Patas oscuras con "calcetín" claro y pezuña negra y lustrosa.
            let upper = smoothstep(0.55, 0.85, p.y);
            color = dark.lerp(color, upper);
            fur = 0.011 + 0.022 * upper;
            color = color.lerp(cream * 0.85, smoothstep(0.22, 0.14, p.y));
            if p.y < 0.085 {
                color = v(0.012, 0.011, 0.01);
                fur = 0.0;
                gloss = 0.22;
            }
        }
    }
    Material { color, gloss, emissive: 0.0, fur }
}

pub struct Model {
    pub verts: Vec<SkinVertex>,
    pub indices: Vec<u32>,
    /// Los primeros `furred` índices son el cuerpo con pelo; el resto, astas y arnés.
    pub furred: u32,
    /// Desde este índice hasta el final: cuerpo con malla gruesa.
    pub coarse: u32,
    bind: [(Option<usize>, Vec3); BONES],
}

pub fn build() -> Model {
    let prims = body_prims();
    let (mut verts, mut indices) = (Vec::new(), Vec::new());
    skin_mesh(&prims, 0.015, &mut verts, &mut indices);
    let furred = indices.len() as u32;
    hard_parts(&mut verts, &mut indices);
    // El pelo se dibuja muchas veces: en tiempo real basta una malla más gruesa.
    let coarse = indices.len() as u32;
    skin_mesh(&prims, 0.025, &mut verts, &mut indices);
    Model { verts, furred, coarse, indices, bind: skeleton() }
}

/// Malla del cuerpo con pesos de piel, añadida a las listas.
fn skin_mesh(prims: &[sdf::Prim], cell: f32, verts: &mut Vec<SkinVertex>, indices: &mut Vec<u32>) {
    let raw = sdf::mesh(prims, Vec3::new(-0.42, -0.02, -1.5), Vec3::new(0.42, 1.82, 1.1), cell, Some(0.0));
    let first = verts.len() as u32;
    for (&p, &n) in raw.pos.iter().zip(&raw.normal) {
        // Pesos de piel: cada primitiva "tira" hacia su hueso según lo cerca
        // que queda; las zonas fundidas entre dos primitivas se reparten solas.
        let mut w = [0f32; BONES];
        for prim in prims {
            w[prim.tag] += (-prim.distance(p).max(0.0) / 0.03).exp();
        }
        let mut order: Vec<usize> = (0..BONES).collect();
        order.sort_by(|a, b| w[*b].total_cmp(&w[*a]));
        let total: f32 = order[..4].iter().map(|i| w[*i]).sum();
        let mut bones = [0u8; 4];
        let mut weights = [0u8; 4];
        let mut left = 255i32;
        for (slot, &i) in order[..4].iter().enumerate() {
            bones[slot] = i as u8;
            let q = if slot == 3 { left } else { ((w[i] / total * 255.0).round() as i32).min(left) };
            weights[slot] = q as u8;
            left -= q;
        }
        weights[0] += left.max(0) as u8;
        verts.push(sdf::vertex(p, n, bones, weights, &coat(p, order[0])));
    }
    indices.extend(raw.tris.iter().flatten().map(|i| i + first));
}

/// Astas y arnés: tubos rígidos a un hueso, sin pelo.
fn hard_parts(verts: &mut Vec<SkinVertex>, idx: &mut Vec<u32>) {
    let v = Vec3::new;
    let antler = Material { color: v(0.55, 0.47, 0.36), gloss: 0.25, emissive: 0.0, fur: 0.0 };
    let leather = Material { color: v(0.42, 0.03, 0.025), gloss: 0.35, emissive: 0.0, fur: 0.0 };
    let gold = Material { color: v(0.62, 0.42, 0.10), gloss: 0.9, emissive: 0.0, fur: 0.0 };

    // Astas: viga principal que sube hacia atrás y vuelve al frente, candiles
    // de la frente (la "pala" típica del reno), del medio, traseros y corona.
    for sx in [1.0f32, -1.0] {
        let m = |x: f32, y: f32, z: f32| v(x * sx, y, z);
        let branches: [(&[Vec3], f32, f32); 8] = [
            (&[m(0.055, 1.655, -1.03), m(0.12, 1.80, -0.95), m(0.22, 1.98, -0.84), m(0.31, 2.18, -0.80), m(0.35, 2.36, -0.90), m(0.33, 2.50, -1.06), m(0.28, 2.58, -1.22)], 0.024, 0.011),
            (&[m(0.065, 1.69, -1.03), m(0.06, 1.76, -1.17), m(0.035, 1.84, -1.30), m(0.03, 1.94, -1.36)], 0.017, 0.008),
            (&[m(0.035, 1.84, -1.30), m(0.07, 1.87, -1.40)], 0.011, 0.006),
            (&[m(0.12, 1.80, -0.95), m(0.19, 1.90, -1.12), m(0.21, 2.02, -1.24)], 0.015, 0.007),
            (&[m(0.31, 2.18, -0.80), m(0.38, 2.28, -0.62), m(0.40, 2.40, -0.54)], 0.014, 0.006),
            (&[m(0.35, 2.36, -0.90), m(0.43, 2.50, -0.84), m(0.46, 2.62, -0.86)], 0.012, 0.006),
            (&[m(0.33, 2.50, -1.06), m(0.39, 2.64, -1.08), m(0.41, 2.74, -1.14)], 0.011, 0.005),
            (&[m(0.28, 2.58, -1.22), m(0.25, 2.70, -1.32)], 0.010, 0.005),
        ];
        for (path, r0, r1) in branches {
            // Suavizar la polilínea (Catmull-Rom) para que no se vean codos.
            let mut smooth = Vec::new();
            for i in 0..path.len() - 1 {
                let p0 = path[i.saturating_sub(1)];
                let (p1, p2) = (path[i], path[i + 1]);
                let p3 = path[(i + 2).min(path.len() - 1)];
                for s in 0..4 {
                    let t = s as f32 / 4.0;
                    smooth.push(0.5 * ((2.0 * p1) + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t));
                }
            }
            smooth.push(*path.last().unwrap());
            let n = smooth.len() as f32 - 1.0;
            let radii: Vec<f32> = (0..smooth.len()).map(|i| r0 + (r1 - r0) * (i as f32 / n)).collect();
            tube(verts, idx, &smooth, &radii, 6, false, HEAD as u8, &antler);
        }
    }

    // Collar y cincha de cuero rojo, unidos por una correa sobre el lomo.
    let ring = |center: Vec3, axis: Vec3, rx: f32, ry: f32| -> Vec<Vec3> {
        let u = axis.cross(Vec3::Y).normalize();
        let w = u.cross(axis).normalize();
        (0..20).map(|i| i as f32 / 20.0 * std::f32::consts::TAU).map(|a| center + u * a.cos() * rx + w * a.sin() * ry).collect()
    };
    let neck_axis = v(0.0, 0.26, -0.29).normalize();
    let collar = ring(v(0.0, 1.17, -0.60), neck_axis, 0.225, 0.235);
    tube(verts, idx, &collar, &[0.028], 6, true, NECK1 as u8, &leather);
    let girth = ring(v(0.0, 1.03, -0.22), Vec3::Z, 0.335, 0.335);
    tube(verts, idx, &girth, &[0.024], 6, true, SPINE2 as u8, &leather);
    tube(verts, idx, &[v(0.0, 1.39, -0.52), v(0.0, 1.385, -0.36), v(0.0, 1.365, -0.22)], &[0.018], 6, false, SPINE2 as u8, &leather);
    // Cascabeles dorados.
    for i in [11, 13, 15, 17, 19] {
        ball(verts, idx, collar[i] + (collar[i] - v(0.0, 1.17, -0.60)).normalize() * 0.045, 0.028, NECK1 as u8, &gold);
    }
    for i in [1, 9, 4, 6] {
        ball(verts, idx, girth[i] + (girth[i] - v(0.0, 1.03, -0.22)).normalize() * 0.04, 0.022, SPINE2 as u8, &gold);
    }
}

/// Puntos de enganche, en la pose de reposo y con su hueso.
pub const HITCH: (usize, Vec3) = (SPINE2, Vec3::new(0.0, 1.40, -0.22));
pub const COLLAR_TOP: (usize, Vec3) = (NECK1, Vec3::new(0.0, 1.37, -0.50));

/// Ruido suave 1D en -1..1.
fn wander(t: f32, seed: f32) -> f32 {
    let h = |i: f32| ((i * 127.1 + seed * 311.7).sin() * 43_758.547).fract();
    let (i, f) = (t.floor(), t.fract());
    let u = f * f * (3.0 - 2.0 * f);
    (h(i) + (h(i + 1.0) - h(i)) * u) * 2.0
}

pub struct Gait {
    /// Fase del ciclo de galope, 0..1.
    pub phase: f32,
    /// 0 = planeo relajado, 1 = galope a fondo.
    pub effort: f32,
    /// 0 = parado, 1 = zancada completa.
    pub stride: f32,
    pub time: f32,
    /// Semilla de este reno: desfasa sus gestos de los demás.
    pub seed: f32,
}

impl Model {
    /// Matrices de piel (modelo -> modelo deformado) para un instante del galope.
    pub fn pose(&self, g: &Gait) -> [Mat4; BONES] {
        let (rot, bob) = motion(g);
        skin(&self.bind, &rot, bob)
    }
}

/// Giro de cada hueso y vaivén del cuerpo en un instante del galope.
///
/// Una rotación positiva en X lleva hacia adelante un miembro que cuelga,
/// y levanta el frente de la columna.
pub fn motion(g: &Gait) -> ([Quat; BONES], Vec3) {
    use std::f32::consts::TAU;
    let mut rot = [Quat::IDENTITY; BONES];
    let amp = (0.55 + 0.45 * g.effort) * g.stride;
    let hind = (g.phase * TAU).sin();
    let hind_late = (g.phase * TAU - 0.9).sin();

    // Patas. Galope transverso: las traseras casi juntas, las delanteras
    // medio ciclo después. Cada pata se recoge mientras avanza.
    let leg = |first: usize, offset: f32, front: bool, rot: &mut [Quat; BONES]| {
        let a = (g.phase - offset) * TAU;
        let swing = a.sin();
        let fold = a.cos().max(0.0).powf(1.3);
        let (upper, mid, lower, hoof) = if front {
            (0.08 + 0.52 * swing, 0.12 + 0.85 * fold, -(0.10 + 1.45 * fold), -0.15 - 0.85 * fold + 0.35 * (-a.cos()).max(0.0))
        } else {
            (-0.04 + 0.55 * swing, -(0.10 + 0.90 * fold), 0.12 + 1.20 * fold, -(0.25 + 0.80 * fold) + 0.3 * (-a.cos()).max(0.0))
        };
        for (i, angle) in [upper, mid, lower, hoof].into_iter().enumerate() {
            rot[first + i] = Quat::from_rotation_x(angle * amp);
        }
    };
    leg(HIND_L, 0.0, false, &mut rot);
    leg(HIND_R, 0.08, false, &mut rot);
    leg(FRONT_L, 0.47, true, &mut rot);
    leg(FRONT_R, 0.56, true, &mut rot);

    // Columna: se arquea cuando las traseras entran bajo el cuerpo y se
    // estira en la suspensión. El cuello y la cabeza compensan.
    rot[HIPS] = Quat::from_rotation_x(0.06 * amp * hind_late);
    rot[SPINE1] = Quat::from_rotation_x(-0.10 * amp * hind);
    rot[SPINE2] = Quat::from_rotation_x(-0.08 * amp * hind);
    let look_yaw = 0.22 * wander(g.time * 0.23, g.seed);
    let look_pitch = 0.10 * wander(g.time * 0.31, g.seed + 9.0);
    rot[NECK1] = Quat::from_rotation_y(look_yaw * 0.4) * Quat::from_rotation_x(-0.10 + 0.13 * amp * hind + look_pitch * 0.5);
    rot[NECK2] = Quat::from_rotation_y(look_yaw * 0.4) * Quat::from_rotation_x(0.09 * amp * hind_late);
    rot[HEAD] = Quat::from_rotation_y(look_yaw * 0.5)
        * Quat::from_rotation_z(0.08 * wander(g.time * 0.4, g.seed + 3.0))
        * Quat::from_rotation_x(-0.10 * amp * hind_late + look_pitch);
    rot[TAIL] = Quat::from_rotation_x(0.5 + 0.35 * hind_late + 0.2 * wander(g.time * 1.3, g.seed + 5.0));
    // Orejas: giran y dan sacudidas sueltas.
    for (ear, s) in [(EAR_L, 1.0), (EAR_R, -1.0)] {
        let flick = wander(g.time * 0.9, g.seed + 20.0 * s).max(0.55) - 0.55;
        rot[ear] = Quat::from_rotation_z(s * (0.25 * wander(g.time * 0.5, g.seed + 13.0 * s) - 1.6 * flick)) * Quat::from_rotation_y(s * 0.3 * hind_late * amp);
    }

    // Todo el cuerpo sube y baja y cabecea con el ciclo.
    let bob = Vec3::new(0.0, 0.07 * amp * (g.phase * TAU - 1.2).sin() + 0.02 * (g.time * 0.7 + g.seed).sin(), 0.0);
    (rot, bob)
}

/// Encadena los giros por el esqueleto, desde la pose de reposo.
pub fn skin<const N: usize>(bind: &[(Option<usize>, Vec3); N], rot: &[Quat; N], bob: Vec3) -> [Mat4; N] {
    let mut world = [Mat4::IDENTITY; N];
    let mut skin = [Mat4::IDENTITY; N];
    for i in 0..N {
        let (parent, head) = bind[i];
        world[i] = match parent {
            None => Mat4::from_rotation_translation(rot[i], head + bob),
            Some(p) => world[p] * Mat4::from_rotation_translation(rot[i], head - bind[p].1),
        };
        skin[i] = world[i] * Mat4::from_translation(-head);
    }
    skin
}
