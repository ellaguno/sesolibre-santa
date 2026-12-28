//! Monturas de los Reyes Magos: manta bordada, cojín, perilla y borlas,
//! sobre contornos del lomo medidos en la malla de cada animal.

use glam::Vec3;

use super::sdf::{self, ball, tube, Material, SkinVertex};

/// Contornos del archivo, de adelante hacia atrás, y puntos de cada uno.
const RINGS: usize = 9;
const POINTS: usize = 40;
/// Punto de cada contorno que cae sobre el espinazo.
const TOP: f32 = POINTS as f32 / 4.0;

pub struct Style {
    pub back: &'static [u8],
    /// Cuánto baja la manta por cada costado (radianes desde el espinazo).
    pub drop: f32,
    /// Holgura sobre la piel (m).
    pub lift: f32,
    /// Medio ancho y medio largo del cojín, y cuánto se hunde (m).
    pub seat: Vec3,
    pub cloth: Vec3,
    pub accent: Vec3,
}

pub static CAMEL: Style = Style {
    back: include_bytes!("../../assets/camello_silla.bin"),
    drop: 1.55,
    lift: 0.03,
    seat: Vec3::new(0.19, 0.24, 0.05),
    cloth: Vec3::new(0.30, 0.015, 0.03),
    accent: Vec3::new(0.02, 0.05, 0.22),
};
pub static HORSE: Style = Style {
    back: include_bytes!("../../assets/caballo_silla.bin"),
    drop: 1.45,
    lift: 0.02,
    seat: Vec3::new(0.18, 0.20, 0.03),
    cloth: Vec3::new(0.02, 0.05, 0.26),
    accent: Vec3::new(0.30, 0.015, 0.03),
};
pub static ELEPHANT: Style = Style {
    back: include_bytes!("../../assets/elefante_silla.bin"),
    drop: 1.60,
    lift: 0.03,
    seat: Vec3::new(0.30, 0.33, 0.02),
    cloth: Vec3::new(0.02, 0.16, 0.10),
    accent: Vec3::new(0.24, 0.02, 0.16),
};

const GOLD: Material = Material { color: Vec3::new(0.62, 0.42, 0.10), gloss: 0.7, emissive: 0.0 };

/// Punto de la piel con su peso en los tres huesos del tronco.
#[derive(Clone, Copy)]
struct Skin {
    pos: Vec3,
    w: Vec3,
}

struct Back(Vec<Skin>);

impl Back {
    fn read(bytes: &[u8]) -> Self {
        let f = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        // Cabecera de 8 bytes; cada punto: 3 f32, 4 huesos (0, 1, 2, 0) y 4 pesos.
        Self(bytes[8..].chunks_exact(20).map(|c| Skin { pos: Vec3::new(f(c), f(&c[4..]), f(&c[8..])), w: Vec3::new(c[16] as f32, c[17] as f32, c[18] as f32) / 255.0 }).collect())
    }

    /// `u` 0 adelante, 1 atrás; `a` ángulo desde el espinazo.
    fn at(&self, u: f32, a: f32, lift: f32) -> Skin {
        let r = (u.clamp(0.0, 1.0) * (RINGS - 1) as f32).min(RINGS as f32 - 1.001);
        let k = (TOP + a / std::f32::consts::TAU * POINTS as f32).rem_euclid(POINTS as f32);
        let (r0, fr, k0, fk) = (r as usize, r.fract(), k as usize % POINTS, k.fract());
        let get = |r: usize, k: usize| self.0[r * POINTS + k % POINTS];
        let mix = |f: fn(Skin) -> Vec3| f(get(r0, k0)).lerp(f(get(r0, k0 + 1)), fk).lerp(f(get(r0 + 1, k0)).lerp(f(get(r0 + 1, k0 + 1)), fk), fr);
        let mut s = Skin { pos: mix(|s| s.pos), w: mix(|s| s.w) };
        let out = Vec3::new(a.sin(), a.cos(), 0.0);
        s.pos += out * lift;
        s
    }
}

fn weights(w: Vec3) -> [u8; 4] {
    let w = w / w.element_sum().max(1e-4);
    let (a, b) = ((w.x * 255.0) as u8, (w.y * 255.0) as u8);
    [a, b, 255 - a - b, 0]
}

const BONES: [u8; 4] = [0, 1, 2, 0];

/// Color del bordado a `edge` metros de la orilla; `x`, `y` recorren la tela.
fn weave(s: &Style, edge: f32, x: f32, y: f32) -> Material {
    let diamond = |size: f32| ((x / size).rem_euclid(1.0) - 0.5).abs() + ((y / size).rem_euclid(1.0) - 0.5).abs();
    let matte = |color| Material { color, gloss: 0.12, emissive: 0.0 };
    match edge {
        e if e < 0.035 => GOLD,
        e if e < 0.15 => if diamond(0.115) < 0.30 { GOLD } else { matte(s.accent) },
        e if e < 0.17 => GOLD,
        _ if diamond(0.23) < 0.13 => GOLD,
        _ if diamond(0.23) < 0.22 => matte(s.accent),
        _ => matte(s.cloth),
    }
}

