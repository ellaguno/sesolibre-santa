//! Construcción de una tesela de población en CPU: edificios, calles,
//! farolas, árboles de parque y luces a partir del mapa vectorial.
//!
//! Todo queda relativo al centro de la tesela. Las teselas "completas"
//! (nivel 14) llevan geometría; las lejanas (nivel 13) solo puntos de luz.

#[path = "camp.rs"]
mod camp;
#[path = "moon.rs"]
mod moon;
#[path = "pole.rs"]
mod pole;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec2, Vec3};

use crate::{
    geo::{Projection, TileKey, World},
    terrain::build::{HeightField, VILLAGE},
    vector::{self, Kind},
};

pub const WALL: u8 = 0;
pub const ROOF: u8 = 1;
pub const ROAD: u8 = 2;
pub const SOLID: u8 = 3;
pub const FOLIAGE: u8 = 4;
pub const SIGN: u8 = 5;
/// Superficies de la aldea del Polo: rayas de bastón, vidrio de color, hielo.
pub const MAGIC: u8 = 6;

pub const LAMP: u8 = 0;
pub const WINDOW: u8 = 1;
pub const BULB: u8 = 2;
/// Lámpara de semáforo: enciende según el ciclo de su cruce.
pub const SIGNAL: u8 = 3;
/// Luz simple sin parpadeo (faros, chispas).
pub const PLAIN: u8 = 4;
/// Destello que se repite cada pocos segundos; la fase lo retrasa.
pub const FLASH: u8 = 5;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct TownVertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4],
    /// Muro: (metros a lo largo, metros sobre el suelo). Calle: (a lo largo, a lo ancho).
    pub uv: [f32; 2],
    /// rgb (raíz cuadrada del albedo) y tipo de superficie.
    pub color: [u8; 4],
    /// Edificio: azar, azar, adornos, altura (0.5 m). Calle: medio ancho (1/8 m), banderas, separación de farolas.
    pub seed: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Light {
    pub pos: [f32; 3],
    /// rgb y brillo.
    pub color: [u8; 4],
    /// tipo, radio (cm), fase del parpadeo, sin uso.
    pub misc: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Puff {
    pub pos: [f32; 3],
    /// fase, tamaño, azar, sin uso.
    pub misc: [u8; 4],
}

/// Eje de una calle transitable, para los coches.
pub struct RoadPath {
    /// Puntos del eje relativos al centro de la tesela, ya sobre el firme.
    pub pts: Vec<Vec3>,
    /// Distancia acumulada hasta cada punto.
    pub cum: Vec<f32>,
    pub half: f32,
    /// Velocidad de crucero (m/s) y coches por kilómetro.
    pub speed: f32,
    pub density: f32,
    /// Semáforos: (distancia a lo largo, fase del ciclo).
    pub signals: Vec<(f32, u8)>,
}

/// Estado de un semáforo: 0 verde, 1 ámbar, 2 rojo. El shader de luces usa
/// la misma fórmula.
pub const BLOCK: usize = 128;

pub fn signal_state(time: f32, phase: u8) -> u8 {
    let t = (time / 40.0 + phase as f32 / 256.0).fract();
    if t < 0.42 {
        0
    } else if t < 0.5 {
        1
    } else {
        2
    }
}

/// Triángulos de los tejados en una rejilla, para posarse o chocar con ellos.
#[derive(Default)]
pub struct Roofs {
    tris: Vec<[Vec3; 3]>,
    /// Por celda, índices de los triángulos que la tocan.
    cells: Vec<Vec<u32>>,
    size: f32,
}

const ROOF_CELLS: usize = 64;

impl Roofs {
    fn new(tris: Vec<[Vec3; 3]>, size: f32) -> Self {
        let mut me = Self { cells: vec![Vec::new(); ROOF_CELLS * ROOF_CELLS], tris, size };
        for (i, t) in me.tris.iter().enumerate() {
            let lo = t[0].min(t[1]).min(t[2]);
            let hi = t[0].max(t[1]).max(t[2]);
            for y in me.cell(lo.z)..=me.cell(hi.z) {
                for x in me.cell(lo.x)..=me.cell(hi.x) {
                    me.cells[y * ROOF_CELLS + x].push(i as u32);
                }
            }
        }
        me
    }

    fn cell(&self, v: f32) -> usize {
        (((v / self.size + 0.5) * ROOF_CELLS as f32) as isize).clamp(0, ROOF_CELLS as isize - 1) as usize
    }

    /// Altura del tejado más alto sobre un punto local.
    pub fn at(&self, x: f32, z: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for &i in self.cells.get(self.cell(z) * ROOF_CELLS + self.cell(x))? {
            let [a, b, c] = self.tris[i as usize];
            let det = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
            if det.abs() < 1e-6 {
                continue;
            }
            let u = ((b.z - c.z) * (x - c.x) + (c.x - b.x) * (z - c.z)) / det;
            let v = ((c.z - a.z) * (x - c.x) + (a.x - c.x) * (z - c.z)) / det;
            if u >= -1e-3 && v >= -1e-3 && u + v <= 1.001 {
                let y = a.y * u + b.y * v + c.y * (1.0 - u - v);
                best = Some(best.map_or(y, |b| b.max(y)));
            }
        }
        best
    }
}

pub struct TownData {
    pub key: TileKey,
    pub origin: DVec3,
    pub size: f32,
    pub min_h: f32,
    pub max_h: f32,
    pub verts: Vec<TownVertex>,
    pub indices: Vec<u32>,
    pub lights: Vec<Light>,
    pub smoke: Vec<Puff>,
    pub elves: Vec<super::elves::Elf>,
    pub buildings: u32,
    /// Rejilla BLOCK×BLOCK: altura de lo construido en unidades de 2 m, 0 = libre.
    pub blocked: Vec<u8>,
    pub roads: Vec<RoadPath>,
    /// Bocas de chimenea (relativas al centro de la tesela).
    pub chimneys: Vec<Vec3>,
    pub roofs: Roofs,
}

pub(super) fn mix(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

/// Generador pequeño y determinista: el mismo edificio sale siempre igual.
pub(crate) struct Rng(pub u32);

impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 = mix(self.0.wrapping_add(0x9e37_79b9));
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

fn q8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn rgb(c: Vec3, a: u8) -> [u8; 4] {
    [q8(c.x.sqrt()), q8(c.y.sqrt()), q8(c.z.sqrt()), a]
}

#[derive(Default)]
struct Mesh {
    verts: Vec<TownVertex>,
    idx: Vec<u32>,
}

impl Mesh {
    fn vertex(&mut self, pos: Vec3, n: Vec3, uv: Vec2, color: [u8; 4], seed: [u8; 4]) -> u32 {
        let n = (n * 127.0).round();
        self.verts.push(TownVertex { pos: pos.to_array(), normal: [n.x as i8, n.y as i8, n.z as i8, 0], uv: uv.to_array(), color, seed });
        self.verts.len() as u32 - 1
    }

    /// Polígono plano convexo (abanico) con una normal común.
    fn fan(&mut self, pts: &[(Vec3, Vec2)], n: Vec3, color: [u8; 4], seed: [u8; 4]) {
        let first = self.verts.len() as u32;
        for (p, uv) in pts {
            self.vertex(*p, n, *uv, color, seed);
        }
        for i in 1..pts.len() as u32 - 1 {
            self.idx.extend([first, first + i, first + i + 1]);
        }
    }

    /// Muro vertical con `bays` vanos de ventana; negativo si lleva la puerta.
    fn wall(&mut self, pts: &[(Vec3, Vec2)], n: Vec3, bays: i32, color: [u8; 4], seed: [u8; 4]) {
        let first = self.verts.len();
        self.fan(pts, n, color, seed);
        for v in &mut self.verts[first..] {
            v.normal[3] = bays.clamp(-127, 127) as i8;
        }
    }

    /// Caja alineada a dos ejes horizontales.
    #[allow(clippy::too_many_arguments)]
    fn boxy(&mut self, base: Vec3, ax: Vec2, half: Vec2, height: f32, color: [u8; 4], seed: [u8; 4]) {
        let (a, b) = (Vec3::new(ax.x, 0.0, ax.y), Vec3::new(-ax.y, 0.0, ax.x));
        let c = |sa: f32, sb: f32, y: f32| base + a * half.x * sa + b * half.y * sb + Vec3::Y * y;
        for (n, s) in [(a, [(1., -1.), (1., 1.)]), (-a, [(-1., 1.), (-1., -1.)]), (b, [(1., 1.), (-1., 1.)]), (-b, [(-1., -1.), (1., -1.)])] {
            let p = [c(s[0].0, s[0].1, 0.0), c(s[1].0, s[1].1, 0.0), c(s[1].0, s[1].1, height), c(s[0].0, s[0].1, height)];
            self.fan(&p.map(|p| (p, Vec2::ZERO)), n, color, seed);
        }
        let top = [c(-1., -1., height), c(1., -1., height), c(1., 1., height), c(-1., 1., height)];
        self.fan(&top.map(|p| (p, Vec2::ZERO)), Vec3::Y, color, seed);
    }
}

fn area(ring: &[Vec2]) -> f32 {
    let n = ring.len();
    (0..n).map(|i| ring[i].perp_dot(ring[(i + 1) % n])).sum::<f32>() * 0.5
}

/// Triangulación por recorte de orejas de un polígono simple de área positiva.
fn triangulate(ring: &[Vec2]) -> Vec<[usize; 3]> {
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut tris = Vec::with_capacity(ring.len());
    let mut guard = 0;
    while left.len() > 3 && guard < 10_000 {
        guard += 1;
        let n = left.len();
        let mut cut = None;
        for i in 0..n {
            let (a, b, c) = (ring[left[(i + n - 1) % n]], ring[left[i]], ring[left[(i + 1) % n]]);
            if (b - a).perp_dot(c - b) <= 1e-6 {
                continue;
            }
            let inside = |p: Vec2| (b - a).perp_dot(p - a) >= 0.0 && (c - b).perp_dot(p - b) >= 0.0 && (a - c).perp_dot(p - c) >= 0.0;
            if left.iter().all(|&k| k == left[(i + n - 1) % n] || k == left[i] || k == left[(i + 1) % n] || !inside(ring[k])) {
                cut = Some(i);
                break;
            }
        }
        // Polígono degenerado: se corta cualquier vértice para terminar.
        let i = cut.unwrap_or(0);
        tris.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    if left.len() == 3 {
        tris.push([left[0], left[1], left[2]]);
    }
    tris
}

fn inside(rings: &[Vec<Vec2>], p: Vec2) -> bool {
    let mut odd = false;
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                odd = !odd;
            }
        }
    }
    odd
}

