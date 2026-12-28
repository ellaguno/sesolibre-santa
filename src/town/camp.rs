//! El campamento de los Reyes Magos en Oriente: tres pabellones, jaimas
//! alrededor del fuego, un oasis y el observatorio desde donde vieron la
//! estrella. Las antorchas van donde los bastones de la aldea del Polo, para
//! que el suelo se alumbre con la misma cuenta.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::{pole::{magic, Build, GLOW, TOY}, *};

/// Más subtipos de MAGIC: tela a rayas (y su luz de dentro) y agua.
const CLOTH: u8 = 5;
const WATER: u8 = 6;

const SAND: Vec3 = Vec3::new(0.46, 0.33, 0.20);
const WOOD: Vec3 = Vec3::new(0.17, 0.10, 0.055);
const GOLD: Vec3 = Vec3::new(0.75, 0.50, 0.12);
const CLAY: Vec3 = Vec3::new(0.42, 0.17, 0.08);
const FIRE: Vec3 = Vec3::new(1.0, 0.42, 0.10);
const FLAME: Vec3 = Vec3::new(1.0, 0.58, 0.22);
const CRIMSON: Vec3 = Vec3::new(0.46, 0.03, 0.035);
const EMERALD: Vec3 = Vec3::new(0.02, 0.24, 0.15);
const PURPLE: Vec3 = Vec3::new(0.20, 0.045, 0.34);
const PLAINLY: [u8; 4] = [TOY, 0, 0, 0];

fn up(d: Vec2) -> Vec3 {
    Vec3::new(d.x, 0.0, d.y)
}

impl Build<'_, '_> {
    /// Tela tensa entre las esquinas; `uv.x` cuenta rayas y `uv.y` metros.
    fn cloth(&mut self, pts: &[(Vec3, Vec2)], color: Vec3, glow: f32, striped: bool) {
        if self.c.full {
            let n = (pts[1].0 - pts[0].0).cross(pts[2].0 - pts[0].0).normalize_or(Vec3::Y);
            let n = if n.y < 0.0 { -n } else { n };
            self.c.mesh.fan(pts, n, magic(color), [CLOTH, q8(glow), striped as u8, 0]);
        }
    }

