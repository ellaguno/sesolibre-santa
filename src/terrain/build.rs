//! Construcción de una tesela en CPU (hilos de trabajo): decodifica la
//! elevación y produce malla, textura de normales/bosque/oclusión y árboles.
//!
//! Todo se expresa relativo al centro de la tesela para conservar precisión
//! en `f32` aunque el mundo mida cientos de kilómetros.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};

use crate::geo::{Projection, TileKey, World};

/// Celdas por lado de la malla de una tesela.
pub const GRID: usize = 128;
/// Píxeles por lado de la elevación y de la textura de la tesela.
pub const TEX: usize = 256;
/// Nivel de teselas más detallado (≈ 13 m por píxel a 47° de latitud).
pub const MAX_ZOOM: u8 = 13;
/// Los árboles de una tesela se agrupan en CELLS x CELLS celdas para poder
/// dibujar solo las cercanas.
pub const CELLS: usize = 8;
/// Separación media entre árboles, en metros.
const TREE_SPACING: f32 = 8.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct TerrainVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct TreeInstance {
    pub pos: [f32; 3],
    /// bits 0-7 altura (1/8 m), 8-9 especie, 16-23 matiz, 24-31 giro.
    pub packed: u32,
}

pub const SPRUCE: u32 = 0;
pub const DECIDUOUS: u32 = 1;
pub const LARCH: u32 = 2;

pub struct TreeCell {
    pub first: u32,
    pub count: u32,
    pub center: Vec3,
    pub radius: f32,
}

pub struct TileData {
    pub key: TileKey,
    /// Centro de la tesela en el mundo (y = 0).
    pub origin: DVec3,
    pub size: f32,
    /// Elevación en metros sobre el nivel del mar, TEX x TEX, fila norte primero.
    pub heights: Vec<f32>,
    pub min_h: f32,
    pub max_h: f32,
    pub verts: Vec<TerrainVertex>,
    /// RGBA8: normal x, normal z, densidad de bosque, oclusión ambiental.
    pub texture: Vec<u8>,
    pub trees: Vec<TreeInstance>,
    pub cells: Vec<TreeCell>,
}

// ------------------------------------------------------------------ ruido

fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x85eb_ca6b) ^ (y as u32).wrapping_mul(0xc2b2_ae35) ^ seed.wrapping_mul(0x27d4_eb2f);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Ruido de valor anclado al mundo: continuo a través de las teselas.
fn vnoise(x: f64, z: f64, seed: u32) -> f32 {
    let (xi, zi) = (x.floor(), z.floor());
    let (fx, fz) = ((x - xi) as f32, (z - zi) as f32);
    let (ux, uz) = (fx * fx * (3.0 - 2.0 * fx), fz * fz * (3.0 - 2.0 * fz));
    let (xi, zi) = (xi as i32, zi as i32);
    let a = hash2(xi, zi, seed) + (hash2(xi + 1, zi, seed) - hash2(xi, zi, seed)) * ux;
    let b = hash2(xi, zi + 1, seed) + (hash2(xi + 1, zi + 1, seed) - hash2(xi, zi + 1, seed)) * ux;
    a + (b - a) * uz
}