/// Recorta una polilínea al cuadrado de la tesela (en metros locales).
fn clip(line: &[Vec2], half: f32) -> Vec<Vec<Vec2>> {
    let mut out: Vec<Vec<Vec2>> = Vec::new();
    let mut open = false;
    for w in line.windows(2) {
        let (a, d) = (w[0], w[1] - w[0]);
        let (mut t0, mut t1) = (0f32, 1f32);
        let mut ok = true;
        for (p, q) in [(-d.x, a.x + half), (d.x, half - a.x), (-d.y, a.y + half), (d.y, half - a.y)] {
            if p == 0.0 {
                ok &= q >= 0.0;
            } else if p < 0.0 {
                t0 = t0.max(q / p);
            } else {
                t1 = t1.min(q / p);
            }
        }
        if !ok || t0 >= t1 {
            open = false;
            continue;
        }
        if !open || t0 > 0.0 {
            out.push(vec![a + d * t0]);
        }
        out.last_mut().unwrap().push(a + d * t1);
        open = t1 >= 1.0;
    }
    out
}

struct Ctx<'a> {
    hf: &'a HeightField,
    origin: DVec3,
    mesh: Mesh,
    lights: Vec<Light>,
    smoke: Vec<Puff>,
    elves: Vec<super::elves::Elf>,
    chimneys: Vec<Vec3>,
    roofs: Vec<[Vec3; 3]>,
    full: bool,
    /// Cajas de adorno que aún caben en la tesela (memoria de la GPU).
    spare: i32,
    /// Lugar frío: casas de madera y contraventanas.
    alpine: bool,
    min_h: f32,
    max_h: f32,
}

impl Ctx<'_> {
    fn ground(&self, p: Vec2) -> f32 {
        self.hf.at(self.origin.x + p.x as f64, self.origin.z + p.y as f64)
    }

    fn light(&mut self, pos: Vec3, color: Vec3, power: f32, kind: u8, radius: f32, phase: f32) {
        self.min_h = self.min_h.min(pos.y);
        self.max_h = self.max_h.max(pos.y);
        self.lights.push(Light {
            pos: pos.to_array(),
            color: [q8(color.x), q8(color.y), q8(color.z), q8(power)],
            misc: [kind, (radius * 100.0).clamp(1.0, 255.0) as u8, q8(phase), 0],
        });
    }
}

