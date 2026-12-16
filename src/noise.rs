//! Texturas 3D de ruido repetible para las nubes (receta de Schneider,
//! "Real-time volumetric cloudscapes"). Se generan en CPU al arrancar.

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Worley invertido (1 en el centro de la celda), repetible con periodo `freq`.
fn worley(p: [f32; 3], freq: i32, seed: u32) -> f32 {
    let q = [p[0] * freq as f32, p[1] * freq as f32, p[2] * freq as f32];
    let c = [q[0].floor() as i32, q[1].floor() as i32, q[2].floor() as i32];
    let mut best = f32::MAX;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let n = [c[0] + dx, c[1] + dy, c[2] + dz];
                let w = [n[0].rem_euclid(freq), n[1].rem_euclid(freq), n[2].rem_euclid(freq)];
                let h = hash(w[0], w[1], w[2], seed);
                let f = [
                    n[0] as f32 + unit(h),
                    n[1] as f32 + unit(h.wrapping_mul(0x9e37_79b9)),
                    n[2] as f32 + unit(h.wrapping_mul(0x85eb_ca6b)),
                ];
                let d = (q[0] - f[0]).powi(2) + (q[1] - f[1]).powi(2) + (q[2] - f[2]).powi(2);
                best = best.min(d);
            }
        }
    }
    1.0 - best.sqrt().min(1.0)
}

fn worley_fbm(p: [f32; 3], freq: i32, seed: u32) -> f32 {
    worley(p, freq, seed) * 0.625 + worley(p, freq * 2, seed + 1) * 0.25 + worley(p, freq * 4, seed + 2) * 0.125
}

/// Ruido de gradiente repetible, en -1..1 aproximadamente.
fn perlin(p: [f32; 3], freq: i32, seed: u32) -> f32 {
    let q = [p[0] * freq as f32, p[1] * freq as f32, p[2] * freq as f32];
    let c = [q[0].floor() as i32, q[1].floor() as i32, q[2].floor() as i32];
    let f = [q[0] - c[0] as f32, q[1] - c[1] as f32, q[2] - c[2] as f32];
    let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let u = [fade(f[0]), fade(f[1]), fade(f[2])];
    let grad = |ix: i32, iy: i32, iz: i32| {
        let h = hash((c[0] + ix).rem_euclid(freq), (c[1] + iy).rem_euclid(freq), (c[2] + iz).rem_euclid(freq), seed);
        let g = [unit(h) * 2.0 - 1.0, unit(h.wrapping_mul(0x9e37_79b9)) * 2.0 - 1.0, unit(h.wrapping_mul(0x85eb_ca6b)) * 2.0 - 1.0];
        let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt().max(1e-4);
        (g[0] * (f[0] - ix as f32) + g[1] * (f[1] - iy as f32) + g[2] * (f[2] - iz as f32)) / len
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(grad(0, 0, 0), grad(1, 0, 0), u[0]);
    let x10 = lerp(grad(0, 1, 0), grad(1, 1, 0), u[0]);
    let x01 = lerp(grad(0, 0, 1), grad(1, 0, 1), u[0]);
    let x11 = lerp(grad(0, 1, 1), grad(1, 1, 1), u[0]);
    lerp(lerp(x00, x10, u[1]), lerp(x01, x11, u[1]), u[2]) * 1.5
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Rellena un volumen `n`³ con `channels` bytes por vóxel, repartiendo las
/// rebanadas Z entre los hilos disponibles.
fn volume<const C: usize>(n: usize, f: impl Fn([f32; 3]) -> [u8; C] + Sync) -> Vec<u8> {
    let mut data = vec![0u8; n * n * n * C];
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
    let per = n.div_ceil(threads);
    std::thread::scope(|s| {
        for (ti, chunk) in data.chunks_mut(per * n * n * C).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, px) in chunk.chunks_exact_mut(C).enumerate() {
                    let (x, y, z) = (i % n, (i / n) % n, ti * per + i / (n * n));
                    let p = [(x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32, (z as f32 + 0.5) / n as f32];
                    px.copy_from_slice(&f(p));
                }
            });
        }
    });
    data
}

pub const BASE_SIZE: u32 = 96;
pub const DETAIL_SIZE: u32 = 32;

/// RGBA: R = Perlin-Worley, G/B/A = Worley fBm a frecuencias crecientes.
pub fn cloud_base() -> Vec<u8> {
    volume::<4>(BASE_SIZE as usize, |p| {
        let pfbm = perlin(p, 4, 11) * 0.55 + perlin(p, 8, 12) * 0.28 + perlin(p, 16, 13) * 0.17;
        let perlin01 = (pfbm * 0.5 + 0.5).clamp(0.0, 1.0);
        let g = worley_fbm(p, 3, 21);
        let b = worley_fbm(p, 6, 31);
        let a = worley_fbm(p, 12, 41);
        // remap(perlin, 0, 1, worley, 1): el Worley "infla" el Perlin en borlas.
        let pw = g + perlin01 * (1.0 - g);
        [to_u8(pw), to_u8(g), to_u8(b), to_u8(a)]
    })
}

pub fn cloud_detail() -> Vec<u8> {
    volume::<1>(DETAIL_SIZE as usize, |p| {
        [to_u8(worley_fbm(p, 2, 51) * 0.625 + worley_fbm(p, 4, 61) * 0.25 + worley_fbm(p, 8, 71) * 0.125)]
    })
}

pub const TILE2D_SIZE: u32 = 256;

/// Ruido 2D repetible de uso general (terreno, árboles): cuatro fBm
/// independientes en RGBA.
pub fn tile2d() -> Vec<u8> {
    let n = TILE2D_SIZE as usize;
    let mut data = vec![0u8; n * n * 4];
    for (i, px) in data.chunks_exact_mut(4).enumerate() {
        let p = [(i % n) as f32 / n as f32, (i / n) as f32 / n as f32, 0.5];
        for (c, out) in px.iter_mut().enumerate() {
            let seed = 200 + c as u32 * 10;
            let v = perlin(p, 4, seed) * 0.5 + perlin(p, 8, seed + 1) * 0.25 + perlin(p, 16, seed + 2) * 0.15 + perlin(p, 32, seed + 3) * 0.1;
            *out = to_u8(v * 0.75 + 0.5);
        }
    }
    data
}