fn fbm(x: f64, z: f64, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..octaves {
        sum += amp * vnoise(x * freq, z * freq, seed + o);
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Desde este nivel el bosque sigue la cobertura real del mapa.
pub const MAP_MIN_ZOOM: u8 = 10;

/// Cobertura del suelo de una tesela según OpenStreetMap: 1 = bosque
/// cartografiado, 0 = despejado (prados, zonas urbanas, calles, agua).
fn land_cover(key: TileKey, bytes: &[u8]) -> Option<(Vec<f32>, Vec<f32>)> {
    use crate::vector::{decode, Kind, Mask};
    let layers = decode(bytes, &["landcover", "landuse", "water", "building", "transportation"]);
    if layers.is_empty() {
        return None;
    }
    let mut mask = Mask::new(TEX);
    let layer = |name: &str| layers.iter().find(|l| l.name == name);
    if let Some(l) = layer("landcover") {
        for f in l.features.iter().filter(|f| f.kind == Kind::Polygon && l.text(f, "class") == "wood") {
            mask.fill(&f.parts, 1.0);
        }
    }
    let mut water = Mask::new(TEX);
    for name in ["landuse", "water", "building"] {
        if let Some(l) = layer(name) {
            for f in l.features.iter().filter(|f| f.kind == Kind::Polygon) {
                mask.fill(&f.parts, 0.0);
                if name == "water" && l.text(f, "class") != "swimming_pool" {
                    water.fill(&f.parts, 1.0);
                }
            }
        }
    }
    if let (Some(l), true) = (layer("transportation"), key.z >= 12) {
        // Franja libre de árboles a los lados de calles y caminos.
        let px = 1.0 / TEX as f32;
        for f in l.features.iter().filter(|f| f.kind == Kind::Line) {
            let wide = !matches!(l.text(f, "class"), "path" | "track");
            for line in &f.parts {
                mask.stroke(line, if wide && key.z >= 13 { px } else { 0.0 }, 0.0);
            }
        }
    }
    Some((mask.data, water.data))
}

/// Densidad de bosque 0..1 según altitud, pendiente y claros; es la que se
/// usa donde no hay mapa (sin red o a niveles lejanos).
fn forest_density(x: f64, z: f64, h: f32, slope: f32) -> f32 {
    // Límite del bosque irregular: sube por las laderas abrigadas y se va
    // aclarando antes de desaparecer.
    let treeline = 1780.0 + 520.0 * (fbm(x / 1500.0, z / 1500.0, 4, 7) - 0.5);
    let altitude = 1.0 - smoothstep(treeline - 380.0, treeline, h);
    let steep = 1.0 - smoothstep(0.75, 1.15, slope);
    // En el fondo plano de los valles hay prados y campos: solo bosquetes.
    let patches = smoothstep(0.52, 0.62, fbm(x / 900.0, z / 900.0, 3, 19));
    let flat = smoothstep(0.04, 0.16, slope);
    let clearings = smoothstep(0.2, 0.5, fbm(x / 330.0, z / 330.0, 4, 31));
    let water = smoothstep(1.0, 4.0, h);
    altitude * steep * (patches + (1.0 - patches) * flat) * clearings * water
}

/// Relieve inventado para cuando no hay red ni caché.
fn offline_height(x: f64, z: f64) -> f32 {
    let ridge = 1.0 - (fbm(x / 26_000.0, z / 26_000.0, 6, 101) * 2.0 - 1.0).abs();
    let broad = fbm(x / 90_000.0, z / 90_000.0, 3, 131);
    300.0 + broad * 900.0 + ridge * ridge * 1500.0 * broad
}

/// Centro de la aldea del Polo, al oeste de donde espera el trineo.
pub const VILLAGE: (f64, f64) = (-58.0, 0.0);

/// Hielo del Polo: un llano alrededor de la aldea y montañas heladas detrás.
fn pole_height(x: f64, z: f64) -> f32 {
    let r = (x - VILLAGE.0).hypot(z - VILLAGE.1) as f32;
    let out = smoothstep(210.0, 900.0, r);
    let dunes = (fbm(x / 420.0, z / 420.0, 4, 211) - 0.5) * 26.0 + (fbm(x / 60.0, z / 90.0, 3, 223) - 0.5) * 3.0;
    let ridge = 1.0 - (fbm(x / 5200.0, z / 5200.0, 6, 231) * 2.0 - 1.0).abs();
    let wall = smoothstep(1500.0, 7000.0, r) * ridge * ridge * ridge * 1500.0;
    12.0 + dunes * out + wall
}

/// Perfil de una duna: sube suave de cara al viento y cae de golpe detrás.
fn dune(p: f64, len: f64) -> f32 {
    let t = (p / len).rem_euclid(1.0) as f32;
    if t < 0.74 { smoothstep(0.0, 0.74, t) } else { 1.0 - smoothstep(0.74, 1.0, t) }
}

/// Oriente: un llano junto al campamento, mar de dunas y mesetas de arenisca.
fn desert_height(x: f64, z: f64) -> f32 {
    let r = (x - VILLAGE.0).hypot(z - VILLAGE.1) as f32;
    let out = smoothstep(170.0, 760.0, r);
    let warp = (fbm(x / 1500.0, z / 1500.0, 3, 611) as f64 - 0.5) * 1100.0;
    let big = 16.0 + 80.0 * smoothstep(0.30, 0.68, fbm(x / 2100.0, z / 2100.0, 3, 617));
    let sand = dune(x * 0.94 + z * 0.34 + warp, 690.0) * big + dune(x * 0.80 - z * 0.60 + warp * 0.45, 260.0) * 15.0;
    let mesa = smoothstep(0.555, 0.605, fbm(x / 3900.0, z / 3900.0, 4, 631));
    let steps = (mesa * 170.0 + 60.0 * smoothstep(0.62, 0.66, fbm(x / 3900.0, z / 3900.0, 4, 631))) * smoothstep(3200.0, 5200.0, r);
    180.0 + sand * out * (1.0 - 0.8 * mesa) + steps
}

/// Cráteres de un tamaño: (altura) sumando los de las celdas vecinas.
fn craters(x: f64, z: f64, cell: f64, depth: f32, seed: u32) -> f32 {
    let (cx, cz) = ((x / cell).floor(), (z / cell).floor());
    let mut h = 0.0;
    for j in -1..=1 {
        for i in -1..=1 {
            let (a, b) = (cx as i32 + i, cz as i32 + j);
            if hash2(a, b, seed) > 0.62 {
                continue;
            }
            let (px, pz) = ((a as f64 + 0.2 + 0.6 * hash2(a, b, seed + 1) as f64) * cell, (b as f64 + 0.2 + 0.6 * hash2(a, b, seed + 2) as f64) * cell);
            let r = cell as f32 * (0.18 + 0.30 * hash2(a, b, seed + 3).powi(2));
            let d = (x - px).hypot(z - pz) as f32 / r;
            if d > 2.4 {
                continue;
            }
            // Fondo plano, pared empinada, borde levantado y manto alrededor.
            let bowl = if d < 1.0 { -(1.0 - smoothstep(0.35, 1.0, d)) } else { 0.0 };
            let rim = 0.26 * (-((d - 1.0) / if d < 1.0 { 0.16 } else { 0.42 }).powi(2)).exp();
            let peak = if cell > 5000.0 { 0.34 * (-(d / 0.16).powi(2)).exp() } else { 0.0 };
            h += (bowl + rim + peak) * r * depth;
        }
    }
    h
}

pub fn moon_height(x: f64, z: f64) -> f32 {
    // Un borde un poco ondulado: ningún cráter es un círculo perfecto.
    let (wx, wz) = (x + (fbm(x / 900.0, z / 900.0, 3, 301) as f64 - 0.5) * 260.0, z + (fbm(x / 900.0, z / 900.0, 3, 307) as f64 - 0.5) * 260.0);
    let mut h = 2500.0 + (fbm(x / 30_000.0, z / 30_000.0, 5, 311) - 0.5) * 2600.0 + (fbm(x / 1300.0, z / 1300.0, 4, 317) - 0.5) * 70.0;
    for (k, (cell, depth)) in [(52_000.0, 0.10), (21_000.0, 0.14), (8_000.0, 0.20), (2_900.0, 0.24), (1_050.0, 0.26), (380.0, 0.26), (140.0, 0.24)].into_iter().enumerate() {
        h += craters(wx, wz, cell, depth, 401 + k as u32 * 17);
    }
    h
}

/// Relieve de los mundos sin mapa, o de relleno si faltan los datos.
fn invented(world: World, x: f64, z: f64) -> f32 {
    match world {
        World::Earth => offline_height(x, z),
        World::Pole => pole_height(x, z),
        World::Desert => desert_height(x, z),
        World::Moon => moon_height(x, z),
    }
}

fn invented_forest(world: World, x: f64, z: f64, h: f32, slope: f32) -> f32 {
    match world {
        World::Earth => forest_density(x, z, h, slope),
        World::Pole => {
            let r = (x - VILLAGE.0).hypot(z - VILLAGE.1) as f32;
            // Pinar nevado en torno a la aldea, abierto hacia donde sale el trineo.
            let ring = smoothstep(135.0, 190.0, r) * (1.0 - smoothstep(1100.0, 2100.0, r));
            let lane = smoothstep(16.0, 34.0, (x as f32).abs()) ;
            ring * lane * smoothstep(0.36, 0.56, fbm(x / 170.0, z / 170.0, 3, 241)) * (1.0 - smoothstep(0.5, 0.9, slope)) * 0.75
        }
        World::Moon | World::Desert => 0.0,
    }
}

fn decode(png_bytes: &[u8]) -> anyhow::Result<Vec<f32>> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes)).read_info()?;
    let mut buf = vec![0u8; reader.output_buffer_size().ok_or_else(|| anyhow::anyhow!("tesela demasiado grande"))?];
    let info = reader.next_frame(&mut buf)?;
    anyhow::ensure!(info.width as usize == TEX && info.height as usize == TEX, "tamaño de tesela inesperado");
    anyhow::ensure!(info.bit_depth == png::BitDepth::Eight, "profundidad de tesela inesperada");
    let bpp = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => anyhow::bail!("formato de tesela inesperado: {other:?}"),
    };
    Ok(buf[..TEX * TEX * bpp]
        .chunks_exact(bpp)
        .map(|p| (p[0] as f32 * 256.0 + p[1] as f32 + p[2] as f32 / 256.0 - 32768.0).max(-20.0))
        .collect())
}