const WALLS: [Vec3; 8] = [
    Vec3::new(0.62, 0.56, 0.45),
    Vec3::new(0.70, 0.66, 0.58),
    Vec3::new(0.58, 0.45, 0.30),
    Vec3::new(0.66, 0.50, 0.44),
    Vec3::new(0.50, 0.52, 0.50),
    Vec3::new(0.55, 0.58, 0.48),
    Vec3::new(0.74, 0.72, 0.68),
    Vec3::new(0.40, 0.28, 0.20),
];
const BRICKS: [Vec3; 4] = [Vec3::new(0.34, 0.13, 0.08), Vec3::new(0.27, 0.11, 0.08), Vec3::new(0.42, 0.28, 0.17), Vec3::new(0.30, 0.17, 0.12)];
/// Ancho de vano y alto de piso de cada estilo (los mismos que en town.wgsl).
const BAY: [f32; 8] = [3.0, 2.8, 3.6, 2.4, 2.5, 3.8, 3.2, 1.6];
const STOREY: [f32; 8] = [2.8, 2.7, 2.9, 3.6, 3.3, 2.9, 3.5, 3.6];
const ROOFS: [Vec3; 4] = [Vec3::new(0.22, 0.07, 0.05), Vec3::new(0.10, 0.10, 0.11), Vec3::new(0.16, 0.09, 0.06), Vec3::new(0.07, 0.07, 0.08)];
const BULBS: [Vec3; 5] = [Vec3::new(1.0, 0.12, 0.08), Vec3::new(0.15, 1.0, 0.2), Vec3::new(0.15, 0.35, 1.0), Vec3::new(1.0, 0.75, 0.1), Vec3::new(1.0, 0.25, 0.8)];
const WARM: Vec3 = Vec3::new(1.0, 0.62, 0.30);