    /// Alfombra tendida en la arena.
    fn rug(&mut self, at: Vec2, axis: Vec2, half: Vec2, color: Vec3) {
        let c = |a: f32, b: f32| (self.p(at + axis * half.x * a + axis.perp() * half.y * b, 0.05), Vec2::new(a * half.x * 1.3, 0.0));
        let pts = [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
        self.cloth(&pts, color, 0.0, true);
    }

    /// Pabellón redondo con techo en punta, de cara a `face`.
    fn pavilion(&mut self, at: Vec2, face: Vec2, r: f32, wall: f32, peak: f32, color: Vec3) {
        let sides = 32usize;
        let mut prof = vec![(r, -0.4, 0.55), (r * 0.98, wall, 0.30)];
        for k in 0..=8 {
            let t = k as f32 / 8.0;
            prof.push((r * 1.12 * (1.0 - t).powf(1.7) + 0.10, wall + (peak - wall) * t, 0.28 * (1.0 - t)));
        }
        if self.c.full {
            let first = self.c.mesh.verts.len() as u32;
            let mut rows: Vec<Vec<Vec3>> = Vec::new();
            for (k, &(rad, y, glow)) in prof.iter().enumerate() {
                let (a, b) = (prof[k.saturating_sub(1)], prof[(k + 1).min(prof.len() - 1)]);
                let mut row = Vec::new();
                for s in 0..=sides {
                    let t = s as f32 / sides as f32;
                    let d = Vec2::from_angle(t * TAU);
                    let n = Vec3::new(d.x * (b.1 - a.1), a.0 - b.0, d.y * (b.1 - a.1)).normalize_or(Vec3::Y);
                    let p = self.p(at + d * rad, y);
                    self.c.mesh.vertex(p, n, Vec2::new(t * 16.0, y), magic(color), [CLOTH, q8(glow), 1, 0]);
                    row.push(p);
                }
                rows.push(row);
            }
            let w = sides as u32 + 1;
            for k in 0..prof.len() - 1 {
                for s in 0..sides {
                    let i = first + k as u32 * w + s as u32;
                    self.c.mesh.idx.extend([i, i + 1, i + w, i + 1, i + w + 1, i + w]);
                    if k > 0 {
                        let (a, b, c, d) = (rows[k][s], rows[k][s + 1], rows[k + 1][s], rows[k + 1][s + 1]);
                        self.c.roofs.extend([[a, b, c], [b, d, c]]);
                    }
                }
            }
        }
        self.c.max_h = self.c.max_h.max(self.y + peak + 4.0);
        // Cenefa dorada, remate y gallardete.
        self.lathe(at, &[(r * 1.17, wall - 0.50), (r * 1.23, wall + 0.02), (r * 1.13, wall + 0.10)], 32, Vec2::ZERO, magic(GOLD), PLAINLY, false);
        self.lathe(at, &[(0.09, peak - 0.3), (0.05, peak + 2.6)], 8, Vec2::ZERO, magic(GOLD), PLAINLY, false);
        self.ball(at, peak + 0.35, 0.34, magic(GOLD), [GLOW, 90, 0, 0]);
        let mast = self.p(at, peak + 2.5);
        self.cloth(&[(mast, Vec2::ZERO), (mast - Vec3::Y * 0.8, Vec2::ZERO), (mast + Vec3::new(0.7, -0.45, 1.7), Vec2::ZERO)], color, 0.1, false);
        // Entrada en arco, con la luz de dentro y las cortinas recogidas.
        let side = up(face.perp());
        let mid = self.p(at + face * (r + 0.07), 0.0);
        if self.c.full {
            for (grow, push, col, seed) in [(0.22, 0.0, magic(GOLD), PLAINLY), (0.0, 0.05, magic(Vec3::new(1.0, 0.56, 0.24)), [GLOW, 80, 0, 0])] {
                let (hw, h) = (1.05 + grow, 1.65);
                let mut arch = vec![(mid + side * hw, Vec2::ZERO), (mid - side * hw, Vec2::ZERO)];
                arch.extend((0..=10).map(|k| k as f32 / 10.0 * PI).map(|a| (mid + Vec3::Y * (h + a.sin() * hw * 1.15) - side * a.cos() * hw, Vec2::ZERO)));
                arch.iter_mut().for_each(|p| p.0 += up(face) * push);
                self.c.mesh.fan(&arch, up(face), col, seed);
            }
        }
        self.rug(at + face * (r + 2.6), face, Vec2::new(2.3, 1.15), color * 1.2);
        for s in [-1.0, 1.0] {
            self.torch(at + face * (r + 1.0) + face.perp() * s * 2.3, 2.0);
        }
        // Vientos: cuerdas del alero a sus estacas, con farolillos.
        for k in 0..8 {
            let d = Vec2::from_angle((k as f32 + 0.5) / 8.0 * TAU);
            if d.dot(face) > 0.85 {
                continue;
            }
            let (a, b) = (self.p(at + d * r * 1.2, wall), self.p(at + d * (r * 1.2 + 2.4), 0.0));
            self.rope(a, b);
            self.lamp(at + d * r * 1.22, wall - 0.65, FLAME, 0.8, 0.08);
        }
    }

    fn rope(&mut self, a: Vec3, b: Vec3) {
        if self.c.full {
            let side = (b - a).cross(Vec3::Y).normalize_or(Vec3::X) * 0.025;
            self.c.mesh.fan(&[(a - side, Vec2::ZERO), (a + side, Vec2::ZERO), (b + side, Vec2::ZERO), (b - side, Vec2::ZERO)], Vec3::Y, magic(SAND), PLAINLY);
        }
    }

    /// Jaima de pelo de cabra, abierta hacia `face`.
    fn jaima(&mut self, at: Vec2, face: Vec2) {
        let (w, d) = (self.rng.range(2.8, 4.0), self.rng.range(1.9, 2.5));
        let color = [Vec3::new(0.085, 0.055, 0.04), Vec3::new(0.16, 0.085, 0.05), Vec3::new(0.24, 0.05, 0.04), Vec3::new(0.27, 0.19, 0.12)][(self.rng.next() * 3.99) as usize];
        let ridge = self.rng.range(2.5, 3.0);
        let side = face.perp();
        let c = |a: f32, b: f32, y: f32| (self.p(at + side * w * a + face * d * b, y), Vec2::new(a * w * 0.8, y));
        // Techo en tres paños que cuelgan un poco entre los postes.
        let (front, top, back) = ([c(-1.0, 1.15, 1.75), c(0.0, 1.3, 2.05), c(1.0, 1.15, 1.75)], [c(-0.8, 0.1, ridge - 0.25), c(0.0, 0.1, ridge), c(0.8, 0.1, ridge - 0.25)], [c(-1.05, -1.2, 0.75), c(0.0, -1.35, 0.85), c(1.05, -1.2, 0.75)]);
        let (fl, fr) = (c(-1.05, 1.0, 0.0), c(1.05, 1.0, 0.0));
        let (bl, bm, br) = (c(-1.1, -1.25, -0.2), c(0.0, -1.4, -0.2), c(1.1, -1.25, -0.2));
        for k in 0..2 {
            for (lo, hi) in [(front, top), (top, back)] {
                self.cloth(&[lo[k], lo[k + 1], hi[k + 1], hi[k]], color, 0.10, true);
                self.c.roofs.extend([[lo[k].0, lo[k + 1].0, hi[k + 1].0], [lo[k].0, hi[k + 1].0, hi[k].0]]);
            }
        }
        self.cloth(&[bl, bm, back[1], back[0]], color, 0.45, true);
        self.cloth(&[bm, br, back[2], back[1]], color, 0.45, true);
        self.cloth(&[fl, bl, back[0], top[0], front[0]], color, 0.30, true);
        self.cloth(&[fr, br, back[2], top[2], front[2]], color, 0.30, true);
        for a in [-1.0, 0.0, 1.0] {
            self.lathe(at + side * w * a + face * d * if a == 0.0 { 1.3 } else { 1.15 }, &[(0.05, -0.2), (0.045, if a == 0.0 { 2.15 } else { 1.85 })], 6, Vec2::ZERO, magic(WOOD), PLAINLY, false);
        }
        let hue = [CRIMSON, EMERALD, PURPLE, CLAY][(self.rng.next() * 3.99) as usize];
        self.rug(at + face * 0.4, side, Vec2::new(w * 0.8, d * 0.9), hue);
        for k in 0..3 {
            let q = at + side * (k as f32 - 1.0) * w * 0.5 - face * d * 0.45;
            self.ball(q, 0.22, 0.30, magic([GOLD, CRIMSON, EMERALD][k] * 0.8), PLAINLY);
        }
        self.lamp(at + face * d * 0.4, 1.55, FLAME, 1.0, 0.16);
        // Por el hueco del humo también caben regalos.
        let tip = self.p(at + face * d * 0.1, ridge + 0.1);
        if self.c.full && self.rng.next() < 0.6 {
            self.c.chimneys.push(tip);
            self.plume(tip, 4, 0.4);
        }
    }

    fn plume(&mut self, at: Vec3, n: usize, size: f32) {
        for k in 0..n {
            let r = self.rng.next();
            self.c.smoke.push(Puff { pos: at.to_array(), misc: [q8(k as f32 / n as f32), q8(size + r * 0.3), q8(self.rng.next()), 0] });
        }
    }

    fn torch(&mut self, at: Vec2, tall: f32) {
        self.lathe(at, &[(0.07, -0.3), (0.055, tall)], 8, Vec2::ZERO, magic(WOOD), PLAINLY, false);
        self.lathe(at, &[(0.06, tall - 0.05), (0.21, tall + 0.18), (0.24, tall + 0.20), (0.16, tall + 0.16)], 12, Vec2::ZERO, magic(GOLD * 0.6), PLAINLY, false);
        self.lathe(at, &[(0.13, tall + 0.14), (0.16, tall + 0.30), (0.09, tall + 0.55), (0.0, tall + 0.85)], 8, Vec2::new(0.05, 0.03), magic(FIRE), [GLOW, 255, 0, 0], false);
        self.lamp(at, tall + 0.45, FLAME, 1.0, 0.24);
    }

    /// Palmera datilera de tronco curvo.
    fn palm(&mut self, at: Vec2, tall: f32) {
        let lean = Vec2::from_angle(self.rng.next() * TAU) * self.rng.range(0.2, 1.9);
        if !self.c.full {
            return;
        }
        let trunk: Vec<(f32, f32)> = (0..=14).map(|k| k as f32 / 14.0).map(|t| (0.34 - 0.17 * t.sqrt() + if (t * 14.0) as i32 % 2 == 0 { 0.025 } else { 0.0 }, -0.4 + (tall + 0.4) * t)).collect();
        self.lathe(at, &trunk, 9, lean, magic(Vec3::new(0.16, 0.11, 0.07)), PLAINLY, false);
        let top = self.p(at + lean, tall);
        self.c.max_h = self.c.max_h.max(top.y + 3.0);
        let n = 15 + (self.rng.next() * 5.0) as usize;
        for k in 0..n {
            let a = (k as f32 + self.rng.next() * 0.6) * 2.399;
            let d = up(Vec2::from_angle(a));
            let side = Vec3::new(-d.z, 0.0, d.x);
            // Las de arriba se yerguen; las viejas cuelgan.
            let age = k as f32 / n as f32;
            let len = self.rng.range(2.9, 3.9);
            let (rise, fall) = (2.4 - 2.6 * age, 1.9 + 1.0 * age);
            let rib = |s: f32| top + d * len * s * (1.0 - 0.15 * s) + Vec3::Y * (rise * s - fall * s * s);
            let tint = Vec3::new(0.045, 0.085, 0.030) * self.rng.range(0.7, 1.4);
            let steps = 11;
            for j in 0..steps {
                let s = (j as f32 + 0.6) / steps as f32;
                let (p, q) = (rib(s), rib((s + 0.075).min(1.0)));
                let reach = 0.85 * (s * PI * 0.86 + 0.32).sin().max(0.12);
                for e in [-1.0, 1.0] {
                    let tip = q + (side * e + d * 0.55 - Vec3::Y * 0.35) * reach;
                    self.c.mesh.fan(&[(p, Vec2::ZERO), (q, Vec2::ZERO), (tip, Vec2::ZERO)], (Vec3::Y + side * e * 0.5).normalize(), rgb(tint, FOLIAGE), [0; 4]);
                }
            }
        }
        for k in 0..4 {
            let d = Vec2::from_angle(k as f32 * 1.7) * 0.32;
            self.ball(at + lean + d, tall - 0.45, 0.20, magic(Vec3::new(0.30, 0.12, 0.03)), PLAINLY);
        }
    }

    fn jar(&mut self, at: Vec2, s: f32) {
        self.lathe(at, &[(0.16 * s, 0.0), (0.36 * s, 0.35 * s), (0.38 * s, 0.6 * s), (0.17 * s, 0.95 * s), (0.15 * s, 1.08 * s), (0.22 * s, 1.15 * s)], 12, Vec2::ZERO, magic(CLAY), PLAINLY, false);
    }

    /// Cordel de farolillos entre dos puntos.
    fn lanterns(&mut self, a: Vec3, b: Vec3, sag: f32) {
        let n = (a.distance(b) / if self.c.full { 1.3 } else { 5.0 }).ceil() as usize;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let phase = self.rng.next() * 0.79;
            self.c.light(a.lerp(b, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t), if k % 3 == 0 { FIRE } else { FLAME }, 0.6, BULB, 0.07, phase);
        }
    }