/// Muestra bilineal de la elevación en coordenadas de centro de píxel.
fn sample(h: &[f32], px: f32, py: f32) -> f32 {
    let (px, py) = (px.clamp(0.0, TEX as f32 - 1.0), py.clamp(0.0, TEX as f32 - 1.0));
    let (x0, y0) = (px.floor() as usize, py.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(TEX - 1), (y0 + 1).min(TEX - 1));
    let (fx, fy) = (px - x0 as f32, py - y0 as f32);
    let a = h[y0 * TEX + x0] + (h[y0 * TEX + x1] - h[y0 * TEX + x0]) * fx;
    let b = h[y1 * TEX + x0] + (h[y1 * TEX + x1] - h[y1 * TEX + x0]) * fx;
    a + (b - a) * fy
}

pub fn build(key: TileKey, proj: &Projection, png: Option<&[u8]>, map: Option<&[u8]>) -> TileData {
    let cover = map.and_then(|b| land_cover(key, b));
    let (x0, z0, size) = proj.tile_bounds(key);
    let origin = DVec3::new(x0 + size * 0.5, 0.0, z0 + size * 0.5);
    let px_m = (size / TEX as f64) as f32;
    let world = |ix: f32, iy: f32| (x0 + (ix as f64 + 0.5) * px_m as f64, z0 + (iy as f64 + 0.5) * px_m as f64);

    let heights = png.and_then(|b| decode(b).map_err(|e| log::warn!("tesela {key:?}: {e}")).ok()).unwrap_or_else(|| {
        (0..TEX * TEX)
            .map(|i| {
                let (x, z) = world((i % TEX) as f32, (i / TEX) as f32);
                invented(proj.world, x, z)
            })
            .collect()
    });
    let (min_h, max_h) = heights.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));

    // Oclusión ambiental barata: cuánto queda un punto por debajo de la media
    // de su vecindario (tabla de áreas sumadas).
    const R: usize = 8;
    let w = TEX + 1;
    let mut sat = vec![0f64; w * w];
    for y in 0..TEX {
        let mut row = 0f64;
        for x in 0..TEX {
            row += heights[y * TEX + x] as f64;
            sat[(y + 1) * w + x + 1] = sat[y * w + x + 1] + row;
        }
    }
    let mean = |x: usize, y: usize| {
        let (xa, xb) = (x.saturating_sub(R), (x + R + 1).min(TEX));
        let (ya, yb) = (y.saturating_sub(R), (y + R + 1).min(TEX));
        ((sat[yb * w + xb] - sat[ya * w + xb] - sat[yb * w + xa] + sat[ya * w + xa]) / ((xb - xa) * (yb - ya)) as f64) as f32
    };

    let mut texture = vec![0u8; TEX * TEX * 4];
    let mut forest = vec![0f32; TEX * TEX];
    for y in 0..TEX {
        for x in 0..TEX {
            let at = |xx: usize, yy: usize| heights[yy * TEX + xx];
            let (xa, xb) = (x.saturating_sub(1), (x + 1).min(TEX - 1));
            let (ya, yb) = (y.saturating_sub(1), (y + 1).min(TEX - 1));
            let dx = (at(xb, y) - at(xa, y)) / ((xb - xa) as f32 * px_m);
            let dz = (at(x, yb) - at(x, ya)) / ((yb - ya) as f32 * px_m);
            let n = Vec3::new(-dx, 1.0, -dz).normalize();
            let h = at(x, y);
            let (wx, wz) = world(x as f32, y as f32);
            let slope = (dx * dx + dz * dz).sqrt();
            let f = match &cover {
                // Bosque real: denso, con el borde algo roto y sin árboles en
                // paredes de roca ni por encima del límite natural.
                Some((c, _)) => {
                    let edge = smoothstep(0.25, 0.5, fbm(wx / 120.0, wz / 120.0, 3, 31));
                    c[y * TEX + x] * (0.8 + 0.2 * edge) * (1.0 - smoothstep(0.9, 1.3, slope)) * (1.0 - smoothstep(1950.0, 2250.0, h))
                }
                None => invented_forest(proj.world, wx, wz, h, slope),
            };
            forest[y * TEX + x] = f;
            // Oclusión 0 = agua (ríos y lagos del mapa); la tierra nunca baja de 0.3.
            // La orilla se promedia con los vecinos para que no salga en escalones.
            let wet = cover.as_ref().map_or(0.0, |(_, w)| {
                let near = |k: usize, d: usize| (k + d).saturating_sub(1).min(TEX - 1);
                (0..9).map(|k| w[near(y, k / 3) * TEX + near(x, k % 3)] * [0.25, 0.5, 0.25][k / 3] * [0.25, 0.5, 0.25][k % 3]).sum::<f32>()
            });
            let ao = (1.0 - (mean(x, y) - h) / (R as f32 * px_m) * 1.4).clamp(0.3, 1.0) * (1.0 - smoothstep(0.15, 0.85, wet));
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            texture[(y * TEX + x) * 4..][..4].copy_from_slice(&[q(n.x * 0.5 + 0.5), q(n.z * 0.5 + 0.5), q(f), q(ao)]);
        }
    }

    // Malla: rejilla más un faldón que tapa las rendijas entre niveles de detalle.
    let n = GRID + 1;
    let skirt = size as f32 * 0.03 + 20.0;
    let mut verts = Vec::with_capacity(n * n + 4 * n);
    let vertex = |i: usize, j: usize, drop: f32| {
        let (u, v) = (i as f32 / GRID as f32, j as f32 / GRID as f32);
        let h = sample(&heights, u * TEX as f32 - 0.5, v * TEX as f32 - 0.5);
        TerrainVertex { pos: [(u - 0.5) * size as f32, h - drop, (v - 0.5) * size as f32], uv: [u, v] }
    };
    for j in 0..n {
        for i in 0..n {
            verts.push(vertex(i, j, 0.0));
        }
    }
    for k in 0..n {
        verts.push(vertex(k, 0, skirt));
        verts.push(vertex(k, GRID, skirt));
        verts.push(vertex(0, k, skirt));
        verts.push(vertex(GRID, k, skirt));
    }

    let (trees, cells) = if key.z == MAX_ZOOM { plant(proj.world, key, &heights, &forest, x0, z0, size as f32) } else { (Vec::new(), Vec::new()) };

    TileData { key, origin, size: size as f32, heights, min_h, max_h, verts, texture, trees, cells }
}

