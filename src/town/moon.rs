//! Puestos en la Luna: cúpulas verdes, muy dispersas, que lanzan destellos
//! hacia arriba. Sus vecinos también esperan regalos.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::{pole::{magic, Build, GLOW, TOY}, *};
use crate::town::elves::Elf;

/// Lado de la cuadrícula en que se reparten (m) y parte de las casillas habitadas.
const CELL: f64 = 1900.0;
const SHARE: f32 = 0.42;
const GREEN: Vec3 = Vec3::new(0.10, 1.0, 0.34);

/// Levanta los puestos cuyo centro cae en la tesela.
pub(super) fn outposts(c: &mut Ctx, half: f32, blocked: &mut [u8]) -> u32 {
    let cell = |v: f64| (v / CELL).floor() as i64;
    let h = half as f64;
    let mut count = 0;
    for iz in cell(c.origin.z - h)..=cell(c.origin.z + h) {
        for ix in cell(c.origin.x - h)..=cell(c.origin.x + h) {
            let mut rng = Rng(mix((ix as u32).wrapping_mul(0x9e37_79b1) ^ mix(iz as u32 ^ 0x6d00_4e5a)));
            if rng.next() > SHARE {
                continue;
            }
            // Entre varios sitios de la casilla, el más llano.
            let spots: Vec<(f64, f64)> = (0..5).map(|_| ((ix as f64 + rng.range(0.15, 0.85) as f64) * CELL, (iz as f64 + rng.range(0.15, 0.85) as f64) * CELL)).collect();
            let homes = 1 + (rng.next() * 2.6) as usize;
            let seed = rng.next();
            let slope = |p: &(f64, f64)| {
                let around = (0..6).map(|k| k as f64 / 6.0 * std::f64::consts::TAU).map(|a| crate::terrain::build::moon_height(p.0 + a.cos() * 22.0, p.1 + a.sin() * 22.0));
                let (lo, hi) = around.fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
                hi - lo
            };
            let Some(best) = spots.iter().min_by(|a, b| slope(a).total_cmp(&slope(b))) else { continue };
            let at = Vec2::new((best.0 - c.origin.x) as f32, (best.1 - c.origin.z) as f32);
            if at.x < -half || at.x >= half || at.y < -half || at.y >= half {
                continue;
            }
            for k in 0..homes {
                let a = (seed + k as f32 / homes as f32) * TAU;
                let spot = at + Vec2::from_angle(a) * if homes > 1 { 15.0 } else { 0.0 };
                let r = if k == 0 { rng.range(5.2, 6.8) } else { rng.range(3.2, 4.6) };
                dome(c, spot, r, Vec2::from_angle(a + PI), rng.next(), &mut rng);
                let cell = |v: f32| (((v / (half * 2.0) + 0.5) * BLOCK as f32) as isize).clamp(0, BLOCK as isize - 1) as usize;
                for y in cell(spot.y - r)..=cell(spot.y + r) {
                    for x in cell(spot.x - r)..=cell(spot.x + r) {
                        blocked[y * BLOCK + x] = 4;
                    }
                }
                count += 1;
            }
        }
    }
    count
}