    /// Aro metálico de radio `r` cuyo eje es `axis`.
    fn hoop(&mut self, center: Vec3, r: f32, axis: Vec3, thick: f32) {
        if !self.c.full {
            return;
        }
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let at = |a: f32| u * a.cos() + v * a.sin();
        for k in 0..36 {
            let (a, b) = (at(k as f32 / 36.0 * TAU), at((k + 1) as f32 / 36.0 * TAU));
            for (n, p, q, e) in [(1.0, thick, thick, axis * thick), (-1.0, -thick, -thick, axis * thick)] {
                let pts = [center + a * (r + p) - e, center + b * (r + q) - e, center + b * (r + q) + e, center + a * (r + p) + e];
                self.c.mesh.fan(&pts.map(|p| (p, Vec2::ZERO)), a * n, magic(GOLD), [TOY, 0, 0, 0]);
            }
            for s in [-1.0, 1.0] {
                let e = axis * thick * s;
                let pts = [center + a * (r - thick) + e, center + b * (r - thick) + e, center + b * (r + thick) + e, center + a * (r + thick) + e];
                self.c.mesh.fan(&pts.map(|p| (p, Vec2::ZERO)), axis * s, magic(GOLD), [TOY, 0, 0, 0]);
            }
        }
    }

    /// Torre escalonada con la esfera armilar de los magos en lo alto.
    fn observatory(&mut self, at: Vec2) {
        let mut y = -0.6;
        for (k, (half, tall)) in [(13.0f32, 4.6f32), (9.8, 3.6), (6.8, 3.2), (4.0, 2.8)].into_iter().enumerate() {
            let tone = SAND * (0.86 + 0.07 * k as f32);
            self.cuboid(at, y, Vec2::X, Vec2::splat(half), tall, magic(tone), PLAINLY);
            y += tall;
            self.cuboid(at, y - 0.35, Vec2::X, Vec2::splat(half + 0.18), 0.35, magic(tone * 0.72), PLAINLY);
            let c = |a: f32, b: f32| self.p(at + Vec2::new(a, b) * half, y);
            let q = [c(-1.0, -1.0), c(1.0, -1.0), c(1.0, 1.0), c(-1.0, 1.0)];
            self.c.roofs.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
            // Nichos encendidos y lámparas de aceite en cada terraza.
            for d in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                let count = 4 - k as i32;
                for i in -count..=count {
                    let off = d.perp() * i as f32 * half / (count as f32 + 0.6);
                    if d == Vec2::X && off.length() < 2.8 {
                        continue;
                    }
                    let niche = at + d * (half + 0.02) + off;
                    self.porthole(niche, y - tall * 0.48, d, 0.34, Vec3::new(1.0, 0.52, 0.20), 0.30);
                    self.lamp(at + d * (half - 0.1) + off, y + 0.15, FLAME, 0.8, 0.09);
                }
            }
        }
        // Escalinata hacia la plaza.
        let high = y - 2.8;
        let steps = 26;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            self.cuboid(at + Vec2::new(4.2 + (1.0 - t) * 13.0, 0.0), -0.5, Vec2::X, Vec2::new(0.36, 1.9), 0.5 + high * (t + 1.0 / steps as f32), magic(SAND * 1.1), PLAINLY);
            if k % 4 == 0 {
                for s in [-2.1, 2.1] {
                    self.lamp(at + Vec2::new(4.2 + (1.0 - t) * 13.0, s), 0.25 + high * t + 0.3, FLAME, 0.9, 0.10);
                }
            }
        }
        // Esfera armilar.
        self.lathe(at, &[(1.1, y), (0.9, y + 0.3), (0.22, y + 0.6), (0.16, y + 1.6)], 16, Vec2::ZERO, magic(GOLD * 0.7), PLAINLY, false);
        let mid = self.p(at, y + 4.2);
        for (r, axis, thick) in [(2.6, Vec3::new(0.0, 0.0, 1.0), 0.09), (2.55, Vec3::new(1.0, 0.0, 0.0), 0.07), (2.5, Vec3::new(0.0, 0.85, 0.53), 0.11), (2.3, Vec3::new(0.36, 0.80, 0.48), 0.08), (1.4, Vec3::new(-0.5, 0.75, 0.42), 0.06)] {
            self.hoop(mid, r, axis.normalize(), thick);
        }
        self.ball(at, y + 4.2, 0.42, magic(Vec3::new(1.0, 0.78, 0.36)), [GLOW, 230, 0, 0]);
        self.c.light(mid, Vec3::new(1.0, 0.8, 0.45), 0.9, PLAIN, 0.5, 0.0);
        self.c.max_h = self.c.max_h.max(self.y + y + 10.0);
    }

    /// La hoguera del centro, con su corro de alfombras.
    fn bonfire(&mut self) {
        for k in 0..14 {
            let d = Vec2::from_angle(k as f32 / 14.0 * TAU);
            self.ball(d * 1.9, 0.10, 0.36, magic(Vec3::splat(0.12)), PLAINLY);
        }
        for k in 0..7 {
            let d = Vec2::from_angle(k as f32 * 0.9);
            self.lathe(d * 1.15, &[(0.13, 0.0), (0.09, 2.1)], 7, -d * 1.05, magic(WOOD * 0.4), PLAINLY, false);
        }
        for (d, r, h) in [(Vec2::ZERO, 0.75, 3.0), (Vec2::new(0.5, 0.2), 0.45, 2.0), (Vec2::new(-0.4, 0.4), 0.42, 2.2), (Vec2::new(0.0, -0.5), 0.40, 1.7)] {
            self.lathe(d, &[(r * 0.7, 0.15), (r, 0.6), (r * 0.55, h * 0.55), (0.0, h)], 10, Vec2::new(0.25, 0.12), magic(FIRE), [GLOW, 255, 0, 0], false);
        }
        for k in 0..6 {
            let d = Vec2::from_angle(k as f32 * 1.05) * 0.5;
            self.lamp(d, 0.7 + k as f32 * 0.4, if k % 2 == 0 { FIRE } else { FLAME }, 1.0, 0.7);
        }
        if self.c.full {
            let tip = self.p(Vec2::ZERO, 3.2);
            self.plume(tip, 10, 0.7);
        }
        for k in 0..9 {
            let d = Vec2::from_angle((k as f32 + 0.5) / 9.0 * TAU);
            self.rug(d * 6.4, d.perp(), Vec2::new(1.7, 0.95), [CRIMSON, EMERALD, PURPLE][k % 3]);
            self.ball(d * 7.2 + d.perp() * 0.8, 0.20, 0.30, magic(GOLD * 0.7), PLAINLY);
            if k % 2 == 0 {
                self.jar(d * 8.4, 0.8);
            }
        }
    }
}