/// Relieve de una tesela para quien construye cosas encima (poblaciones).
pub struct HeightField {
    x0: f64,
    z0: f64,
    size: f64,
    heights: Vec<f32>,
}

impl HeightField {
    pub fn load(key: TileKey, proj: &Projection) -> Self {
        let (x0, z0, size) = proj.tile_bounds(key);
        let px_m = size / TEX as f64;
        let png = if proj.world == World::Earth { super::fetch::terrarium(key).ok() } else { None };
        let heights = png.and_then(|b| decode(&b).ok()).unwrap_or_else(|| {
            (0..TEX * TEX).map(|i| invented(proj.world, x0 + ((i % TEX) as f64 + 0.5) * px_m, z0 + ((i / TEX) as f64 + 0.5) * px_m)).collect()
        });
        Self { x0, z0, size, heights }
    }

    /// Altura de la superficie tal como la dibuja la malla del terreno
    /// (misma rejilla y misma diagonal), para que nada flote ni se hunda.
    pub fn at(&self, x: f64, z: f64) -> f32 {
        let u = (((x - self.x0) / self.size) as f32).clamp(0.0, 1.0) * GRID as f32;
        let v = (((z - self.z0) / self.size) as f32).clamp(0.0, 1.0) * GRID as f32;
        let (i, j) = ((u as usize).min(GRID - 1), (v as usize).min(GRID - 1));
        let (fx, fy) = (u - i as f32, v - j as f32);
        let h = |i: usize, j: usize| sample(&self.heights, i as f32 / GRID as f32 * TEX as f32 - 0.5, j as f32 / GRID as f32 * TEX as f32 - 0.5);
        let (h00, h10, h01, h11) = (h(i, j), h(i + 1, j), h(i, j + 1), h(i + 1, j + 1));
        if fx + fy <= 1.0 {
            h00 + (h10 - h00) * fx + (h01 - h00) * fy
        } else {
            h11 + (h01 - h11) * (1.0 - fx) + (h10 - h11) * (1.0 - fy)
        }
    }
}