fn building(c: &mut Ctx, ring: &[Vec2], height: f32, seed: u32) {
    let mut rng = Rng(seed);
    let n = ring.len();
    let centroid = ring.iter().copied().sum::<Vec2>() / n as f32;
    let footprint = area(ring);
    let grounds: Vec<f32> = ring.iter().map(|p| c.ground(*p)).collect();
    let (lo, hi) = grounds.iter().fold((f32::MAX, f32::MIN), |(a, b), g| (a.min(*g), b.max(*g)));
    let floor = hi;
    let eave = floor + height;
    let perimeter: f32 = (0..n).map(|i| ring[i].distance(ring[(i + 1) % n])).sum();

    let dark = rng.next() < 0.12;
    let small = footprint < 420.0 && height < 14.0;
    let festive = small && rng.next() < 0.34;
    let scheme = rng.next();
    // Estilo de fachada: decide ventanas, materiales y adornos en el shader.
    let pick = rng.next();
    let style: usize = if small {
        if c.alpine && pick < 0.35 { 1 } else if pick < 0.7 { 0 } else { 2 }
    } else if height < 32.0 {
        if pick < 0.55 { 3 } else if pick < 0.72 { 4 } else if pick < 0.94 { 5 } else { 6 }
    } else if pick < 0.3 && height < 60.0 {
        5
    } else if pick < 0.65 {
        6
    } else {
        7
    };
    let tag = [(seed >> 8) as u8, (seed >> 16) as u8, festive as u8 | (dark as u8) << 1 | ((scheme * 3.99) as u8) << 2 | (style as u8) << 4, (height * 2.0).min(255.0) as u8];
    let base_wall = match style {
        4 => BRICKS[(rng.next() * 3.99) as usize],
        6 | 7 => Vec3::splat(rng.range(0.10, 0.34)),
        _ => WALLS[(rng.next() * 7.99) as usize],
    };
    let wall_col = rgb(base_wall * rng.range(0.75, 1.1), WALL);
    let roof_col = rgb(ROOFS[(rng.next() * 3.99) as usize], ROOF);

    // Luces que se ven de lejos: ventanas encendidas y guirnaldas del alero.
    if !dark {
        let count = ((perimeter * height / 220.0).round() as usize).clamp(1, 5);
        for _ in 0..count {
            let i = (rng.next() * n as f32) as usize % n;
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let d = (b - a).normalize_or_zero();
            let p = a.lerp(b, rng.range(0.15, 0.85)) + Vec2::new(d.y, -d.x) * 0.25;
            let y = floor + 1.6 + 3.0 * (rng.next() * (height / 3.0).floor().max(1.0)).floor();
            let tint = if rng.next() < 0.12 { Vec3::new(0.75, 0.85, 1.0) } else { WARM.lerp(Vec3::new(1.0, 0.85, 0.65), rng.next()) };
            c.light(Vec3::new(p.x, y.min(eave - 0.8), p.y), tint, 0.15 + 0.7 * rng.next().powi(2), WINDOW, 0.6, rng.next());
        }
    }
    if festive {
        let step = if c.full { 1.3 } else { 5.0 };
        let mut along = rng.next() * step;
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let len = a.distance(b);
            let out = Vec2::new((b - a).y, -(b - a).x).normalize_or_zero() * 0.48;
            while along < len {
                let p = a.lerp(b, along / len) + out;
                let color = if scheme < 0.45 { Vec3::new(1.0, 0.72, 0.38) } else if scheme < 0.85 { BULBS[(rng.next() * 4.99) as usize] } else { Vec3::new(0.6, 0.8, 1.0) };
                c.light(Vec3::new(p.x, eave - 0.36, p.y), color, if c.full { 0.5 } else { 0.9 }, BULB, if c.full { 0.06 } else { 0.14 }, rng.next());
                along += step;
            }
            along -= len;
        }
    }
    c.min_h = c.min_h.min(lo - 1.0);
    c.max_h = c.max_h.max(eave + 6.0);
    if !c.full {
        return;
    }

    // Muros: las ventanas se centran en cada uno según cuántas caben.
    let bay = BAY[style];
    let storey = STOREY[style];
    let floors = ((height - 0.5) / storey).floor().max(1.0) as i32;
    let front = (0..n).max_by(|&i, &j| ring[i].distance(ring[(i + 1) % n]).total_cmp(&ring[j].distance(ring[(j + 1) % n]))).unwrap_or(0);
    let mut extras = 0;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let len = a.distance(b);
        let d = (b - a) / len.max(1e-4);
        let out = Vec2::new(d.y, -d.x);
        let normal = Vec3::new(out.x, 0.0, out.y);
        let base = grounds[i].min(grounds[(i + 1) % n]) - 0.6;
        let bays = ((len - 0.5) / bay).floor().max(0.0) as i32;
        let u0 = -(len - bays as f32 * bay) * 0.5;
        let p = |q: Vec2, y: f32, uu: f32| (Vec3::new(q.x, y, q.y), Vec2::new(uu, y - floor));
        let quad = [p(a, base, u0), p(b, base, u0 + len), p(b, eave, u0 + len), p(a, eave, u0)];
        c.mesh.wall(&quad, normal, if i == front { -bays } else { bays }, wall_col, tag);

        // Balcones de verdad en bloques de viviendas y casas de madera.
        if (style == 5 || (style == 1 && i == front)) && bays > 0 {
            let every = if style == 5 { 2 + (seed % 2) as i32 } else { 1 };
            let rail = rgb(if style == 1 { Vec3::new(0.16, 0.09, 0.05) } else { base_wall * rng.range(0.4, 0.9) }, SOLID);
            let slab = rgb(Vec3::splat(0.35), SOLID);
            for f in 1..floors {
                for k in (0..bays).step_by(every as usize) {
                    if extras >= 24 || c.spare <= 0 {
                        break;
                    }
                    extras += 1;
                    c.spare -= 2;
                    let mid = a + d * (-u0 + (k as f32 + 0.5) * bay) + out * 0.55;
                    let y = floor + f as f32 * storey;
                    let half = bay * if style == 1 { 0.5 } else { 0.44 };
                    c.mesh.boxy(Vec3::new(mid.x, y - 0.12, mid.y), d, Vec2::new(half, 0.55), 0.14, slab, [1, 0, 0, 0]);
                    let edge = mid + out * 0.52;
                    c.mesh.boxy(Vec3::new(edge.x, y + 0.08, edge.y), d, Vec2::new(half, 0.03), 0.88, rail, [1, 0, 0, 0]);
                }
            }
        }
    }

    // Tejado.
    let at = |q: Vec2, y: f32| (Vec3::new(q.x, y, q.y), q);
    let slope = |c: &mut Ctx, pts: &[(Vec3, Vec2)]| {
        let mut nrm = (pts[1].0 - pts[0].0).cross(pts[2].0 - pts[0].0).normalize_or(Vec3::Y);
        if nrm.y < 0.0 {
            nrm = -nrm;
        }
        c.mesh.fan(pts, nrm, roof_col, tag);
        for i in 1..pts.len() - 1 {
            c.roofs.push([pts[0].0, pts[i].0, pts[i + 1].0]);
        }
    };
    let fascia_col = rgb(if style == 1 { Vec3::new(0.14, 0.08, 0.045) } else { Vec3::splat(0.4) }, SOLID);
    // Canto del alero, entre dos puntos del borde.
    let fascia = |c: &mut Ctx, a: Vec3, b: Vec3| {
        let n = (b - a).cross(Vec3::Y).normalize_or(Vec3::X);
        let low = Vec3::Y * 0.2;
        c.mesh.fan(&[a - low, b - low, b, a].map(|p| (p, Vec2::ZERO)), n, fascia_col, [0; 4]);
    };
    let peak;
    let mut ridge = centroid;
    if n == 4 && small {
        // Dos aguas: la cumbrera va entre los lados cortos.
        let len = |i: usize| ring[i].distance(ring[(i + 1) % 4]);
        let s = if len(0) + len(2) < len(1) + len(3) { 0 } else { 1 };
        let p = |i: usize| ring[(i + s) % 4];
        let rise = (len(s).min(len(s + 2)) * 0.36).clamp(1.2, 5.0);
        let (r0, r1) = ((p(0) + p(1)) * 0.5, (p(2) + p(3)) * 0.5);
        peak = eave + rise;
        ridge = r0.lerp(r1, 0.3);
        // Los faldones vuelan sobre los muros y sobre los hastiales.
        let along = (r1 - r0).normalize_or_zero() * 0.4;
        let (e0, e1) = (r0 - along, r1 + along);
        for (near, far) in [(p(1), p(2)), (p(0), p(3))] {
            let width = near.distance(r0).max(1.0);
            let over = (near - r0) / width * 0.45;
            let y = eave - rise / width * 0.45;
            let (a, b) = (near + over - along, far + over + along);
            slope(c, &[at(a, y), at(b, y), at(e1, peak), at(e0, peak)]);
            let v = |q: Vec2, y: f32| Vec3::new(q.x, y, q.y);
            fascia(c, v(a, y), v(b, y));
            fascia(c, v(a, y), v(e0, peak));
            fascia(c, v(b, y), v(e1, peak));
        }
        for (a, b, r) in [(p(0), p(1), r0), (p(2), p(3), r1)] {
            let d = (b - a).normalize_or_zero();
            let w = a.distance(b);
            let tri = [(Vec3::new(a.x, eave, a.y), Vec2::new(0.0, height)), (Vec3::new(b.x, eave, b.y), Vec2::new(w, height)), (Vec3::new(r.x, peak, r.y), Vec2::new(w * 0.5, height + rise))];
            // Sin ventanas en el hastial: se marca con una altura fuera de rango.
            c.mesh.wall(&tri, Vec3::new(d.y, 0.0, -d.x), 0, wall_col, [tag[0], tag[1], tag[2] | 0x80, tag[3]]);
        }
    } else {
        // Faldones hacia un polígono interior, con la cima plana.
        let flat = height > 32.0 || matches!(style, 5..=7) || (style == 2 && scheme < 0.5);
        let d = if flat { 0.0 } else { (footprint.sqrt() * 0.18).clamp(0.8, 4.0) };
        let offset = |d: f32| -> Vec<Vec2> { (0..n)
            .map(|i| {
                let (a, b, cc) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
                let (n0, n1) = ((b - a).normalize_or_zero().perp(), (cc - b).normalize_or_zero().perp());
                let bis = (n0 + n1).normalize_or(n0);
                b + bis * (d / bis.dot(n0).max(0.45))
            })
            .collect() };
        let inner = offset(d);
        let steep = if style == 3 { 1.05 } else { 0.75 };
        let (top, rise) = if d > 0.0 && area(&inner) > footprint * 0.2 { (inner, d * steep) } else { (ring.to_vec(), 0.0) };
        // Azotea: queda medio metro por debajo del pretil.
        peak = if rise > 0.0 { eave + rise } else { eave - 0.55 };
        if rise > 0.0 {
            let edge = offset(-0.4);
            let low = eave - 0.4 * steep;
            for i in 0..n {
                let j = (i + 1) % n;
                slope(c, &[at(edge[i], low), at(edge[j], low), at(top[j], peak), at(top[i], peak)]);
                fascia(c, Vec3::new(edge[i].x, low, edge[i].y), Vec3::new(edge[j].x, low, edge[j].y));
            }
        }
        let first = c.mesh.verts.len() as u32;
        for q in &top {
            c.mesh.vertex(Vec3::new(q.x, peak, q.y), Vec3::Y, *q, roof_col, tag);
        }
        for t in triangulate(&top) {
            c.mesh.idx.extend(t.map(|k| first + k as u32));
            c.roofs.push(t.map(|k| Vec3::new(top[k].x, peak, top[k].y)));
        }
        // Lo que hay en las azoteas: cubos de escalera, máquinas, chimeneas.
        if footprint > 110.0 && c.spare > 0 {
            let shape = [top.clone()];
            let (lo, hi) = top.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let axis = (ring[(front + 1) % n] - ring[front]).normalize_or(Vec2::X);
            for k in 0..(2 + (footprint / 300.0) as usize).min(6) {
                c.spare -= 1;
                let q = Vec2::new(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y));
                let (half, tall, col) = if rise > 0.0 {
                    (Vec2::new(0.75, 0.32), rng.range(1.2, 2.0), Vec3::new(0.24, 0.13, 0.10))
                } else if k == 0 {
                    (Vec2::new(2.2, 1.7), 2.5, base_wall * 0.8)
                } else {
                    (Vec2::new(rng.range(0.5, 1.6), rng.range(0.5, 1.2)), rng.range(0.7, 1.6), Vec3::splat(rng.range(0.15, 0.4)))
                };
                let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
                if corners.iter().all(|s: &(f32, f32)| inside(&shape, q + axis * half.x * s.0 * 1.2 + axis.perp() * half.y * s.1 * 1.2)) {
                    c.mesh.boxy(Vec3::new(q.x, peak - 0.1, q.y), axis, half, tall, rgb(col, SOLID), [1, 0, 0, 0]);
                }
            }
        }
    }

    // Chimenea, y humo en las casas habitadas.
    if small && footprint > 35.0 {
        let p = ridge.lerp(centroid, 0.3) + Vec2::new(rng.range(-0.8, 0.8), rng.range(-0.8, 0.8));
        let base = Vec3::new(p.x, peak - 1.2, p.y);
        c.mesh.boxy(base, Vec2::X, Vec2::splat(0.28), 2.1, rgb(Vec3::new(0.2, 0.12, 0.09), SOLID), tag);
        c.chimneys.push(base + Vec3::Y * 2.1);
        if !dark && rng.next() < 0.55 {
            for k in 0..6 {
                c.smoke.push(Puff { pos: (base + Vec3::Y * 2.2).to_array(), misc: [q8(k as f32 / 6.0 + rng.next() * 0.1), q8(rng.range(0.5, 1.0)), q8(rng.next()), 0] });
            }
        }
    }
}

