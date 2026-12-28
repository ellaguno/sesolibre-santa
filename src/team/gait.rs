//! El galope y las marchas: cómo se mueve cada hueso de un cuadrúpedo del tiro.
//!
//! En reposo está de pie mirando hacia -Z, con las pezuñas en y = 0.

use glam::{Mat4, Quat, Vec3};

/// Huesos que mueve el galope; los de la punta de la cola van aparte.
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
    /// Semilla de este animal: desfasa sus gestos de los demás.
    pub seed: f32,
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

/// Paso de los animales de los Reyes: ambladura del dromedario (cada costado va
/// junto) y marcha del elefante (una pata tras otra). Mismos signos que `motion`.
pub fn amble(g: &Gait, elephant: bool) -> ([Quat; BONES], Vec3) {
    use std::f32::consts::TAU;
    let x = Quat::from_rotation_x;
    let mut rot = [Quat::IDENTITY; BONES];
    let amp = (0.65 + 0.35 * g.effort) * g.stride;
    let (reach, bend) = if elephant { (0.36, 0.55) } else { (0.46, 1.0) };
    let leg = |first: usize, offset: f32, front: bool, rot: &mut [Quat; BONES]| {
        let a = (g.phase - offset) * TAU;
        let (swing, fold) = (a.sin(), a.cos().max(0.0).powf(1.3) * bend);
        let angles = if front {
            [0.04 + reach * swing, 0.40 * fold, -0.08 - 1.15 * fold, -0.45 * fold]
        } else {
            [reach * 0.9 * swing, -0.55 * fold, 0.06 + 0.75 * fold, -0.40 * fold]
        };
        for (i, angle) in angles.into_iter().enumerate() {
            rot[first + i] = x(angle * amp);
        }
    };
    let front_lag = if elephant { 0.25 } else { 0.09 };
    leg(HIND_L, 0.0, false, &mut rot);
    leg(FRONT_L, front_lag, true, &mut rot);
    leg(HIND_R, 0.5, false, &mut rot);
    leg(FRONT_R, 0.5 + front_lag, true, &mut rot);
    // El lomo se mece de lado a lado y el cuello acompaña cada paso.
    let (step, double) = ((g.phase * TAU).sin(), (g.phase * 2.0 * TAU).sin());
    rot[HIPS] = Quat::from_rotation_z(0.025 * amp * step);
    let look_yaw = 0.20 * wander(g.time * 0.21, g.seed);
    let look_pitch = 0.08 * wander(g.time * 0.27, g.seed + 9.0);
    let nod = if elephant { 0.03 } else { 0.07 };
    rot[NECK1] = Quat::from_rotation_y(look_yaw * 0.4) * x(nod * amp * double + look_pitch * 0.5);
    rot[NECK2] = Quat::from_rotation_y(look_yaw * 0.3) * x(-nod * 0.5 * amp * double);
    rot[HEAD] = Quat::from_rotation_y(look_yaw * 0.4) * x(-nod * 0.6 * amp * double + look_pitch);
    for (ear, s) in [(EAR_L, 1.0), (EAR_R, -1.0)] {
        rot[ear] = if elephant {
            // Solo se abren: hacia atrás se meterían en el cuello.
            Quat::from_rotation_y(s * (0.30 + 0.26 * (g.time * 1.5 + 0.4 * s).sin() + 0.12 * wander(g.time * 0.5, g.seed)))
        } else {
            Quat::from_rotation_z(s * 0.22 * wander(g.time * 0.6, g.seed + 13.0 * s))
        };
    }
    let bob = Vec3::new(0.03 * amp * step, 0.03 * amp * double + 0.02 * (g.time * 0.7 + g.seed).sin(), 0.0);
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