/// Malla de la montura en el espacio del animal, y dónde se atan las riendas.
pub fn build(s: &Style) -> (Vec<SkinVertex>, Vec<u32>, Vec3) {
    let back = Back::read(s.back);
    let (mut verts, mut idx) = (Vec::new(), Vec::new());
    const NU: usize = 44;
    const NV: usize = 88;
    let uv = |i: usize, j: usize| (i as f32 / NU as f32, (j as f32 / NV as f32 * 2.0 - 1.0) * s.drop);
    let point = |u: f32, a: f32| back.at(u, a, s.lift);
    let length = (point(1.0, 0.0).pos.z - point(0.0, 0.0).pos.z).abs();
    let girth: f32 = (0..NV).map(|j| point(0.5, uv(0, j).1).pos.distance(point(0.5, uv(0, j + 1).1).pos)).sum::<f32>() * 0.5;
    let normal = |u: f32, a: f32| {
        let (e, d) = (0.03, 0.04);
        let du = point(u + e, a).pos - point(u - e, a).pos;
        let da = point(u, a + d).pos - point(u, a - d).pos;
        let n = du.cross(da).normalize_or(Vec3::Y);
        if n.dot(Vec3::new(a.sin(), a.cos(), 0.0)) < 0.0 { -n } else { n }
    };
    for i in 0..NU {
        for j in 0..NV {
            let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| uv(i, j));
            let (u, a) = ((c[0].0 + c[2].0) * 0.5, (c[0].1 + c[2].1) * 0.5);
            let (x, y) = ((u - 0.5) * length, a / s.drop * girth);
            let m = weave(s, (length * 0.5 - x.abs()).min(girth - y.abs()), x, y);
            let lining = Material { color: s.cloth * 0.35, gloss: 0.0, emissive: 0.0 };
            // Por fuera el bordado y por dentro el forro.
            for (side, mat) in [(1.0, &m), (-1.0, &lining)] {
                let first = verts.len() as u32;
                let p = c.map(|(u, a)| (point(u, a), normal(u, a)));
                verts.extend(p.map(|(k, n)| sdf::vertex(k.pos - n * if side < 0.0 { 0.008 } else { 0.0 }, n * side, BONES, weights(k.w), mat)));
                let facing = (p[1].0.pos - p[0].0.pos).cross(p[2].0.pos - p[0].0.pos).dot(p[0].1) * side > 0.0;
                idx.extend((if facing { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] }).map(|k| first + k));
            }
        }
    }
    let mut attach = |k: Skin, f: &mut dyn FnMut(&mut Vec<SkinVertex>, &mut Vec<u32>)| {
        let first = verts.len();
        f(&mut verts, &mut idx);
        verts[first..].iter_mut().for_each(|v| (v.bones, v.weights) = (BONES, weights(k.w)));
    };
    // Borlas en las dos orillas de abajo.
    let n = (length / 0.11).round() as usize;
    for a in [-s.drop, s.drop] {
        for i in 0..=n {
            let k = point(i as f32 / n as f32, a);
            attach(k, &mut |v, t| {
                ball(v, t, k.pos, 0.022, 0, &GOLD);
                tube(v, t, &[k.pos, k.pos - Vec3::Y * 0.05, k.pos - Vec3::Y * 0.13], &[0.010, 0.020, 0.024], 6, false, 0, &GOLD);
            });
        }
    }
    // Cojín, con perilla adelante y respaldo atrás.
    let seat = point(0.5, 0.0);
    let velvet = Material { color: s.accent, gloss: 0.2, emissive: 0.0 };
    let center = seat.pos + Vec3::Y * (0.05 - s.seat.z);
    let half = Vec3::new(s.seat.x, 0.085, s.seat.y);
    attach(seat, &mut |v, t| {
        const LAT: usize = 12;
        const LON: usize = 24;
        let first = v.len() as u32;
        for i in 0..=LAT {
            for j in 0..LON {
                let (p, q) = (i as f32 / LAT as f32 * std::f32::consts::PI, j as f32 / LON as f32 * std::f32::consts::TAU);
                let d = Vec3::new(p.sin() * q.cos(), p.cos(), p.sin() * q.sin());
                // Entre elipsoide y caja: un cojín.
                let k = d.map(|c| c.signum() * c.abs().powf(0.7));
                v.push(sdf::vertex(center + k * half, (d / half).normalize(), BONES, [255, 0, 0, 0], &velvet));
            }
        }
        for i in 0..LAT as u32 {
            for j in 0..LON as u32 {
                let at = |i: u32, j: u32| first + i * LON as u32 + j % LON as u32;
                t.extend([at(i, j), at(i, j + 1), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)]);
            }
        }
        for (z, h) in [(-half.z - 0.02, 0.20), (half.z + 0.02, 0.15)] {
            let base = center + Vec3::Z * z;
            let arch: Vec<Vec3> = (0..=12).map(|i| (i as f32 / 12.0 - 0.5) * std::f32::consts::PI).map(|a| base + Vec3::new(a.sin() * half.x * 0.9, a.cos() * h * 0.6 - 0.05, 0.0)).collect();
            tube(v, t, &arch, &[0.028], 8, false, 0, &GOLD);
        }
        let horn = center + Vec3::new(0.0, 0.05, -half.z - 0.02);
        tube(v, t, &[horn, horn + Vec3::new(0.0, 0.12, -0.02)], &[0.022, 0.016], 8, false, 0, &GOLD);
        ball(v, t, horn + Vec3::new(0.0, 0.14, -0.02), 0.035, 0, &GOLD);
    });
    (verts, idx, center + Vec3::new(0.0, 0.10, -half.z - 0.02))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_monturas_cubren_el_lomo() {
        for s in [&CAMEL, &HORSE, &ELEPHANT] {
            assert_eq!(s.back.len(), 8 + RINGS * POINTS * 20);
            let (v, i, horn) = build(s);
            assert!(i.iter().all(|i| (*i as usize) < v.len()));
            assert!(v.iter().all(|v| v.weights.iter().map(|w| *w as u32).sum::<u32>() == 255));
            assert!(horn.y > 1.0 && horn.x.abs() < 0.05);
        }
    }
}