/// Una cúpula de radio `r` con la puerta hacia `face`.
fn dome(c: &mut Ctx, at: Vec2, r: f32, face: Vec2, phase: f32, rng: &mut Rng) {
    let y = c.ground(at);
    c.min_h = c.min_h.min(y - 2.0);
    c.max_h = c.max_h.max(y + 130.0);
    let mut b = Build { o: at, y, rng: Rng((phase * 1e6) as u32), c };
    let (steel, dark) = (magic(Vec3::new(0.34, 0.36, 0.38)), magic(Vec3::new(0.06, 0.07, 0.08)));
    let toy = [TOY, 0, 0, 0];
    // Zócalo metálico, media esfera de vidrio y un aro con lucecitas.
    b.lathe(Vec2::ZERO, &[(r * 1.16, -2.5), (r * 1.10, 0.45), (r * 1.02, 0.75), (r * 0.98, 0.78)], 32, Vec2::ZERO, steel, toy, false);
    let cap: Vec<(f32, f32)> = (0..=10).map(|k| (k as f32 / 10.0 * PI * 0.5).sin_cos()).map(|(s, c)| (r * c, 0.7 + r * s)).collect();
    b.lathe(Vec2::ZERO, &cap, 32, Vec2::ZERO, magic(GREEN * 0.9), [GLOW, 55, 1, 0], true);
    // Entrada: un iglú bajo con su escotilla encendida.
    let gate = face * r * 1.15;
    let hood: Vec<(f32, f32)> = (0..=6).map(|k| (k as f32 / 6.0 * PI * 0.5).sin_cos()).map(|(s, c)| (1.5 * c, 0.2 + 1.5 * s)).collect();
    b.lathe(gate, &hood, 18, Vec2::ZERO, steel, toy, false);
    b.porthole(gate + face * 1.42, 0.95, face, 0.62, Vec3::new(0.35, 1.0, 0.55), 0.5);
    // Conducto de ventilación: por aquí caben los regalos.
    let pipe = -face * r * 1.02;
    b.lathe(pipe, &[(0.55, -1.5), (0.50, r * 1.10), (0.72, r * 1.12), (0.72, r * 1.12 + 0.35), (0.45, r * 1.12 + 0.40)], 14, Vec2::ZERO, steel, toy, false);
    b.lathe(pipe, &[(0.45, r * 1.12 + 0.30), (0.0, r * 1.12 + 0.30)], 14, Vec2::ZERO, dark, toy, false);
    let tip = b.p(pipe, r * 1.12 + 0.5);
    if b.c.full {
        b.c.chimneys.push(tip);
    }
    // Antena de plato.
    let mast = face.perp() * r * 1.12;
    b.lathe(mast, &[(0.09, -1.0), (0.06, r * 0.9)], 8, Vec2::ZERO, steel, toy, false);
    b.lathe(mast, &[(0.05, r * 0.9), (0.7, r * 0.9 + 0.25), (1.0, r * 0.9 + 0.6)], 16, Vec2::ZERO, steel, toy, false);
    b.ball(mast, r * 0.9 + 0.75, 0.10, magic(Vec3::new(1.0, 0.2, 0.1)), [GLOW, 255, 0, 0]);
    // El destello: nace en la punta de la cúpula y sube deshaciéndose.
    let steps = if b.c.full { 26 } else { 9 };
    for k in 0..steps {
        let t = k as f32 / (steps - 1) as f32;
        let p = b.p(Vec2::ZERO, 0.7 + r + t * t * 105.0);
        b.c.light(p, GREEN, 1.0 - 0.75 * t, FLASH, 2.1 * (1.0 - 0.6 * t), (phase + t * 0.13).fract());
    }
    let glow = b.p(Vec2::ZERO, r * 0.6);
    b.c.light(glow, GREEN, 0.14, PLAIN, 2.5, 0.0);
    // De vez en cuando, alguien afuera mirando pasar el trineo.
    if rng.next() < 0.75 && b.c.full {
        for k in 0..1 + (rng.next() * 2.4) as usize {
            let off = face * (r * 1.15 + rng.range(3.0, 6.0)) + face.perp() * (k as f32 * 2.2 - 1.8 + rng.next());
            let ground = b.c.ground(at + off);
            let look = face.to_angle() + rng.range(-0.8, 0.8);
            b.c.elves.push(Elf::alien(Vec3::new(at.x + off.x, ground, at.y + off.y), look, [rng.next(), rng.next(), rng.next()]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{Projection, World};

    #[test]
    fn hay_pocas_pero_hay() {
        let proj = Projection::of(World::Moon, 20.0, 0.0);
        let mid = proj.tile_at(crate::vector::MAX_ZOOM, 0.0, 0.0);
        let mut homes = 0;
        for y in mid.y - 2..=mid.y + 2 {
            for x in mid.x - 2..=mid.x + 2 {
                let d = crate::town::build::build(TileKey { z: crate::vector::MAX_ZOOM, x, y }, &proj, &[]);
                homes += d.chimneys.len();
                for c in &d.chimneys {
                    let p = d.origin + c.as_dvec3();
                    println!("{:.0} {:.0} {:.0}", p.x, p.y, p.z);
                }
            }
        }
        assert!((2..60).contains(&homes), "{homes}");
    }
}