#[derive(Clone, Copy)]
struct RoadClass {
    half: f32,
    lift: f32,
    lamp: Option<(f32, f32)>,
    center_line: bool,
    path: bool,
    /// Velocidad (m/s) y coches por kilómetro; 0 = sin tráfico.
    speed: f32,
    density: f32,
}

fn road_class(class: &str) -> Option<RoadClass> {
    let r = |half, lift, lamp, center_line, speed, density| RoadClass { half, lift, lamp, center_line, path: false, speed, density };
    Some(match class {
        "motorway" => r(6.5, 0.44, Some((45.0, 10.0)), true, 27.0, 9.0),
        "trunk" => r(5.5, 0.42, Some((42.0, 9.5)), true, 22.0, 8.0),
        "primary" => r(4.6, 0.40, Some((38.0, 9.0)), true, 13.0, 8.0),
        "secondary" => r(4.0, 0.38, Some((36.0, 8.5)), true, 12.0, 6.0),
        "tertiary" => r(3.5, 0.36, Some((36.0, 8.0)), true, 11.0, 4.0),
        "minor" => r(2.9, 0.34, Some((34.0, 7.0)), false, 8.0, 1.6),
        "service" => r(1.9, 0.32, None, false, 0.0, 0.0),
        "track" => r(1.4, 0.30, None, false, 0.0, 0.0),
        "path" => RoadClass { half: 0.9, lift: 0.28, lamp: Some((26.0, 3.8)), center_line: false, path: true, speed: 0.0, density: 0.0 },
        _ => return None,
    })
}

const CAR_PAINT: [Vec3; 8] = [
    Vec3::new(0.02, 0.02, 0.025),
    Vec3::new(0.35, 0.36, 0.38),
    Vec3::new(0.6, 0.6, 0.62),
    Vec3::new(0.25, 0.02, 0.02),
    Vec3::new(0.03, 0.06, 0.18),
    Vec3::new(0.12, 0.13, 0.14),
    Vec3::new(0.45, 0.42, 0.36),
    Vec3::new(0.05, 0.12, 0.08),
];

pub(super) fn car_paint(i: usize) -> Vec3 {
    CAR_PAINT[i % CAR_PAINT.len()]
}

/// Cinta de calle con sus farolas y coches estacionados. Devuelve el eje ya
/// sobre el firme, para el tráfico.
fn road(c: &mut Ctx, line: &[Vec2], class: &RoadClass, urban: &dyn Fn(Vec2) -> bool, seed: u32) -> Vec<Vec3> {
    let mut rng = Rng(seed);
    // Puntos cada pocos metros para que la cinta siga el relieve.
    let mut pts = vec![line[0]];
    for w in line.windows(2) {
        let steps = (w[0].distance(w[1]) / 7.0).ceil().max(1.0) as usize;
        pts.extend((1..=steps).map(|s| w[0].lerp(w[1], s as f32 / steps as f32)));
    }
    let lit = class.lamp.filter(|_| urban(pts[pts.len() / 2]) || urban(pts[0]) || urban(pts[pts.len() - 1]));
    let spacing = lit.map_or(0.0, |l| l.0);
    let shoulder = if class.path { 0.5 } else { 1.6 };
    let half = class.half + shoulder;
    let seed4 = [(class.half * 8.0) as u8, lit.is_some() as u8 | (class.center_line as u8) << 1 | (class.path as u8) << 2, spacing as u8, (seed >> 8) as u8];
    let color = rgb(Vec3::splat(0.05), ROAD);
    let first = c.mesh.verts.len() as u32;
    let mut u = 0.0;
    let mut next_lamp = spacing * 0.5;
    let mut side = if rng.next() < 0.5 { 1.0 } else { -1.0 };
    // Los postes se añaden al final para no intercalarse en la cinta.
    let mut poles: Vec<(Vec2, Vec2, Vec2, f32, f32)> = Vec::new();
    let mut parked: Vec<(Vec2, Vec2, usize)> = Vec::new();
    let mut axis = Vec::with_capacity(pts.len());
    let mut next_slot = 4.0;
    let parking = c.full && lit.is_some() && !class.center_line && !class.path;
    for i in 0..pts.len() {
        let t = (pts[(i + 1).min(pts.len() - 1)] - pts[i.saturating_sub(1)]).normalize_or(Vec2::X);
        let perp = t.perp();
        if i > 0 {
            u += pts[i].distance(pts[i - 1]);
        }
        for s in [-1.0, 0.0, 1.0] {
            let p = pts[i] + perp * half * s;
            let y = c.ground(p) + class.lift;
            c.min_h = c.min_h.min(y);
            c.max_h = c.max_h.max(y);
            c.mesh.vertex(Vec3::new(p.x, y, p.y), Vec3::Y, Vec2::new(u, half * s), color, seed4);
            if s == 0.0 {
                axis.push(Vec3::new(p.x, y, p.y));
            }
        }
        if parking && u >= next_slot {
            next_slot = u + 6.5;
            if rng.next() < 0.2 {
                let s = if rng.next() < 0.5 { 1.0 } else { -1.0 };
                parked.push((pts[i] + perp * (class.half + 0.75) * s, t * s, (rng.next() * 8.0) as usize));
            }
        }
        if i > 0 {
            let k = first + (i as u32 - 1) * 3;
            c.mesh.idx.extend([k, k + 1, k + 3, k + 1, k + 4, k + 3, k + 1, k + 2, k + 4, k + 2, k + 5, k + 4]);
        }
        if let Some((_, tall)) = lit {
            if u >= next_lamp {
                next_lamp += spacing;
                side = -side;
                let foot = pts[i] + perp * (class.half + 0.9) * side;
                let head = pts[i] + perp * (class.half - 0.6) * side;
                let g = c.ground(foot);
                let tint = if class.path || tall < 8.0 { WARM } else { WARM.lerp(Vec3::new(1.0, 0.86, 0.66), 0.6) };
                c.light(Vec3::new(head.x, g + tall, head.y), tint, if class.path { 0.5 } else { 1.0 }, LAMP, if class.path { 0.14 } else { 0.22 }, rng.next());
                poles.push((foot, head, perp, g, tall));
            }
        }
    }
    for (p, dir, paint) in parked {
        // Estacionados en el arcén, con nieve encima.
        let g = c.ground(p) + class.lift;
        let col = rgb(car_paint(paint), SOLID);
        c.mesh.boxy(Vec3::new(p.x, g + 0.25, p.y), dir, Vec2::new(2.1, 0.86), 0.72, col, [1, 0, 0, 0]);
        let cabin = p - dir * 0.25;
        c.mesh.boxy(Vec3::new(cabin.x, g + 0.97, cabin.y), dir, Vec2::new(1.1, 0.76), 0.55, rgb(car_paint(paint) * 0.4, SOLID), [1, 0, 0, 0]);
    }
    if c.full {
        let iron = rgb(Vec3::splat(0.03), SOLID);
        for (foot, head, perp, g, tall) in poles {
            c.mesh.boxy(Vec3::new(foot.x, g - 0.3, foot.y), perp, Vec2::splat(0.07), tall + 0.3, iron, [0; 4]);
            let arm = (foot + head) * 0.5;
            c.mesh.boxy(Vec3::new(arm.x, g + tall - 0.02, arm.y), perp, Vec2::new(foot.distance(head) * 0.5 + 0.12, 0.09), 0.1, iron, [0; 4]);
        }
    }
    axis
}

