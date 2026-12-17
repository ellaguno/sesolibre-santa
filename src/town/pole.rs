//! La aldea de Santa en el Polo Norte: taller, casas de elfos, establo,
//! árbol gigante y faroles de bastón. Todo se construye aquí, sin mapa.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::*;
use crate::terrain::build::VILLAGE;

/// Subtipos de la superficie MAGIC (primer byte de `seed`).
const CANDY: u8 = 0;
const GLOW: u8 = 1;
const ICE: u8 = 2;
const TOY: u8 = 3;
const GIFT: u8 = 4;

const RED: Vec3 = Vec3::new(0.50, 0.03, 0.025);
const GREEN: Vec3 = Vec3::new(0.03, 0.20, 0.07);
const GOLD: Vec3 = Vec3::new(0.75, 0.50, 0.12);
const CREAM: Vec3 = Vec3::new(0.78, 0.68, 0.50);
const WOOD: Vec3 = Vec3::new(0.20, 0.11, 0.055);
const SKIN: Vec3 = Vec3::new(0.62, 0.40, 0.29);
const JOLLY: [Vec3; 6] = [RED, GREEN, Vec3::new(0.06, 0.14, 0.42), GOLD, Vec3::new(0.34, 0.06, 0.30), Vec3::new(0.05, 0.30, 0.32)];

struct Build<'a, 'b> {
    c: &'a mut Ctx<'b>,
    rng: Rng,
    /// Centro de la aldea en coordenadas de la tesela, y nivel del suelo.
    o: Vec2,
    y: f32,
}

fn magic(color: Vec3) -> [u8; 4] {
    rgb(color, MAGIC)
}

impl Build<'_, '_> {
    fn p(&self, at: Vec2, y: f32) -> Vec3 {
        Vec3::new(self.o.x + at.x, self.y + y, self.o.y + at.y)
    }

    /// Sólido de revolución de eje vertical; `profile` va de abajo arriba (radio, altura).
    /// `lean` desplaza la punta, para los gorros torcidos.
    fn lathe(&mut self, at: Vec2, profile: &[(f32, f32)], sides: usize, lean: Vec2, color: [u8; 4], seed: [u8; 4], roof: bool) {
        if !self.c.full {
            return;
        }
        let top = profile[profile.len() - 1].1;
        let first = self.c.mesh.verts.len() as u32;
        let mut rows = Vec::new();
        for (k, &(r, y)) in profile.iter().enumerate() {
            let (a, b) = (profile[k.saturating_sub(1)], profile[(k + 1).min(profile.len() - 1)]);
            let (dr, dy) = (b.0 - a.0, b.1 - a.1);
            let t = ((y - profile[0].1) / (top - profile[0].1).max(0.01)).clamp(0.0, 1.0);
            let shift = at + lean * t * t;
            let mut row = Vec::new();
            for s in 0..=sides {
                let ang = s as f32 / sides as f32 * TAU;
                let d = Vec2::from_angle(ang);
                let n = Vec3::new(d.x * dy, -dr, d.y * dy).normalize_or(Vec3::Y);
                let pos = self.p(shift + d * r, y);
                self.c.mesh.vertex(pos, n, Vec2::new(ang * r.max(0.3), y), color, seed);
                row.push(pos);
            }
            rows.push(row);
        }
        let w = sides as u32 + 1;
        for k in 0..profile.len() as u32 - 1 {
            for s in 0..sides as u32 {
                let i = first + k * w + s;
                self.c.mesh.idx.extend([i, i + 1, i + w, i + 1, i + w + 1, i + w]);
                if roof {
                    let (k, s) = (k as usize, s as usize);
                    let (a, b, c, d) = (rows[k][s], rows[k][s + 1], rows[k + 1][s], rows[k + 1][s + 1]);
                    self.c.roofs.extend([[a, b, c], [b, d, c]]);
                }
            }
        }
        self.c.max_h = self.c.max_h.max(self.y + top + 4.0);
    }

