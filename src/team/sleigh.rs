//! Trineo: caja de madera lacada en rojo con ribetes dorados, patines de
//! hierro y dos faroles. Origen en el suelo bajo el asiento, frente hacia -Z.

use glam::Vec3;

use super::sdf::{self, Material, Prim, Shape, SkinVertex};

/// Ojos del pasajero, en el espacio del trineo.
pub const EYE: Vec3 = Vec3::new(0.0, 1.66, 0.40);
/// Donde se engancha el tiro.
pub const HITCH: Vec3 = Vec3::new(0.0, 0.62, -1.30);
/// Argollas del tablero por donde salen las riendas.
pub const REINS: [Vec3; 2] = [Vec3::new(0.40, 1.295, -0.90), Vec3::new(-0.40, 1.295, -0.90)];
pub const LANTERNS: [Vec3; 2] = [Vec3::new(0.72, 1.14, -0.80), Vec3::new(-0.72, 1.14, -0.80)];

const PAINT: usize = 0;
const GOLD: usize = 1;
const IRON: usize = 2;
const LEATHER: usize = 3;
const LANTERN: usize = 4;

fn material(tag: usize) -> Material {
    let v = Vec3::new;
    match tag {
        PAINT => Material { color: v(0.30, 0.012, 0.014), gloss: 0.7, emissive: 0.0, fur: 0.0 },
        GOLD => Material { color: v(0.60, 0.40, 0.09), gloss: 0.9, emissive: 0.0, fur: 0.0 },
        IRON => Material { color: v(0.03, 0.03, 0.035), gloss: 0.5, emissive: 0.0, fur: 0.0 },
        LEATHER => Material { color: v(0.05, 0.022, 0.014), gloss: 0.2, emissive: 0.0, fur: 0.0 },
        _ => Material { color: v(1.0, 0.55, 0.2), gloss: 0.0, emissive: 2.2, fur: 0.0 },
    }
}

pub fn build() -> (Vec<SkinVertex>, Vec<u32>) {
    let v = Vec3::new;
    let slab = |tag, a, b, half_width, r| Prim { shape: Shape::Slab { a, b, half_width, r }, k: 0.0, tag };
    let cone = |tag, a, b, ra, rb| Prim { shape: Shape::Cone { a, b, ra, rb }, k: 0.0, tag };
    let bx = |tag, center, half, r| Prim { shape: Shape::Box { center, half, r }, k: 0.0, tag };

    let mut p = vec![
        // Piso y asiento.
        slab(PAINT, (0.58, -0.80), (0.58, 1.05), 0.645, 0.035),
        bx(LEATHER, v(0.0, 0.80, 0.55), v(0.52, 0.06, 0.28), 0.05),
        bx(LEATHER, v(0.0, 1.10, 0.93), v(0.52, 0.24, 0.03), 0.05),
    ];
    // Frente curvo: sube y se enrosca hacia adelante.
    let dash = [(0.58, -0.80), (0.68, -1.02), (0.80, -1.16), (0.92, -1.20), (1.00, -1.13), (1.02, -1.00)];
    for w in dash.windows(2) {
        p.push(slab(PAINT, w[0], w[1], 0.645, 0.03));
    }
    // Respaldo alto que se abre hacia atrás.
    let back = [(0.58, 1.05), (0.95, 1.10), (1.35, 1.20), (1.62, 1.34)];
    for w in back.windows(2) {
        p.push(slab(PAINT, w[0], w[1], 0.62, 0.03));
    }
    p.push(cone(GOLD, v(-0.64, 1.02, -1.00), v(0.64, 1.02, -1.00), 0.036, 0.036));
    p.push(cone(GOLD, v(-0.64, 1.62, 1.34), v(0.64, 1.62, 1.34), 0.036, 0.036));

    for sx in [1.0f32, -1.0] {
        let x = 0.64 * sx;
        // Costados con el borde superior en ola, rematados en dorado.
        let rail = [v(x, 1.02, -1.02), v(x, 0.97, -0.62), v(x, 0.98, -0.10), v(x, 1.10, 0.50), v(x, 1.36, 0.95), v(x, 1.62, 1.34)];
        for w in rail.windows(2) {
            p.push(cone(GOLD, w[0], w[1], 0.03, 0.03));
            let mid = (w[0] + w[1]) * 0.5;
            let top = w[0].y.min(w[1].y);
            p.push(bx(PAINT, v(x, (0.58 + top) * 0.5, mid.z), v(0.012, (top - 0.58) * 0.5, (w[1].z - w[0].z).abs() * 0.5 + 0.01), 0.014));
        }
        // Patín con la punta enroscada y sus montantes.
        let rx = 0.56 * sx;
        let runner = [v(rx, 0.04, 1.30), v(rx, 0.04, -0.95), v(rx, 0.12, -1.30), v(rx, 0.34, -1.52), v(rx, 0.62, -1.56), v(rx, 0.82, -1.42), v(rx, 0.86, -1.26)];
        for w in runner.windows(2) {
            p.push(cone(IRON, w[0], w[1], 0.03, 0.03));
        }
        for z in [-0.60, 0.20, 0.95] {
            p.push(cone(IRON, v(rx, 0.04, z), v(rx, 0.56, z), 0.026, 0.026));
        }
        // Farol sobre un poste.
        let l = super::sleigh::LANTERNS[if sx > 0.0 { 0 } else { 1 }];
        p.push(cone(IRON, v(x, 0.97, -0.80), l - Vec3::Y * 0.075, 0.016, 0.016));
        p.push(bx(LANTERN, l, v(0.024, 0.04, 0.024), 0.012));
        p.push(bx(IRON, l + Vec3::Y * 0.065, v(0.038, 0.006, 0.038), 0.012));
    }

    let raw = sdf::mesh(&p, v(-0.85, -0.05, -1.7), v(0.85, 1.75, 1.5), 0.02, None);
    let verts = raw
        .pos
        .iter()
        .zip(&raw.normal)
        .map(|(&pos, &n)| {
            let nearest = p.iter().min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos))).unwrap();
            sdf::vertex(pos, n, [0; 4], [255, 0, 0, 0], &material(nearest.tag))
        })
        .collect();
    (verts, raw.tris.into_iter().flatten().collect())
}