/// La Tierra entera, 1024×512 en latitud y longitud, para verla desde el
/// espacio: rgb el color de mares, tierras y hielos.
pub fn globe() -> anyhow::Result<Vec<u8>> {
    const Z: u8 = 2;
    let mut tiles = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            tiles.push(decode(&super::fetch::terrarium(TileKey { z: Z, x, y })?)?);
        }
    }
    let (w, h) = (1024usize, 512usize);
    let mut out = Vec::with_capacity(w * h * 4);
    let december = crate::astro::unix_from_civil(2026, 12, 24, 12, 0);
    for j in 0..h {
        let lat = 90.0 - (j as f64 + 0.5) * 180.0 / h as f64;
        let phi = lat.clamp(-85.0, 85.0).to_radians();
        let v = (1.0 - (phi.tan() + 1.0 / phi.cos()).ln() / std::f64::consts::PI) * 0.5 * 1024.0;
        for i in 0..w {
            let lon = (i as f64 + 0.5) * 360.0 / w as f64 - 180.0;
            let (px, py) = (i, (v as usize).min(1023));
            let height = tiles[py / 256 * 4 + px / 256][py % 256 * 256 + px % 256];
            let t = crate::climate::sea_level_temp(lat, lon, december) as f32 - height.max(0.0) * 5.5e-3;
            let r = fbm(i as f64 / 23.0, j as f64 / 23.0, 4, 501);
            let sea = height <= 0.0 && lat > -78.0;
            let c = if sea {
                let ice = smoothstep(-9.0, -15.0, t);
                Vec3::new(0.010, 0.035, 0.090).lerp(Vec3::new(0.75, 0.80, 0.86), ice)
            } else {
                // Verde cerca del ecuador y en lo templado; ocre en los desiertos.
                let dry = smoothstep(0.20, 0.75, (-((lat.abs() - 24.0) / 9.0).powi(2)).exp() as f32 * (0.55 + 0.9 * r));
                let green = Vec3::new(0.055, 0.105, 0.040).lerp(Vec3::new(0.10, 0.105, 0.055), r);
                let land = green.lerp(Vec3::new(0.40, 0.29, 0.17), dry);
                land.lerp(Vec3::new(0.82, 0.85, 0.90), smoothstep(1.0, -6.0, t + (r - 0.5) * 6.0))
            };
            let q = |v: f32| (v.clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8;
            out.extend([q(c.x), q(c.y), q(c.z), 0]);
        }
    }
    // Luces de ciudades en el canal alfa.
    for (_, lat, lon) in crate::places::WORLD {
        let (x, y) = (((lon + 180.0) / 360.0 * w as f64) as usize, ((90.0 - lat) / 180.0 * h as f64) as usize);
        for (dx, dy, a) in [(0usize, 0usize, 255u8), (1, 0, 120), (0, 1, 120), (1, 1, 60)] {
            out[(((y + dy).min(h - 1)) * w + (x + dx) % w) * 4 + 3] = a;
        }
    }
    Ok(out)
}