pub fn oasis(c: &mut Ctx) {
    let o = Vec2::new((VILLAGE.0 - c.origin.x) as f32, (VILLAGE.1 - c.origin.z) as f32);
    let y = c.ground(o);
    c.min_h = c.min_h.min(y - 2.0);
    c.max_h = c.max_h.max(y + 30.0);
    let mut b = Build { c, rng: Rng(0x3e1c_0106), o, y };
    let v = Vec2::new;

    b.observatory(v(-52.0, 0.0));
    b.bonfire();

    // Un pabellón por rey: Melchor, Gaspar y Baltasar.
    let courts = [(v(-20.0, -46.0), CRIMSON), (v(-14.0, 50.0), EMERALD), (v(26.0, 44.0), PURPLE)];
    for (at, color) in courts {
        b.pavilion(at, -at.normalize(), 7.2, 3.6, 11.5, color);
    }

    // El agua, con su orilla de palmeras.
    let pool = v(14.0, -44.0);
    b.lathe(pool, &[(13.0, 0.07), (0.0, 0.08)], 40, Vec2::ZERO, magic(Vec3::new(0.02, 0.10, 0.10)), [WATER, 0, 0, 0], false);
    b.lathe(pool, &[(12.4, 0.0), (12.9, 0.22), (13.8, 0.24), (15.6, -0.1)], 40, Vec2::ZERO, magic(SAND * 0.8), PLAINLY, false);
    let mut palms: Vec<Vec2> = Vec::new();
    for k in 0..19 {
        let a = k as f32 / 19.0 * TAU;
        palms.push(pool + Vec2::from_angle(a) * b.rng.range(15.5, 21.0));
    }
    for _ in 0..70 {
        let at = Vec2::from_angle(b.rng.next() * TAU) * b.rng.range(32.0, 116.0);
        palms.push(at);
    }
    let clear = |at: Vec2, r: f32| {
        // Libres: la salida de la caravana, el observatorio, los pabellones y el agua.
        !(at.x > 6.0 && at.y.abs() < 10.0 + r)
            && !(at.x > 34.0 && at.y.abs() < 36.0)
            && !(at.x < -33.0 && at.y.abs() < 17.0 + r)
            && courts.iter().all(|c| at.distance(c.0) > 12.5 + r)
            && at.distance(pool) > 14.5 + r
    };

    // Jaimas en dos corros, abiertas hacia el fuego.
    let mut tents: Vec<Vec2> = Vec::new();
    for (r, n, off) in [(72.0f32, 17, 0.0f32), (98.0, 21, 0.5)] {
        for k in 0..n {
            let a = (k as f32 + off) / n as f32 * TAU;
            let at = v(a.cos() * r, a.sin() * r) + v(b.rng.range(-4.0, 4.0), b.rng.range(-4.0, 4.0));
            if clear(at, 5.0) {
                b.jaima(at, -at.normalize());
                tents.push(at);
            }
        }
    }
    for at in palms {
        if clear(at, 0.0) && tents.iter().all(|t| t.distance(at) > 6.5) {
            let tall = b.rng.range(6.0, 12.5);
            b.palm(at, tall);
        }
    }

    // Avenida de antorchas hasta la caravana y corro alrededor de la plaza.
    let mut last: Option<[Vec3; 2]> = None;
    for k in 0..6 {
        let x = 13.0 + k as f32 * 7.2;
        for s in [-4.5, 4.5] {
            b.torch(v(x, s), 2.6);
        }
        let tips = [b.p(v(x, -4.5), 2.7), b.p(v(x, 4.5), 2.7)];
        if let Some(l) = last {
            b.lanterns(l[0], tips[0], 0.5);
            b.lanterns(l[1], tips[1], 0.5);
        }
        last = Some(tips);
    }
    for k in 0..18 {
        let d = Vec2::from_angle(k as f32 / 18.0 * TAU);
        if d.x > 0.93 || d.x < -0.9 {
            continue;
        }
        b.torch(d * 25.9, 2.6);
    }

    // Lo que falta por cargar: regalos, cofres y tinajas junto a la caravana.
    for k in 0..24 {
        let at = v(47.5 + 4.0 * b.rng.next(), 7.5 + 4.0 * b.rng.next());
        let s = b.rng.range(0.2, 0.55);
        b.gift(at, if k > 15 { 0.6 } else { 0.0 }, s);
    }
    for (k, (x, z)) in [(48.5, -8.5), (50.3, -9.4), (46.4, -9.0)].into_iter().enumerate() {
        let at = v(x, z);
        let axis = Vec2::from_angle(0.3 + k as f32 * 0.7);
        b.cuboid(at, 0.0, axis, v(0.62, 0.40), 0.62, magic(WOOD * 1.4), PLAINLY);
        b.cuboid(at, 0.56, axis, v(0.66, 0.44), 0.12, magic(GOLD), PLAINLY);
        b.cuboid(at, 0.0, axis, v(0.10, 0.43), 0.74, magic(GOLD), PLAINLY);
    }
    for _ in 0..12 {
        let at = v(b.rng.range(43.0, 52.0), -11.5 - 2.0 * b.rng.next());
        let s = b.rng.range(0.7, 1.2);
        b.jar(at, s);
    }
}

#[cfg(test)]
mod tests {
    use crate::{geo::{Projection, World}, town::build::build};

    #[test]
    fn campamento_ligero_y_habitado() {
        let proj = Projection::of(World::Desert, 0.0, 0.0);
        let t = build(proj.tile_at(14, -58.0, 0.0), &proj, &[]);
        assert!((10_000..160_000).contains(&t.verts.len()), "{} vértices", t.verts.len());
        assert!(t.chimneys.len() > 4 && t.lights.len() > 200);
        assert!(t.verts.iter().all(|v| v.pos.iter().all(|p| p.is_finite())));
    }
}