struct Piece {
    line: Vec<Vec2>,
    class: RoadClass,
    seed: u32,
}

/// Cruces: semáforos donde se encuentran vías principales, señal de alto o
/// ceda el paso donde una calle menor desemboca en una principal.
fn junctions(c: &mut Ctx, pieces: &[Piece], signals: &mut [Vec<(f32, u8)>]) {
    use std::collections::HashMap;
    let mut nodes: HashMap<(i32, i32), Vec<(usize, usize)>> = HashMap::new();
    for (pi, p) in pieces.iter().enumerate().filter(|(_, p)| p.class.density > 0.0) {
        for (vi, v) in p.line.iter().enumerate() {
            nodes.entry(((v.x * 2.0).round() as i32, (v.y * 2.0).round() as i32)).or_default().push((pi, vi));
        }
    }
    let mut keys: Vec<_> = nodes.keys().copied().collect();
    keys.sort_unstable();
    let mut placed: Vec<Vec2> = Vec::new();
    let iron = rgb(Vec3::splat(0.03), SOLID);
    for key in keys {
        let at = &nodes[&key];
        if at.iter().all(|e| e.0 == at[0].0) {
            continue;
        }
        let j = pieces[at[0].0].line[at[0].1];
        // Brazos del cruce: (pieza, índice del vértice, dirección de salida).
        let mut arms: Vec<(usize, usize, Vec2)> = Vec::new();
        for &(pi, vi) in at {
            let line = &pieces[pi].line;
            if vi > 0 {
                arms.push((pi, vi, (line[vi - 1] - j).normalize_or_zero()));
            }
            if vi + 1 < line.len() {
                arms.push((pi, vi, (line[vi + 1] - j).normalize_or_zero()));
            }
        }
        if arms.len() < 3 {
            continue;
        }
        let major = |pi: usize| pieces[pi].class.center_line;
        let along = |pi: usize, vi: usize| pieces[pi].line[..=vi].windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        if at.iter().all(|e| major(e.0)) {
            if placed.iter().any(|p| p.distance(j) < 32.0) {
                continue;
            }
            placed.push(j);
            let base = (mix(key.0 as u32 ^ mix(key.1 as u32)) & 127) as u8;
            let reference = arms[0].2;
            let mut seen: Vec<usize> = Vec::new();
            for &(pi, vi, dir) in &arms {
                let phase = base + if dir.dot(reference).abs() > 0.7 { 0 } else { 128 };
                if !seen.contains(&pi) {
                    seen.push(pi);
                    signals[pi].push((along(pi, vi), phase));
                }
                let half = pieces[pi].class.half;
                // Quien llega viaja contra `dir`; el poste va a su derecha.
                let right = Vec2::new(dir.y, -dir.x);
                let foot = j + dir * 7.0 + right * (half + 1.0);
                let g = c.ground(foot);
                for (k, color) in [Vec3::new(1.0, 0.1, 0.05), Vec3::new(1.0, 0.65, 0.05), Vec3::new(0.1, 1.0, 0.45)].into_iter().enumerate() {
                    let p = foot + dir * 0.22;
                    c.light(Vec3::new(p.x, g + 4.15 - 0.3 * k as f32, p.y), color, 1.0, SIGNAL, 0.1, phase as f32 / 255.0);
                    c.lights.last_mut().unwrap().misc = [SIGNAL, 10, phase, k as u8];
                }
                if c.full {
                    c.mesh.boxy(Vec3::new(foot.x, g - 0.3, foot.y), dir, Vec2::splat(0.06), 3.6, iron, [0; 4]);
                    c.mesh.boxy(Vec3::new(foot.x, g + 3.3, foot.y), dir, Vec2::new(0.14, 0.17), 1.05, iron, [0; 4]);
                    // Paso de cebra antes del cruce.
                    let side = Vec2::new(-dir.y, dir.x);
                    let lift = pieces[pi].class.lift + 0.05;
                    let corner = |a: f32, b: f32| {
                        let p = j + dir * (9.0 + a * 1.6) + side * half * b;
                        (Vec3::new(p.x, c.ground(p) + lift, p.y), Vec2::new(half * b, a))
                    };
                    let quad = [corner(-1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0), corner(1.0, -1.0)];
                    c.mesh.fan(&quad, Vec3::Y, rgb(Vec3::splat(0.55), SIGN), [4, 0, 0, 0]);
                }
            }
        } else if c.full && at.iter().any(|e| major(e.0)) {
            for &(pi, vi, dir) in arms.iter().filter(|a| !major(a.0)) {
                if vi != 0 && vi + 1 != pieces[pi].line.len() {
                    continue;
                }
                let right = Vec2::new(dir.y, -dir.x);
                let foot = j + dir * 5.5 + right * (pieces[pi].class.half + 0.9);
                let g = c.ground(foot);
                c.mesh.boxy(Vec3::new(foot.x, g - 0.3, foot.y), dir, Vec2::splat(0.035), 2.4, iron, [0; 4]);
                let (center, across) = (Vec3::new(foot.x + dir.x * 0.05, g + 2.35, foot.y + dir.y * 0.05), Vec3::new(right.x, 0.0, right.y) * 0.42);
                let up = Vec3::Y * 0.42;
                let quad = [(center - across - up, Vec2::new(-1.0, -1.0)), (center + across - up, Vec2::new(1.0, -1.0)), (center + across + up, Vec2::new(1.0, 1.0)), (center - across + up, Vec2::new(-1.0, 1.0))];
                let kind = (mix(key.0 as u32 ^ pi as u32) & 1) as u8;
                c.mesh.fan(&quad, Vec3::new(dir.x, 0.0, dir.y), rgb(Vec3::splat(0.8), SIGN), [kind, 0, 0, 0]);
            }
        }
    }
}