    fn ball(&mut self, at: Vec2, y: f32, r: f32, color: [u8; 4], seed: [u8; 4]) {
        let prof: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 / 8.0 * PI - PI * 0.5).sin_cos()).map(|(s, c)| (c.max(0.0) * r, y + s * r)).collect();
        self.lathe(at, &prof, 12, Vec2::ZERO, color, seed, false);
    }

    fn cuboid(&mut self, at: Vec2, y: f32, axis: Vec2, half: Vec2, tall: f32, color: [u8; 4], seed: [u8; 4]) {
        if self.c.full {
            let base = self.p(at, y);
            self.c.mesh.boxy(base, axis, half, tall, color, seed);
        }
    }

    fn lamp(&mut self, at: Vec2, y: f32, color: Vec3, power: f32, radius: f32) {
        let (pos, phase) = (self.p(at, y), self.rng.next() * 0.79);
        self.c.light(pos, color, power, BULB, radius, phase);
    }

    /// Punto de luz redondo pegado a un muro: ventanita de ojo de buey.
    fn porthole(&mut self, at: Vec2, y: f32, out: Vec2, r: f32, color: Vec3, power: f32) {
        if !self.c.full {
            return;
        }
        let side = Vec3::new(-out.y, 0.0, out.x);
        let n = Vec3::new(out.x, 0.0, out.y);
        let mid = self.p(at + out * 0.05, y);
        for (r, push, col, seed) in [(r * 1.28, 0.0, magic(WOOD), [TOY, 0, 0, 0]), (r, 0.05, magic(color), [GLOW, (power * 255.0) as u8, 0, 0])] {
            let disc: Vec<(Vec3, Vec2)> = (0..14)
                .map(|k| Vec2::from_angle(k as f32 / 14.0 * TAU))
                .map(|d| (mid + n * push + (side * d.x + Vec3::Y * d.y) * r, d))
                .collect();
            self.c.mesh.fan(&disc, n, col, seed);
        }
    }

    /// Guirnalda de bombillas colgada entre dos puntos.
    fn garland(&mut self, a: Vec3, b: Vec3, sag: f32) {
        let n = (a.distance(b) / if self.c.full { 0.9 } else { 5.0 }).ceil() as usize;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            let p = a.lerp(b, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t);
            let phase = self.rng.next();
            self.c.light(p, BULBS[k % 5], 0.65, BULB, 0.07, phase);
        }
    }

    /// Nave de muros con ventanas y tejado a dos aguas que vuela.
    #[allow(clippy::too_many_arguments)]
    fn hall(&mut self, at: Vec2, axis: Vec2, half: Vec2, tall: f32, rise: f32, wall: Vec3, style: u8, seed: u32) {
        let side = axis.perp();
        // Contorno con el exterior a la derecha de cada lado.
        let ring = [at - axis * half.x - side * half.y, at + axis * half.x - side * half.y, at + axis * half.x + side * half.y, at - axis * half.x + side * half.y];
        let tag = [seed as u8, 215, 1 | style << 4, (tall * 2.0) as u8];
        self.c.max_h = self.c.max_h.max(self.y + tall + rise + 3.0);
        let eave = tall - 0.35;
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            let len = a.distance(b);
            let step = if self.c.full { 1.1 } else { 5.0 };
            let out = Vec2::new((b - a).y, -(b - a).x).normalize() * 0.6;
            for k in 0..(len / step) as usize {
                let p = self.p(a.lerp(b, (k as f32 + 0.5) * step / len) + out, eave);
                let phase = self.rng.next();
                self.c.light(p, BULBS[k % 5], 0.6, BULB, 0.07, phase);
            }
        }
        if !self.c.full {
            return;
        }
        let bay = BAY[style as usize];
        let color = rgb(wall, WALL);
        let (r0, r1) = (at - axis * half.x, at + axis * half.x);
        for i in 0..4 {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            let len = a.distance(b);
            let d = (b - a) / len;
            let n = Vec3::new(d.y, 0.0, -d.x);
            let bays = ((len - 0.5) / bay).floor() as i32;
            let u0 = -(len - bays as f32 * bay) * 0.5;
            let q = [(self.p(a, -0.5), Vec2::new(u0, -0.5)), (self.p(b, -0.5), Vec2::new(u0 + len, -0.5)), (self.p(b, tall), Vec2::new(u0 + len, tall)), (self.p(a, tall), Vec2::new(u0, tall))];
            self.c.mesh.wall(&q, n, bays, color, tag);
            if i % 2 == 1 {
                let r = if i == 1 { r1 } else { r0 };
                let tri = [(self.p(a, tall), Vec2::new(0.0, tall)), (self.p(b, tall), Vec2::new(len, tall)), (self.p(r, tall + rise), Vec2::new(len * 0.5, tall + rise))];
                self.c.mesh.wall(&tri, n, 0, color, [tag[0], tag[1], tag[2] | 0x80, tag[3]]);
            }
        }
        let over = 0.8;
        let drop = rise * over / half.y;
        let roof = rgb(Vec3::new(0.20, 0.06, 0.05), ROOF);
        for s in [-1.0, 1.0] {
            let pts = [
                self.p(at - axis * (half.x + over) + side * s * (half.y + over), tall - drop),
                self.p(at + axis * (half.x + over) + side * s * (half.y + over), tall - drop),
                self.p(at + axis * (half.x + over), tall + rise),
                self.p(at - axis * (half.x + over), tall + rise),
            ];
            let mut n = (pts[1] - pts[0]).cross(pts[2] - pts[0]).normalize();
            if n.y < 0.0 {
                n = -n;
            }
            self.c.mesh.fan(&pts.map(|p| (p, Vec2::new(p.x, p.z))), n, roof, tag);
            self.c.roofs.extend([[pts[0], pts[1], pts[2]], [pts[0], pts[2], pts[3]]]);
            // Ribete de bastón de caramelo en los bordes del tejado.
            for (a, b) in [(pts[0], pts[1]), (pts[0], pts[3]), (pts[1], pts[2])] {
                let m = (b - a).cross(Vec3::Y).normalize_or(Vec3::X);
                let low = Vec3::Y * 0.34;
                let len = a.distance(b);
                self.c.mesh.fan(&[(a - low, Vec2::ZERO), (b - low, Vec2::new(len, 0.0)), (b + low * 0.2, Vec2::new(len, 0.4)), (a + low * 0.2, Vec2::new(0.0, 0.4))], m, magic(CREAM), [CANDY, 0, 0, 0]);
            }
        }
    }

    /// Torre redonda con cúpula de gorro y bola dorada.
    fn turret(&mut self, at: Vec2, r: f32, tall: f32, wall: Vec3, hat: Vec3, lean: Vec2) {
        let tag = [(at.x * 7.0) as i32 as u8, 225, 0, (tall * 2.0) as u8];
        if self.c.full {
            let sides = 18usize;
            // Muro curvo: uv en metros a lo largo, ventanas contadas a la vuelta.
            let bays = (TAU * r / BAY[0]).floor().max(1.0);
            let first = self.c.mesh.verts.len() as u32;
            for s in 0..=sides {
                let t = s as f32 / sides as f32;
                let d = Vec2::from_angle(t * TAU);
                for y in [-0.5, tall] {
                    let p = self.p(at + d * r, y);
                    self.c.mesh.vertex(p, Vec3::new(d.x, 0.0, d.y), Vec2::new(t * bays * BAY[0], y), rgb(wall, WALL), tag);
                    self.c.mesh.verts.last_mut().unwrap().normal[3] = bays as i8;
                }
            }
            for s in 0..sides as u32 {
                let i = first + s * 2;
                self.c.mesh.idx.extend([i, i + 2, i + 1, i + 2, i + 3, i + 1]);
            }
        }
        self.lathe(at, &[(r * 1.02, tall - 0.5), (r * 1.1, tall - 0.4), (r * 1.1, tall), (r * 1.02, tall + 0.1)], 18, Vec2::ZERO, magic(CREAM), [CANDY, 0, 0, 0], false);
        let h = r * 2.3;
        self.lathe(at, &[(r * 1.28, tall - 0.2), (r * 1.18, tall + 0.1), (r * 0.80, tall + h * 0.30), (r * 0.42, tall + h * 0.62), (r * 0.16, tall + h * 0.88), (0.05, tall + h)], 18, lean, rgb(hat, ROOF), tag, true);
        self.ball(at + lean, tall + h + 0.25, 0.38, magic(GOLD), [GLOW, 110, 0, 0]);
        let n = if self.c.full { (r * 7.0) as usize } else { 4 };
        for k in 0..n {
            let d = Vec2::from_angle(k as f32 / n as f32 * TAU);
            let col = BULBS[k % 5];
            self.lamp(at + d * r * 1.32, tall - 0.35, col, 0.6, 0.07);
        }
    }

    fn elf_house(&mut self, at: Vec2, face: Vec2) {
        let r = self.rng.range(2.4, 3.3);
        let tall = self.rng.range(2.1, 2.7);
        let wall = [CREAM, CREAM * 0.8, Vec3::new(0.55, 0.36, 0.25), Vec3::new(0.50, 0.55, 0.50)][(self.rng.next() * 3.99) as usize];
        let hat = JOLLY[(self.rng.next() * 5.99) as usize] * 0.9;
        self.lathe(at, &[(r * 1.04, -0.4), (r, 0.0), (r * 0.94, tall * 0.5), (r, tall)], 16, Vec2::ZERO, magic(wall), [TOY, 0, 0, 0], false);
        let lean = Vec2::from_angle(self.rng.next() * TAU) * self.rng.range(0.3, 1.5);
        let h = r * self.rng.range(2.1, 3.0);
        let tag = [0, 0, 0, 5];
        self.lathe(at, &[(r * 1.22, tall - 0.55), (r * 1.50, tall - 0.50), (r * 1.34, tall + 0.10), (r * 0.92, tall + h * 0.34), (r * 0.5, tall + h * 0.66), (r * 0.2, tall + h * 0.9), (0.04, tall + h)], 18, lean, rgb(hat, ROOF), tag, true);
        self.ball(at + lean, tall + h + 0.1, 0.24, magic(Vec3::splat(0.85)), [TOY, 0, 0, 0]);
        // Puerta redonda y ventanas.
        let door = JOLLY[(self.rng.next() * 5.99) as usize];
        self.porthole(at + face * r * 1.0, 0.85, face, 0.72, door, 0.03);
        self.lamp(at + face * (r + 0.35) + face.perp() * 0.95, 1.5, Vec3::new(1.0, 0.65, 0.3), 0.8, 0.10);
        for a in [-0.95f32, 0.95, 2.2, -2.2] {
            if self.rng.next() < 0.8 {
                let d = Vec2::from_angle(a).rotate(face);
                let w = self.rng.range(0.25, 0.75);
                self.porthole(at + d * r * 0.97, 1.35, d, 0.40, Vec3::new(1.0, 0.58, 0.24), w);
            }
        }
        // Chimenea torcida con humo, donde también caben regalos.
        let q = at + face.perp() * r * 0.85;
        self.cuboid(q, tall - 0.3, Vec2::X, Vec2::splat(0.27), 2.6, rgb(Vec3::new(0.24, 0.15, 0.12), SOLID), [1, 0, 0, 0]);
        if self.c.full {
            let tip = self.p(q, tall + 2.3);
            self.c.chimneys.push(tip);
            for k in 0..6 {
                let (a, b) = (self.rng.next(), self.rng.next());
                self.c.smoke.push(Puff { pos: tip.to_array(), misc: [q8(k as f32 / 6.0), q8(0.5 + a * 0.4), q8(b), 0] });
            }
        }
    }

    /// Farol con forma de bastón de caramelo.
    fn cane(&mut self, at: Vec2, toward: Vec2) -> Vec3 {
        let tall = 3.6;
        self.lathe(at, &[(0.13, -0.2), (0.12, tall)], 10, Vec2::ZERO, magic(CREAM), [CANDY, 1, 0, 0], false);
        if self.c.full {
            // La curva, en cuentas solapadas.
            for k in 0..=9 {
                let a = k as f32 / 9.0 * PI;
                let c = at + toward * (0.55 - 0.55 * a.cos());
                let y = tall + 0.55 * a.sin();
                self.ball(c, y, 0.135, magic(if k % 2 == 0 { RED } else { CREAM }), [TOY, 0, 0, 0]);
            }
        }
        let tip = at + toward * 1.1;
        let p = self.p(tip, tall - 0.35);
        let phase = self.rng.next();
        self.c.light(p, Vec3::new(1.0, 0.66, 0.34), 1.0, LAMP, 0.2, phase);
        self.p(at, tall + 0.3)
    }

    fn gift(&mut self, at: Vec2, y: f32, s: f32) {
        let axis = Vec2::from_angle(self.rng.next() * TAU);
        let (a, b) = ((self.rng.next() * 5.99) as usize, (self.rng.next() * 5.0) as u8);
        let half = Vec2::new(s, s * self.rng.range(0.7, 1.0));
        let tall = s * self.rng.range(1.2, 2.0);
        self.cuboid(at, y, axis, half, tall, magic(JOLLY[a]), [TOY, b, 0, 0]);
        let ribbon = magic(if a == 3 { RED } else { GOLD });
        self.cuboid(at, y, axis, Vec2::new(half.x * 1.03, s * 0.13), tall * 1.03, ribbon, [GIFT, 0, 0, 0]);
        self.cuboid(at, y, axis, Vec2::new(s * 0.13, half.y * 1.03), tall * 1.03, ribbon, [GIFT, 0, 0, 0]);
    }

    fn elf(&mut self, at: Vec2, face: Vec2, wave: bool) {
        if !self.c.full {
            return;
        }
        let k = self.rng.range(0.85, 1.1);
        let coat = JOLLY[(self.rng.next() * 5.99) as usize];
        let toy = [TOY, 0, 0, 0];
        let side = face.perp();
        for s in [-1.0, 1.0] {
            self.cuboid(at + side * 0.09 * s * k, 0.0, face, Vec2::new(0.10, 0.055) * k, 0.10 * k, magic(WOOD), toy);
            self.cuboid(at + side * 0.09 * s * k, 0.08, face, Vec2::new(0.05, 0.05) * k, 0.30 * k, magic(Vec3::new(0.55, 0.5, 0.45)), toy);
        }
        self.lathe(at, &[(0.25 * k, 0.34 * k), (0.21 * k, 0.5 * k), (0.15 * k, 0.78 * k), (0.05 * k, 0.84 * k)], 10, Vec2::ZERO, magic(coat), toy, false);
        self.lathe(at, &[(0.262 * k, 0.33 * k), (0.262 * k, 0.39 * k)], 10, Vec2::ZERO, magic(Vec3::splat(0.8)), toy, false);
        for s in [-1.0f32, 1.0] {
            let up = wave && s > 0.0;
            for j in 0..4 {
                let t = j as f32 / 3.0;
                let c = at + side * s * (0.17 + 0.14 * t) * k + face * 0.05 * t;
                let y = (0.72 + if up { 0.34 * t } else { -0.26 * t }) * k;
                self.ball(c, y, 0.052 * k, magic(if j == 3 { CREAM } else { coat }), toy);
            }
        }
        self.ball(at, 0.96 * k, 0.15 * k, magic(SKIN), toy);
        self.ball(at + face * 0.145 * k, 0.955 * k, 0.03 * k, magic(SKIN * Vec3::new(1.2, 0.8, 0.8)), toy);
        let lean = -face * 0.16 + side * self.rng.range(-0.1, 0.1);
        self.lathe(at, &[(0.165 * k, 1.02 * k), (0.165 * k, 1.07 * k), (0.11 * k, 1.20 * k), (0.05 * k, 1.36 * k), (0.01, 1.46 * k)], 10, lean, magic(coat), toy, false);
        self.ball(at + lean, 1.48 * k, 0.045 * k, magic(Vec3::splat(0.85)), toy);
    }

    fn snowman(&mut self, at: Vec2, face: Vec2) {
        let (snow, toy) = (magic(Vec3::new(0.84, 0.86, 0.90)), [TOY, 0, 0, 0]);
        self.ball(at, 0.5, 0.62, snow, toy);
        self.ball(at, 1.3, 0.44, snow, toy);
        self.ball(at, 1.95, 0.30, snow, toy);
        let side = face.perp();
        for s in [-1.0, 1.0] {
            self.ball(at + face * 0.27 + side * s * 0.10, 2.03, 0.035, magic(Vec3::splat(0.02)), toy);
        }
        self.cuboid(at + face * 0.40, 1.92, face, Vec2::new(0.16, 0.03), 0.055, magic(Vec3::new(0.65, 0.20, 0.02)), toy);
        self.lathe(at, &[(0.32, 1.60), (0.33, 1.72)], 10, Vec2::ZERO, magic(RED), toy, false);
        self.lathe(at, &[(0.36, 2.18), (0.36, 2.22), (0.21, 2.22), (0.21, 2.62), (0.0, 2.63)], 12, Vec2::ZERO, magic(Vec3::splat(0.03)), toy, false);
    }
}

