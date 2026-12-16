//! Modelado por campos de distancia con signo (SDF) y extracción de malla por
//! "surface nets". Las formas orgánicas salen de unir primitivas con un mínimo
//! suave, que funde los volúmenes como si fueran músculo bajo la piel.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

pub enum Shape {
    /// Cápsula con un radio distinto en cada extremo (esfera si a == b).
    Cone { a: Vec3, b: Vec3, ra: f32, rb: f32 },
    /// Segmento en el plano YZ extruido a lo ancho (X) y redondeado: tablas curvas.
    Slab { a: (f32, f32), b: (f32, f32), half_width: f32, r: f32 },
    Box { center: Vec3, half: Vec3, r: f32 },
}

pub struct Prim {
    pub shape: Shape,
    /// Radio de fusión con lo ya acumulado; 0 = unión dura.
    pub k: f32,
    /// Etiqueta libre: hueso en los animales, material en el trineo.
    pub tag: usize,
}

impl Prim {
    pub fn distance(&self, p: Vec3) -> f32 {
        match self.shape {
            Shape::Cone { a, b, ra, rb } => {
                let ba = b - a;
                let l2 = ba.length_squared();
                if l2 < 1e-10 {
                    return (p - a).length() - ra;
                }
                // Cono redondeado de Íñigo Quílez.
                let rr = ra - rb;
                let a2 = l2 - rr * rr;
                let il2 = 1.0 / l2;
                let pa = p - a;
                let y = pa.dot(ba);
                let z = y - l2;
                let x2 = (pa * l2 - ba * y).length_squared();
                let (y2, z2) = (y * y * l2, z * z * l2);
                let k = rr.signum() * rr * rr * x2;
                if z.signum() * a2 * z2 > k {
                    (x2 + z2).sqrt() * il2 - rb
                } else if y.signum() * a2 * y2 < k {
                    (x2 + y2).sqrt() * il2 - ra
                } else {
                    ((x2 * a2 * il2).sqrt() + y * rr) * il2 - ra
                }
            }
            Shape::Slab { a, b, half_width, r } => {
                let (py, pz) = (p.y - a.0, p.z - a.1);
                let (by, bz) = (b.0 - a.0, b.1 - a.1);
                let t = ((py * by + pz * bz) / (by * by + bz * bz).max(1e-10)).clamp(0.0, 1.0);
                let (dy, dz) = (py - by * t, pz - bz * t);
                let dx = (p.x.abs() - half_width).max(0.0);
                (dy * dy + dz * dz + dx * dx).sqrt() - r
            }
            Shape::Box { center, half, r } => {
                let q = (p - center).abs() - half;
                q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - r
            }
        }
    }
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

pub fn eval(prims: &[Prim], p: Vec3) -> f32 {
    prims.iter().fold(f32::MAX, |d, prim| smin(d, prim.distance(p), prim.k))
}

pub struct RawMesh {
    pub pos: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    pub tris: Vec<[u32; 3]>,
}

/// Extrae la superficie de nivel cero dentro de la caja `lo..hi`.
/// `floor` recorta todo lo que quede por debajo de esa altura (suelas planas).
pub fn mesh(prims: &[Prim], lo: Vec3, hi: Vec3, cell: f32, floor: Option<f32>) -> RawMesh {
    let field = |p: Vec3| {
        let d = eval(prims, p);
        floor.map_or(d, |y| d.max(y - p.y))
    };
    let n = ((hi - lo) / cell).ceil().as_uvec3() + 1;
    let (nx, ny, nz) = (n.x as usize + 1, n.y as usize + 1, n.z as usize + 1);
    let at = |i: usize, j: usize, k: usize| lo + Vec3::new(i as f32, j as f32, k as f32) * cell;

    // Muestreo del campo, repartido por rebanadas entre los hilos.
    let mut values = vec![0f32; nx * ny * nz];
    let threads = std::thread::available_parallelism().map_or(4, |t| t.get());
    let slab = nz.div_ceil(threads);
    std::thread::scope(|s| {
        for (ti, chunk) in values.chunks_mut(slab * nx * ny).enumerate() {
            let field = &field;
            s.spawn(move || {
                for (i, v) in chunk.iter_mut().enumerate() {
                    *v = field(at(i % nx, (i / nx) % ny, ti * slab + i / (nx * ny)));
                }
            });
        }
    });
    let val = |i: usize, j: usize, k: usize| values[(k * ny + j) * nx + i];

    // Un vértice por celda cruzada por la superficie: el promedio de los
    // cruces en sus aristas.
    let (cx, cy, cz) = (nx - 1, ny - 1, nz - 1);
    let mut cell_vertex = vec![u32::MAX; cx * cy * cz];
    let mut pos = Vec::new();
    const EDGES: [(usize, usize); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    for k in 0..cz {
        for j in 0..cy {
            for i in 0..cx {
                let corner = |c: usize| (i + (c & 1), j + ((c >> 1) & 1), k + (c >> 2));
                let d: [f32; 8] = std::array::from_fn(|c| {
                    let (a, b, cc) = corner(c);
                    val(a, b, cc)
                });
                if d.iter().all(|v| *v < 0.0) || d.iter().all(|v| *v >= 0.0) {
                    continue;
                }
                let (mut sum, mut count) = (Vec3::ZERO, 0.0);
                for (a, b) in EDGES {
                    if (d[a] < 0.0) != (d[b] < 0.0) {
                        let t = d[a] / (d[a] - d[b]);
                        let (pa, pb) = (corner(a), corner(b));
                        sum += at(pa.0, pa.1, pa.2).lerp(at(pb.0, pb.1, pb.2), t);
                        count += 1.0;
                    }
                }
                cell_vertex[(k * cy + j) * cx + i] = pos.len() as u32;
                pos.push(sum / count);
            }
        }
    }

    // Normales por gradiente del campo.
    let e = cell * 0.5;
    let normal: Vec<Vec3> = pos
        .iter()
        .map(|&p| {
            Vec3::new(
                field(p + Vec3::X * e) - field(p - Vec3::X * e),
                field(p + Vec3::Y * e) - field(p - Vec3::Y * e),
                field(p + Vec3::Z * e) - field(p - Vec3::Z * e),
            )
            .normalize_or_zero()
        })
        .collect();

    // Un cuadrilátero por arista de la rejilla que cruza la superficie.
    let mut tris = Vec::new();
    let cv = |i: usize, j: usize, k: usize| cell_vertex[(k * cy + j) * cx + i];
    for k in 1..cz {
        for j in 1..cy {
            for i in 1..cx {
                let d0 = val(i, j, k);
                for axis in 0..3 {
                    let d1 = match axis {
                        0 => val(i + 1, j, k),
                        1 => val(i, j + 1, k),
                        _ => val(i, j, k + 1),
                    };
                    if (d0 < 0.0) == (d1 < 0.0) {
                        continue;
                    }
                    let q = match axis {
                        0 => [cv(i, j - 1, k - 1), cv(i, j, k - 1), cv(i, j, k), cv(i, j - 1, k)],
                        1 => [cv(i - 1, j, k - 1), cv(i - 1, j, k), cv(i, j, k), cv(i, j, k - 1)],
                        _ => [cv(i - 1, j - 1, k), cv(i, j - 1, k), cv(i, j, k), cv(i - 1, j, k)],
                    };
                    if q.contains(&u32::MAX) {
                        continue;
                    }
                    // Orientar hacia afuera con la normal del campo.
                    let face = (pos[q[1] as usize] - pos[q[0] as usize]).cross(pos[q[2] as usize] - pos[q[0] as usize]);
                    if face.dot(normal[q[0] as usize] + normal[q[2] as usize]) >= 0.0 {
                        tris.extend([[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
                    } else {
                        tris.extend([[q[0], q[2], q[1]], [q[0], q[3], q[2]]]);
                    }
                }
            }
        }
    }
    RawMesh { pos, normal, tris }
}

/// Vértice de las mallas con esqueleto (renos, trineo, correas).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct SkinVertex {
    pub pos: [f32; 3],
    pub normal: [i8; 4],
    pub bones: [u8; 4],
    pub weights: [u8; 4],
    pub color: [u8; 4],
    /// brillo, emisión, largo del pelo (1 = 12 cm), sin uso.
    pub mat: [u8; 4],
}

pub struct Material {
    pub color: Vec3,
    pub gloss: f32,
    pub emissive: f32,
    /// Largo del pelo en metros.
    pub fur: f32,
}

pub const MAX_FUR: f32 = 0.12;

pub fn vertex(pos: Vec3, normal: Vec3, bones: [u8; 4], weights: [u8; 4], m: &Material) -> SkinVertex {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    // Los colores se guardan con raíz cuadrada para no perder los tonos oscuros.
    let c = m.color.max(Vec3::ZERO).map(f32::sqrt);
    let n = (normal * 127.0).round();
    SkinVertex {
        pos: pos.to_array(),
        normal: [n.x as i8, n.y as i8, n.z as i8, 0],
        bones,
        weights,
        color: [q(c.x), q(c.y), q(c.z), 255],
        mat: [q(m.gloss), q(m.emissive / 8.0), q(m.fur / MAX_FUR), 0],
    }
}

/// Tubo de sección circular a lo largo de una polilínea, rígido a un hueso.
#[allow(clippy::too_many_arguments)]
pub fn tube(verts: &mut Vec<SkinVertex>, idx: &mut Vec<u32>, path: &[Vec3], radii: &[f32], sides: usize, closed: bool, bone: u8, m: &Material) {
    let n = path.len();
    let base = verts.len() as u32;
    let mut up = Vec3::Y;
    for i in 0..n {
        let prev = if i > 0 { path[i - 1] } else if closed { path[n - 1] } else { path[i] };
        let next = if i + 1 < n { path[i + 1] } else if closed { path[0] } else { path[i] };
        let t = (next - prev).normalize_or_zero();
        if t.dot(up).abs() > 0.95 {
            up = Vec3::X;
        }
        let u = t.cross(up).normalize();
        let v = t.cross(u);
        up = v.cross(t).normalize_or(up);
        for s in 0..sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            let nrm = u * a.cos() + v * a.sin();
            verts.push(vertex(path[i] + nrm * radii[i.min(radii.len() - 1)], nrm, [bone, 0, 0, 0], [255, 0, 0, 0], m));
        }
    }
    let rings = if closed { n } else { n - 1 };
    for i in 0..rings {
        for s in 0..sides {
            let at = |ring: usize, side: usize| base + ((ring % n) * sides + side % sides) as u32;
            idx.extend([at(i, s), at(i + 1, s), at(i, s + 1), at(i, s + 1), at(i + 1, s), at(i + 1, s + 1)]);
        }
    }
}

/// Esfera pequeña (cascabeles, remaches).
pub fn ball(verts: &mut Vec<SkinVertex>, idx: &mut Vec<u32>, center: Vec3, r: f32, bone: u8, m: &Material) {
    let path: Vec<Vec3> = (0..=4).map(|i| center + Vec3::Y * r * -(i as f32 / 4.0 * std::f32::consts::PI).cos()).collect();
    let radii: Vec<f32> = (0..=4).map(|i| r * (i as f32 / 4.0 * std::f32::consts::PI).sin().max(0.02)).collect();
    tube(verts, idx, &path, &radii, 6, false, bone, m);
}