/// Conífera de parque; algunas llevan luces en espiral.
fn park_tree(c: &mut Ctx, p: Vec2, tall: f32, lit: Option<f32>, rng: &mut Rng) {
    let g = c.ground(p);
    let base = Vec3::new(p.x, g, p.y);
    c.min_h = c.min_h.min(g);
    c.max_h = c.max_h.max(g + tall);
    if c.full {
        let green = rgb(Vec3::new(0.035, 0.07, 0.04) * rng.range(0.8, 1.2), FOLIAGE);
        const SIDES: usize = 7;
        for (y0, y1, r) in [(0.12, 0.62, 0.30), (0.42, 1.0, 0.2)] {
            let tip = base + Vec3::Y * tall * y1;
            for s in 0..SIDES {
                let ang = |k: usize| k as f32 / SIDES as f32 * std::f32::consts::TAU;
                let rim = |k: usize| base + Vec3::new(ang(k).cos() * r * tall, y0 * tall, ang(k).sin() * r * tall);
                let (a, b) = (rim(s), rim(s + 1));
                let n = (b - a).cross(tip - a).normalize_or(Vec3::Y);
                c.mesh.fan(&[(a, Vec2::ZERO), (b, Vec2::ZERO), (tip, Vec2::ONE)], if n.dot(a - base) < 0.0 { -n } else { n }, green, [0; 4]);
            }
        }
        c.mesh.boxy(base - Vec3::Y * 0.3, Vec2::X, Vec2::splat(tall * 0.018 + 0.06), tall * 0.2 + 0.3, rgb(Vec3::new(0.06, 0.04, 0.03), SOLID), [0; 4]);
    }
    if let Some(scheme) = lit {
        let count = if c.full { (tall * 5.0) as usize } else { 3 };
        for k in 0..count {
            let t = (k as f32 + 0.5) / count as f32;
            let r = 0.31 * tall * (1.0 - t) * 0.95 + 0.05;
            let a = t * 23.0 + scheme * 40.0;
            let color = if scheme < 0.5 { Vec3::new(1.0, 0.75, 0.4) } else { BULBS[(rng.next() * 4.99) as usize] };
            c.light(base + Vec3::new(a.cos() * r, tall * (0.14 + 0.84 * t), a.sin() * r), color, if c.full { 0.55 } else { 0.9 }, BULB, if c.full { 0.07 } else { 0.2 }, rng.next());
        }
        // Estrella en la punta.
        c.light(base + Vec3::Y * (tall + 0.25), Vec3::new(1.0, 0.9, 0.6), 1.0, BULB, 0.2, 0.5);
    }
}