pub fn village(c: &mut Ctx) {
    let o = Vec2::new((VILLAGE.0 - c.origin.x) as f32, (VILLAGE.1 - c.origin.z) as f32);
    let y = c.ground(o);
    c.min_h = c.min_h.min(y - 2.0);
    c.max_h = c.max_h.max(y + 40.0);
    let mut b = Build { c, rng: Rng(0x5a17_a000), o, y };
    let v = Vec2::new;

    // El taller, con su torre del reloj y cuatro torreones.
    let shop = v(-50.0, 0.0);
    b.hall(shop, v(0.0, 1.0), v(24.0, 9.0), 9.6, 8.5, Vec3::new(0.42, 0.07, 0.05), 3, 77);
    b.hall(shop + v(-2.0, -33.0), v(0.0, 1.0), v(9.5, 6.5), 6.4, 5.5, Vec3::new(0.10, 0.22, 0.12), 0, 31);
    b.hall(shop + v(-2.0, 33.0), v(0.0, 1.0), v(9.5, 6.5), 6.4, 5.5, Vec3::new(0.12, 0.18, 0.30), 0, 59);
    for (s, lean) in [(v(9.0, -24.0), v(0.8, -0.8)), (v(9.0, 24.0), v(0.8, 0.8)), (v(-9.0, -24.0), v(0.0, 0.0)), (v(-9.0, 24.0), v(0.0, 0.0))] {
        b.turret(shop + s, 3.4, 13.5, CREAM * 0.9, RED * 0.8, lean);
    }
    let tower = shop + v(11.0, 0.0);
    b.turret(tower, 4.4, 21.0, Vec3::new(0.46, 0.09, 0.06), GREEN, Vec2::ZERO);
    // Reloj: carátula encendida con sus doce marcas y agujas casi en las doce.
    let face = tower + v(4.45, 0.0);
    b.porthole(face, 17.6, Vec2::X, 1.75, Vec3::new(1.0, 0.80, 0.48), 0.55);
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        b.cuboid(face + v(0.14, a.sin() * 1.42), 17.6 + a.cos() * 1.42 - 0.11, Vec2::X, v(0.03, 0.06), 0.22, magic(Vec3::splat(0.02)), [TOY, 0, 0, 0]);
    }
    b.cuboid(face + v(0.16, 0.0), 17.5, Vec2::X, v(0.03, 0.05), 1.35, magic(Vec3::splat(0.02)), [TOY, 0, 0, 0]);
    b.cuboid(face + v(0.16, -0.12), 17.5, Vec2::X, v(0.03, 0.08), 0.85, magic(Vec3::splat(0.02)), [TOY, 0, 0, 0]);
    // Gran puerta con luz dentro y alfombra de regalos.
    b.porthole(tower + v(4.45, 0.0), 1.6, Vec2::X, 1.9, Vec3::new(1.0, 0.60, 0.26), 0.4);
    for s in [-1.0f32, 1.0] {
        b.lathe(tower + v(5.2, s * 2.7), &[(0.34, -0.3), (0.30, 4.4)], 12, Vec2::ZERO, magic(CREAM), [CANDY, 1, 0, 0], false);
        b.ball(tower + v(5.2, s * 2.7), 4.7, 0.45, magic(GOLD), [GLOW, 120, 0, 0]);
        for k in 0..26 {
            let r = b.rng.next();
            let at = tower + v(7.0 + 4.5 * b.rng.next(), s * (4.5 + 5.0 * b.rng.next()));
            let size = 0.22 + 0.5 * r * r;
            let lift = if k > 16 { 0.75 } else { 0.0 };
            b.gift(at, lift, size);
        }
    }
    // Chimeneas de caramelo del taller.
    for z in [-14.0, 13.0] {
        let at = shop + v(-4.5, z);
        b.lathe(at, &[(0.95, 11.0), (0.85, 20.0), (1.05, 20.1), (1.05, 20.7), (0.8, 20.8)], 14, Vec2::ZERO, magic(CREAM), [CANDY, 1, 0, 0], false);
        if b.c.full {
            let tip = b.p(at, 20.9);
            b.c.chimneys.push(tip);
            for k in 0..10 {
                let r = b.rng.next();
                b.c.smoke.push(Puff { pos: tip.to_array(), misc: [q8(k as f32 / 10.0), 255, q8(r), 0] });
            }
        }
    }

    // Casa de Santa y establo.
    b.hall(v(-14.0, -50.0), v(1.0, 0.0), v(8.5, 5.5), 5.6, 5.2, CREAM * 0.85, 1, 12);
    b.turret(v(-23.5, -46.5), 2.6, 8.0, CREAM * 0.85, RED * 0.8, v(-0.6, 0.6));
    b.hall(v(-12.0, 52.0), v(1.0, 0.0), v(13.0, 4.8), 4.2, 3.6, WOOD * 1.6, 1, 140);
    for k in 0..7 {
        let at = v(-23.0 + k as f32 * 3.7, 44.0);
        b.cuboid(at, 0.0, Vec2::X, v(0.07, 0.07), 1.2, magic(WOOD), [TOY, 0, 0, 0]);
        b.cuboid(at + v(1.85, 0.0), 0.95, Vec2::X, v(1.85, 0.04), 0.12, magic(WOOD), [TOY, 0, 0, 0]);
        b.cuboid(at + v(1.85, 0.0), 0.50, Vec2::X, v(1.85, 0.04), 0.12, magic(WOOD), [TOY, 0, 0, 0]);
    }
    // Observatorio de vidrio verde: desde ahí se ve quién se portó bien.
    let dome = v(-66.0, -62.0);
    b.lathe(dome, &[(6.2, -0.5), (6.0, 4.5), (6.4, 4.6), (6.4, 5.1), (5.8, 5.2)], 24, Vec2::ZERO, magic(CREAM * 0.8), [TOY, 0, 0, 0], false);
    let cap: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 / 8.0 * PI * 0.5).sin_cos()).map(|(s, c)| (5.8 * c, 5.2 + 5.8 * s)).collect();
    b.lathe(dome, &cap, 24, Vec2::ZERO, magic(Vec3::new(0.12, 0.85, 0.50)), [GLOW, 70, 1, 0], true);
    // Torre del correo: aquí llegan las cartas.
    b.turret(v(-64.0, 64.0), 3.0, 17.0, Vec3::new(0.14, 0.20, 0.36), GOLD * 0.5, v(1.2, 0.0));

    // Árbol gigante en la plaza.
    let tall = 24.0;
    for k in 0..7 {
        let t = k as f32 / 7.0;
        let (r, y0) = (7.6 * (1.0 - t) + 0.9, 1.6 + t * 20.0);
        b.lathe(Vec2::ZERO, &[(r * 0.6, y0 + 0.5), (r, y0), (r * 0.45, y0 + 3.2), (0.1, y0 + 4.6)], 18, Vec2::ZERO, rgb(Vec3::new(0.03, 0.085, 0.045), FOLIAGE), [0; 4], false);
    }
    b.lathe(Vec2::ZERO, &[(0.8, -0.3), (0.6, 2.4)], 10, Vec2::ZERO, magic(WOOD), [TOY, 0, 0, 0], false);
    let count = if b.c.full { 420 } else { 60 };
    for k in 0..count {
        let t = (k as f32 + 0.5) / count as f32;
        let a = t * 75.0;
        let r = 8.0 * (1.0 - t) + 0.5;
        b.lamp(v(a.cos() * r, a.sin() * r), 1.6 + t * (tall - 1.5), if k % 3 == 0 { Vec3::new(1.0, 0.74, 0.38) } else { BULBS[k % 5] }, 0.75, 0.11);
    }
    for k in 0..46 {
        let t = b.rng.next();
        let a = b.rng.next() * TAU;
        let r = 7.7 * (1.0 - t) + 0.6;
        b.ball(v(a.cos() * r, a.sin() * r), 1.7 + t * 20.0, 0.26, magic(JOLLY[k % 6] * 1.3), [GIFT, 0, 0, 0]);
    }
    let star = b.p(Vec2::ZERO, tall + 1.6);
    b.c.light(star, Vec3::new(1.0, 0.86, 0.5), 1.0, PLAIN, 0.75, 0.0);
    b.ball(Vec2::ZERO, tall + 1.6, 0.55, magic(GOLD), [GLOW, 255, 0, 0]);
    for k in 0..34 {
        let a = k as f32 / 34.0 * TAU;
        let (r, s) = (b.rng.range(5.0, 8.5), b.rng.range(0.25, 0.8));
        b.gift(v(a.cos() * r, a.sin() * r), 0.0, s);
    }

    // Pista de hielo con su valla de luces.
    let rink = v(10.0, -34.0);
    b.lathe(rink, &[(10.5, 0.10), (0.0, 0.11)], 40, Vec2::ZERO, magic(Vec3::new(0.30, 0.48, 0.60)), [ICE, 0, 0, 0], false);
    b.lathe(rink, &[(10.4, 0.0), (10.5, 0.42), (10.9, 0.45), (11.3, 0.0)], 40, Vec2::ZERO, magic(Vec3::new(0.84, 0.86, 0.90)), [TOY, 0, 0, 0], false);

    // Casas de elfos en dos arcos, mirando a la plaza.
    for (r, n, off) in [(72.0f32, 15, 0.0f32), (98.0, 20, 0.5)] {
        for k in 0..n {
            let a = (k as f32 + off) / n as f32 * TAU;
            let at = v(a.cos() * r, a.sin() * r);
            // Libres: el taller, el paso de salida y los edificios grandes.
            let free = |c: Vec2, d: f32| at.distance(c) > d;
            if at.x > 30.0 && at.y.abs() < 42.0 || at.x < -36.0 && at.y.abs() < 50.0 || !free(v(-14.0, -50.0), 20.0) || !free(v(-12.0, 52.0), 24.0) || !free(dome, 16.0) || !free(v(-64.0, 64.0), 12.0) {
                continue;
            }
            let jitter = v(b.rng.range(-4.0, 4.0), b.rng.range(-4.0, 4.0));
            let spot = at + jitter;
            b.elf_house(spot, -spot.normalize());
        }
    }

    // Avenida de bastones hasta el trineo, con guirnaldas cruzadas.
    let mut last: Option<[Vec3; 2]> = None;
    for k in 0..6 {
        let x = 13.0 + k as f32 * 7.2;
        let tips = [b.cane(v(x, -5.6), v(0.0, 1.0)), b.cane(v(x, 5.6), v(0.0, -1.0))];
        if let Some(l) = last {
            b.garland(l[0], tips[0], 0.7);
            b.garland(l[1], tips[1], 0.7);
        }
        b.garland(tips[0] + Vec3::Y * 0.2, tips[1] + Vec3::Y * 0.2, 0.9);
        last = Some(tips);
    }
    for k in 0..18 {
        let a = k as f32 / 18.0 * TAU;
        let d = v(a.cos(), a.sin());
        if d.x > 0.93 || (d.x < -0.9) {
            continue;
        }
        b.cane(d * 27.0, -d);
    }

    // El mismísimo Polo, junto al trineo.
    let pole = v(49.5, -10.5);
    b.lathe(pole, &[(0.26, -0.3), (0.24, 5.2)], 14, Vec2::ZERO, magic(CREAM), [CANDY, 1, 0, 0], false);
    b.ball(pole, 5.6, 0.52, magic(GOLD), [GLOW, 100, 0, 0]);
    b.lathe(pole, &[(1.5, 0.0), (1.35, 0.35), (0.3, 0.45)], 18, Vec2::ZERO, magic(Vec3::new(0.84, 0.86, 0.90)), [TOY, 0, 0, 0], false);
    let top = b.p(pole, 5.6);
    b.c.light(top, Vec3::new(1.0, 0.8, 0.4), 0.8, PLAIN, 0.3, 0.0);

    // Montones de regalos por cargar y los elfos en lo suyo.
    for k in 0..22 {
        let at = v(47.0 + 4.5 * b.rng.next(), 6.5 + 4.0 * b.rng.next());
        let s = b.rng.range(0.2, 0.55);
        b.gift(at, if k > 14 { 0.6 } else { 0.0 }, s);
    }
    let crew = [(51.5, -4.0), (52.0, 5.0), (50.3, 4.0), (48.6, -2.5), (44.0, 3.0), (45.0, -7.6), (52.5, -8.0), (53.2, 8.5)];
    for (k, (x, z)) in crew.into_iter().enumerate() {
        let at = v(x, z);
        b.elf(at, (v(58.0, -2.0) - at).normalize(), k % 2 == 0);
    }
    for _ in 0..44 {
        let a = b.rng.next() * TAU;
        let r = b.rng.range(10.0, 40.0);
        let at = v(a.cos() * r, a.sin() * r);
        if at.x < -34.0 {
            continue;
        }
        let look = Vec2::from_angle(b.rng.next() * TAU);
        let wave = b.rng.next() < 0.3;
        b.elf(at, look, wave);
    }
    for k in 0..7 {
        let a = k as f32 * 0.9 + 0.5;
        b.elf(rink + v(a.cos(), a.sin()) * (3.0 + k as f32), Vec2::from_angle(a + 1.6), true);
    }
    for (x, z) in [(30.0, 12.0), (24.0, -15.0), (-6.0, 30.0), (40.0, -13.0)] {
        let at = v(x, z);
        b.snowman(at, (v(58.0, 0.0) - at).normalize());
    }
}