/// Índices compartidos por todas las teselas (rejilla + faldones).
pub fn indices() -> Vec<u16> {
    let n = GRID + 1;
    let at = |i: usize, j: usize| (j * n + i) as u16;
    let mut idx = Vec::with_capacity(GRID * GRID * 6 + GRID * 48);
    for j in 0..GRID {
        for i in 0..GRID {
            idx.extend([at(i, j), at(i, j + 1), at(i + 1, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)]);
        }
    }
    let skirt = |k: usize, edge: usize| (n * n + k * 4 + edge) as u16;
    for k in 0..GRID {
        let edges = [
            (at(k, 0), at(k + 1, 0), 0),
            (at(k, GRID), at(k + 1, GRID), 1),
            (at(0, k), at(0, k + 1), 2),
            (at(GRID, k), at(GRID, k + 1), 3),
        ];
        for (a, b, e) in edges {
            let (sa, sb) = (skirt(k, e), skirt(k + 1, e));
            // Dos caras por faldón: se ve desde ambos lados sin tocar el culling.
            idx.extend([a, b, sa, b, sb, sa, a, sa, b, b, sa, sb]);
        }
    }
    idx
}

fn plant(world: World, key: TileKey, heights: &[f32], forest: &[f32], x0: f64, z0: f64, size: f32) -> (Vec<TreeInstance>, Vec<TreeCell>) {
    let per_side = (size / TREE_SPACING) as usize;
    let per_cell = per_side.div_ceil(CELLS);
    let step = size / per_side as f32;
    let seed = key.x.wrapping_mul(7919) ^ key.y.wrapping_mul(104_729);
    let mut trees = Vec::new();
    let mut cells = Vec::with_capacity(CELLS * CELLS);
    for cz in 0..CELLS {
        for cx in 0..CELLS {
            let first = trees.len() as u32;
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for gz in cz * per_cell..((cz + 1) * per_cell).min(per_side) {
                for gx in cx * per_cell..((cx + 1) * per_cell).min(per_side) {
                    let r = |s: u32| hash2(gx as i32, gz as i32, seed.wrapping_add(s));
                    let (lx, lz) = ((gx as f32 + r(1)) * step, (gz as f32 + r(2)) * step);
                    let (px, pz) = (lx / size * TEX as f32 - 0.5, lz / size * TEX as f32 - 0.5);
                    let density = sample(forest, px, pz);
                    if r(3) >= density {
                        continue;
                    }
                    let h = sample(heights, px, pz);
                    let (wx, wz) = (x0 + lx as f64, z0 + lz as f64);
                    // Especie: frondosas en el valle, piceas arriba y alerces
                    // (amarillos en otoño) cerca del límite del bosque.
                    let mix = fbm(wx / 260.0, wz / 260.0, 2, 53) - 0.5;
                    let deciduous = (1.0 - smoothstep(750.0, 1250.0, h)) * 0.6 + mix * 0.5;
                    let larch = smoothstep(1300.0, 1750.0, h) * 0.4 + mix * 0.3;
                    let pick = r(4);
                    let species = if pick < deciduous && world == World::Earth {
                        DECIDUOUS
                    } else if pick > 1.0 - larch {
                        LARCH
                    } else {
                        SPRUCE
                    };
                    let stunt = 1.0 - 0.45 * smoothstep(1450.0, 1900.0, h);
                    let tall = if species == DECIDUOUS { 9.0 + r(5) * 10.0 } else { (13.0 + r(5) * 17.0) * stunt };
                    let packed = ((tall * 8.0) as u32).min(255) | species << 8 | ((r(6) * 255.0) as u32) << 16 | ((r(7) * 255.0) as u32) << 24;
                    let pos = Vec3::new(lx - size * 0.5, h, lz - size * 0.5);
                    lo = lo.min(pos);
                    hi = hi.max(pos + Vec3::Y * tall);
                    trees.push(TreeInstance { pos: pos.to_array(), packed });
                }
            }
            let count = trees.len() as u32 - first;
            if count > 0 {
                cells.push(TreeCell { first, count, center: (lo + hi) * 0.5, radius: (hi - lo).length() * 0.5 + 6.0 });
            }
        }
    }
    (trees, cells)
}