pub fn build(key: TileKey, proj: &Projection, bytes: &[u8]) -> TownData {
    let full = key.z >= vector::MAX_ZOOM;
    let (x0, z0, size) = proj.tile_bounds(key);
    let origin = DVec3::new(x0 + size * 0.5, 0.0, z0 + size * 0.5);
    let size = size as f32;
    let hf_key = if key.z > crate::terrain::build::MAX_ZOOM { TileKey { z: key.z - 1, x: key.x / 2, y: key.y / 2 } } else { key };
    let hf = HeightField::load(hf_key, proj);
    let mut c = Ctx { hf: &hf, origin, mesh: Mesh::default(), lights: Vec::new(), smoke: Vec::new(), elves: Vec::new(), chimneys: Vec::new(), roofs: Vec::new(), full, spare: 5000, alpine: proj.lat_lon(origin.x, origin.z).0.abs() > 45.0, min_h: f32::MAX, max_h: f32::MIN };
    let local = |p: &[f32; 2]| Vec2::new((p[0] - 0.5) * size, (p[1] - 0.5) * size);
    let world_seed = |p: Vec2| {
        let (wx, wz) = (((origin.x + p.x as f64) / 6.0).floor() as i64, ((origin.z + p.y as f64) / 6.0).floor() as i64);
        mix((wx as u32).wrapping_mul(0x9e37_79b1) ^ mix(wz as u32))
    };

    let layers = vector::decode(bytes, &["building", "transportation", "landcover"]);
    let layer = |name: &str| layers.iter().find(|l| l.name == name);
    let half = size * 0.5;

    // Edificios: un anillo exterior = un edificio. Los que cruzan el borde
    // se quedan en la tesela que contiene su centro.
    const CELLS: usize = 48;
    let mut density = vec![0u16; CELLS * CELLS];
    let cell_of = |p: Vec2| (((p.x / size + 0.5) * CELLS as f32) as isize, ((p.y / size + 0.5) * CELLS as f32) as isize);
    let mut blocked = vec![0u8; BLOCK * BLOCK];
    let mut buildings = 0;
    if let Some(l) = layer("building") {
        for f in l.features.iter().filter(|f| f.kind == Kind::Polygon) {
            if l.number(f, "render_min_height").unwrap_or(0.0) > 2.0 {
                continue;
            }
            for part in &f.parts {
                if vector::signed_area(part) <= 0.0 {
                    continue;
                }
                let mut ring: Vec<Vec2> = Vec::with_capacity(part.len());
                for p in part.iter().map(local) {
                    if ring.last().is_none_or(|q| q.distance(p) > 0.4) {
                        ring.push(p);
                    }
                }
                if ring.len() > 3 && ring[0].distance(ring[ring.len() - 1]) < 0.4 {
                    ring.pop();
                }
                // Quitar vértices alineados: menos triángulos y tejados más limpios.
                let mut i = 0;
                while ring.len() > 3 && i < ring.len() {
                    let n = ring.len();
                    let (a, b, cc) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
                    if ((b - a).perp_dot(cc - b)).abs() < 0.05 * a.distance(cc) {
                        ring.remove(i);
                    } else {
                        i += 1;
                    }
                }
                let footprint = area(&ring);
                if ring.len() < 3 || footprint < 14.0 {
                    continue;
                }
                let centroid = ring.iter().copied().sum::<Vec2>() / ring.len() as f32;
                if centroid.x < -half || centroid.x >= half || centroid.y < -half || centroid.y >= half {
                    continue;
                }
                let seed = world_seed(centroid);
                let guess = 5.5 + 5.0 * ((seed >> 4) & 255) as f32 / 255.0;
                let height = l.number(f, "render_height").map_or(guess, |h| h as f32).clamp(3.0, 120.0);
                let (cx, cy) = cell_of(centroid);
                density[(cy.clamp(0, CELLS as isize - 1) as usize) * CELLS + cx.clamp(0, CELLS as isize - 1) as usize] += 1;
                let (lo, hi) = ring.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                let cell = |v: f32| (((v / size + 0.5) * BLOCK as f32) as isize).clamp(0, BLOCK as isize - 1) as usize;
                for y in cell(lo.y - 6.0)..=cell(hi.y + 6.0) {
                    for x in cell(lo.x - 6.0)..=cell(hi.x + 6.0) {
                        blocked[y * BLOCK + x] = blocked[y * BLOCK + x].max((height / 2.0).ceil().clamp(1.0, 255.0) as u8);
                    }
                }
                building(&mut c, &ring, height, seed);
                buildings += 1;
            }
        }
    }
    let urban = |p: Vec2| {
        let (cx, cy) = cell_of(p);
        let mut count = 0;
        for y in (cy - 1).max(0)..=(cy + 1).min(CELLS as isize - 1) {
            for x in (cx - 1).max(0)..=(cx + 1).min(CELLS as isize - 1) {
                count += density[y as usize * CELLS + x as usize];
            }
        }
        count >= if full { 3 } else { 8 }
    };

    let mut pieces: Vec<Piece> = Vec::new();
    if let Some(l) = layer("transportation") {
        for (fi, f) in l.features.iter().enumerate().filter(|(_, f)| f.kind == Kind::Line) {
            if l.text(f, "brunnel") == "tunnel" {
                continue;
            }
            let Some(class) = road_class(l.text(f, "class")) else { continue };
            if !full && (class.lamp.is_none() || class.path) {
                continue;
            }
            for (pi, part) in f.parts.iter().enumerate() {
                let line: Vec<Vec2> = part.iter().map(local).collect();
                for line in clip(&line, half) {
                    if line.len() >= 2 {
                        pieces.push(Piece { line, class, seed: mix((fi * 31 + pi) as u32 ^ key.x.wrapping_mul(977) ^ key.y) });
                    }
                }
            }
        }
    }
    let mut signals: Vec<Vec<(f32, u8)>> = vec![Vec::new(); pieces.len()];
    junctions(&mut c, &pieces, &mut signals);
    let mut roads = Vec::new();
    for (p, signals) in pieces.iter().zip(signals) {
        let pts = road(&mut c, &p.line, &p.class, &urban, p.seed);
        if full && p.class.density > 0.0 && pts.len() >= 2 {
            let mut cum = vec![0.0];
            for w in pts.windows(2) {
                cum.push(cum[cum.len() - 1] + Vec2::new(w[0].x, w[0].z).distance(Vec2::new(w[1].x, w[1].z)));
            }
            roads.push(RoadPath { pts, cum, half: p.class.half, speed: p.class.speed, density: p.class.density, signals });
        }
    }

    // Parques: árboles, y de cada tres uno con luces. El más grande de la
    // tesela recibe el árbol de Navidad del pueblo.
    if let Some(l) = layer("landcover") {
        let mut best: Option<(f32, Vec2)> = None;
        for f in l.features.iter().filter(|f| f.kind == Kind::Polygon && l.text(f, "subclass") == "park") {
            let rings: Vec<Vec<Vec2>> = f.parts.iter().map(|r| r.iter().map(local).collect()).collect();
            let (lo, hi) = rings.iter().flatten().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let (lo, hi) = (lo.max(Vec2::splat(-half)), hi.min(Vec2::splat(half)));
            let extent = rings.iter().map(|r| area(r)).sum::<f32>();
            let center = (lo + hi) * 0.5;
            if inside(&rings, center) && best.is_none_or(|b| extent > b.0) {
                best = Some((extent, center));
            }
            let step = if full { 13.0 } else { 26.0 };
            let mut y = lo.y;
            while y < hi.y {
                let mut x = lo.x;
                while x < hi.x {
                    let mut rng = Rng(world_seed(Vec2::new(x, y)));
                    let p = Vec2::new(x + rng.next() * step, y + rng.next() * step);
                    if rng.next() < 0.55 && inside(&rings, p) && p.abs().max_element() < half {
                        let lit = (rng.next() < 0.34).then(|| rng.next());
                        if full || lit.is_some() {
                            let tall = rng.range(5.0, 11.0);
{
    let cell = |v: f32| (((v / size + 0.5) * BLOCK as f32) as isize).clamp(0, BLOCK as isize - 1) as usize;
    for y in cell(p.y - 9.0)..=cell(p.y + 9.0) {
        for x in cell(p.x - 9.0)..=cell(p.x + 9.0) {
            blocked[y * BLOCK + x] = 1;
        }
    }
}
                            park_tree(&mut c, p, tall, lit, &mut rng);
                        }
                    }
                    x += step;
                }
                y += step;
            }
        }
        if let Some((extent, center)) = best.filter(|b| b.0 > 1500.0) {
            let mut rng = Rng(world_seed(center));
{
    let cell = |v: f32| (((v / size + 0.5) * BLOCK as f32) as isize).clamp(0, BLOCK as isize - 1) as usize;
    for y in cell(center.y - 9.0)..=cell(center.y + 9.0) {
        for x in cell(center.x - 9.0)..=cell(center.x + 9.0) {
            blocked[y * BLOCK + x] = 1;
        }
    }
}
            park_tree(&mut c, center, (12.0 + extent.sqrt() * 0.05).min(22.0), Some(0.2), &mut rng);
        }
    }

    if proj.world == World::Moon {
        buildings += moon::outposts(&mut c, half, &mut blocked);
    }
    if matches!(proj.world, World::Pole | World::Desert) && (VILLAGE.0 - origin.x).abs() < half as f64 && (VILLAGE.1 - origin.z).abs() < half as f64 {
        if proj.world == World::Pole { pole::village(&mut c) } else { camp::oasis(&mut c) }
        // Que el piloto pase por encima de la aldea y no se pose en ella.
        for y in 0..BLOCK {
            for x in 0..BLOCK {
                let p = |k: usize, o: f64, v: f64| ((k as f32 + 0.5) / BLOCK as f32 - 0.5) as f64 * size as f64 + o - v;
                if p(x, origin.x, VILLAGE.0).hypot(p(y, origin.z, VILLAGE.1)) < 112.0 {
                    blocked[y * BLOCK + x] = 14;
                }
            }
        }
    }

    let (min_h, max_h) = if c.min_h > c.max_h { (0.0, 0.0) } else { (c.min_h, c.max_h) };
    TownData { key, origin, size, min_h, max_h, verts: c.mesh.verts, indices: c.mesh.idx, lights: c.lights, smoke: c.smoke, elves: c.elves, buildings, blocked, roads, chimneys: c.chimneys, roofs: Roofs::new(c.roofs, size) }
}
