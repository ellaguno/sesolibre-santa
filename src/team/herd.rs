//! Animales con malla y texturas hechas fuera del juego, en versión normal y
//! mínima, con un mismo esqueleto: el del galope, dos huesos más de cola y, en el
//! elefante, cuatro de trompa.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use std::sync::mpsc::{channel, Receiver};
use wgpu::util::DeviceExt;

use super::{gait::{self, Gait}, sdf::{ball, tube, Material, SkinVertex}, BONES};
use crate::renderer::{bind, l_samp, l_tex, layout, tex_view, texture, upload, TexSpec};

const SPINE2: usize = 2;
const NECK1: usize = 3;
const TAIL: usize = 8;
const FRONT: [usize; 2] = [9, 13];
const HIND: [usize; 2] = [17, 21];
const TAIL2: usize = 25;
const TAIL3: usize = 26;
const TRUNK: usize = 27;

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Gallop,
    Pace,
    Walk,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pos: [f32; 3],
    normal: [i8; 4],
    bones: [u8; 4],
    weights: [u8; 4],
    uv: [u16; 2],
    /// 0 = cuerpo, 1 = pelo; lo demás, sin uso.
    part: [u8; 4],
}

/// Punto de un aro del arnés, con los pesos de la piel que tiene debajo.
struct Anchor {
    pos: Vec3,
    bones: [u8; 4],
    weights: [u8; 4],
}

/// Lo que se lee del archivo, listo para subir a la GPU.
struct Data {
    bind: [(Option<usize>, Vec3); BONES],
    verts: Vec<Vertex>,
    indices: Vec<u32>,
    /// Los últimos índices son el pelo.
    hair: u32,
    rings: [Vec<Anchor>; 2],
    /// Color, normales y pelo: lado y reducciones.
    maps: [(u32, Vec<Vec<u8>>); 3],
}

struct Files {
    mesh: &'static [u8],
    maps: [&'static [u8]; 3],
}

macro_rules! files {
    ($name:literal) => {
        files!($name, concat!($name, "_pelo"))
    };
    ($name:literal, $hair:expr) => {
        Files {
            mesh: include_bytes!(concat!("../../assets/", $name, ".bin")),
            maps: [
                include_bytes!(concat!("../../assets/", $name, "_color.png")),
                include_bytes!(concat!("../../assets/", $name, "_normal.png")),
                include_bytes!(concat!("../../assets/", $hair, ".png")),
            ],
        }
    };
}

/// Un Rey Mago: va sentado en la montura, con cadera, torso y cabeza.
macro_rules! king {
    ($name:literal, $mini:literal) => {
        Species {
            name: $name,
            full: files!($name, "sin_pelo"),
            mini: files!($mini, "sin_pelo"),
            hitch: (0, Vec3::ZERO),
            collar_top: (0, Vec3::ZERO),
            reach: [0.0; 2],
            tail: 0.0,
            step: Step::Walk,
            rate: 1.0,
        }
    };
}
pub static MELCHIOR: Species = king!("melchor", "melchor_mini");
pub static CASPAR: Species = king!("gaspar", "gaspar_mini");
pub static BALTHAZAR: Species = king!("baltasar", "baltasar_mini");

/// Lo que distingue a un animal de otro.
pub struct Species {
    name: &'static str,
    full: Files,
    mini: Files,
    /// Puntos de enganche, en la pose de reposo y con su hueso.
    pub hitch: (usize, Vec3),
    pub collar_top: (usize, Vec3),
    /// Alcance extra de las patas delanteras y traseras sobre el galope común.
    reach: [f32; 2],
    /// Cuánto levanta y mece la cola.
    tail: f32,
    step: Step,
    /// Ritmo de sus pasos respecto al galope del tiro.
    pub rate: f32,
}

pub static CAMEL: Species = Species {
    name: "dromedario",
    full: files!("camello"),
    mini: files!("camello_mini"),
    hitch: (SPINE2, Vec3::new(0.0, 2.137, -0.21)),
    collar_top: (NECK1, Vec3::new(0.0, 1.958, -0.597)),
    reach: [0.0; 2],
    tail: 0.7,
    step: Step::Pace,
    rate: 0.62,
};
pub static ELEPHANT: Species = Species {
    name: "elefante",
    full: files!("elefante"),
    mini: files!("elefante_mini"),
    hitch: (SPINE2, Vec3::new(0.0, 2.789, 0.0)),
    collar_top: (NECK1, Vec3::new(0.0, 2.918, -0.696)),
    reach: [0.0; 2],
    tail: 0.5,
    step: Step::Walk,
    rate: 0.42,
};
pub static HORSE: Species = Species {
    name: "caballo",
    full: files!("caballo"),
    mini: files!("caballo_mini"),
    hitch: (SPINE2, Vec3::new(0.0, 1.50, -0.165)),
    collar_top: (NECK1, Vec3::new(0.0, 1.56, -0.27)),
    reach: [0.30, 0.16],
    tail: 1.0,
    step: Step::Gallop,
    rate: 1.0,
};
pub static REINDEER: Species = Species {
    name: "reno",
    full: files!("reno"),
    mini: files!("reno_mini"),
    hitch: (SPINE2, Vec3::new(0.0, 1.35, 0.075)),
    collar_top: (NECK1, Vec3::new(0.0, 1.41, -0.13)),
    reach: [0.22, 0.12],
    tail: 0.4,
    step: Step::Gallop,
    rate: 1.0,
};

/// Lee el archivo por partes, en orden.
struct Cursor(&'static [u8]);

impl Cursor {
    fn take<T: Pod>(&mut self, n: usize) -> Vec<T> {
        let (head, rest) = self.0.split_at(n * std::mem::size_of::<T>());
        self.0 = rest;
        bytemuck::pod_collect_to_vec(head)
    }
}

/// Opacidad a partir de la cual el pelo se dibuja; igual en `herd.wgsl`.
const CUT: f32 = 0.42;

/// Imagen cuadrada en RGBA y sus reducciones. Con `hair` el color se promedia
/// según su opacidad y cada reducción conserva la superficie cubierta.
fn mips(png: &[u8], srgb: bool, hair: bool) -> anyhow::Result<(u32, Vec<Vec<u8>>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info()?;
    let mut data = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut data)?;
    let n = if info.color_type == png::ColorType::Rgba { 4 } else { 3 };
    anyhow::ensure!(info.bit_depth == png::BitDepth::Eight && info.width == info.height && info.width.is_power_of_two(), "textura inesperada");
    let mut top: Vec<u8> = data[..info.buffer_size()].chunks_exact(n).flat_map(|p| [p[0], p[1], p[2], if n == 4 { p[3] } else { 255 }]).collect();
    // Gamma 2 basta para promediar y es barata.
    let dec = |v: u8| if srgb { (v as f32 / 255.0).powi(2) } else { v as f32 / 255.0 };
    let enc = |v: f32| ((if srgb { v.sqrt() } else { v }) * 255.0 + 0.5) as u8;
    let lut: [f32; 256] = std::array::from_fn(|i| dec(i as u8));
    let covered = |px: &[u8], gain: f32| px.chunks_exact(4).filter(|p| p[3] as f32 * gain > CUT * 255.0).count() as f32 / (px.len() / 4) as f32;
    let target = covered(&top, 1.0);
    let (mut w, mut out) = (info.width as usize, Vec::new());
    while w > 4 {
        let half = w / 2;
        let mut next = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                let at = |dx: usize, dy: usize| &top[((y * 2 + dy) * w + x * 2 + dx) * 4..][..4];
                let q = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                let k = q.map(|p| if hair { p[3] as f32 + 0.5 } else { 1.0 });
                let sum: f32 = k.iter().sum();
                for c in 0..3 {
                    next.push(enc((0..4).map(|i| lut[q[i][c] as usize] * k[i]).sum::<f32>() / sum));
                }
                next.push((q.iter().map(|p| p[3] as u32).sum::<u32>() / 4) as u8);
            }
        }
        out.push(std::mem::replace(&mut top, next));
        w = half;
    }
    out.push(top);
    if hair {
        for level in &mut out[1..] {
            let (mut lo, mut hi) = (0.5f32, 6.0f32);
            for _ in 0..10 {
                let mid = (lo + hi) * 0.5;
                if covered(level, mid) < target { lo = mid } else { hi = mid }
            }
            level.chunks_exact_mut(4).for_each(|p| p[3] = (p[3] as f32 * hi).min(255.0) as u8);
        }
    }
    Ok((info.width, out))
}

fn load(f: &Files) -> anyhow::Result<Data> {
    let mut c = Cursor(f.mesh);
    anyhow::ensure!(c.take::<u8>(4) == b"ANI1", "malla dañada");
    let n = c.take::<u32>(6);
    anyhow::ensure!((1..=BONES).contains(&(n[0] as usize)), "esqueleto inesperado");
    let mut bind = [(None, Vec3::ZERO); BONES];
    for b in &mut bind[..n[0] as usize] {
        let parent = c.take::<i32>(1)[0];
        *b = ((parent >= 0).then_some(parent as usize), Vec3::from_slice(&c.take::<f32>(3)));
    }
    let verts = c.take::<Vertex>(n[1] as usize);
    let indices = c.take::<u32>((n[2] + n[3]) as usize);
    let mut ring = |count: u32| -> Vec<Anchor> {
        (0..count).map(|_| Anchor { pos: Vec3::from_slice(&c.take::<f32>(3)), bones: c.take::<[u8; 4]>(1)[0], weights: c.take::<[u8; 4]>(1)[0] }).collect()
    };
    let rings = [ring(n[4]), ring(n[5])];
    Ok(Data { bind, verts, indices, hair: n[3], rings, maps: [mips(f.maps[0], true, false)?, mips(f.maps[1], false, false)?, mips(f.maps[2], true, true)?] })
}

/// Collar y cincha de cuero rojo con cascabeles, pegados a la piel.
fn harness(rings: &[Vec<Anchor>; 2]) -> (Vec<SkinVertex>, Vec<u32>) {
    const SIDES: usize = 6;
    let leather = Material { color: Vec3::new(0.42, 0.03, 0.025), gloss: 0.35, emissive: 0.0 };
    let gold = Material { color: Vec3::new(0.62, 0.42, 0.10), gloss: 0.9, emissive: 0.0 };
    let (mut verts, mut idx) = (Vec::new(), Vec::new());
    for (ring, radius, bell, every) in [(&rings[0], 0.030, 0.030, 2), (&rings[1], 0.022, 0.022, 3)] {
        if ring.is_empty() {
            return (verts, idx);
        }
        let path: Vec<Vec3> = ring.iter().map(|a| a.pos).collect();
        let center = path.iter().sum::<Vec3>() / path.len() as f32;
        let first = verts.len();
        tube(&mut verts, &mut idx, &path, &[radius], SIDES, true, 0, &leather);
        for (i, v) in verts[first..].iter_mut().enumerate() {
            let a = &ring[i / SIDES];
            (v.bones, v.weights) = (a.bones, a.weights);
        }
        // Cascabeles en la mitad de abajo del collar y a los costados de la cincha.
        for a in ring.iter().step_by(every).filter(|a| (a.pos.y - center.y).abs() < 0.24 || a.pos.y < center.y) {
            let first = verts.len();
            ball(&mut verts, &mut idx, a.pos + (a.pos - center).normalize() * (radius + bell * 0.6), bell, 0, &gold);
            verts[first..].iter_mut().for_each(|v| (v.bones, v.weights) = (a.bones, a.weights));
        }
    }
    // Correa sobre el lomo, del collar a la cincha.
    let top = |ring: &[Anchor]| ring.iter().max_by(|a, b| a.pos.y.total_cmp(&b.pos.y)).map_or(Vec3::ZERO, |a| a.pos);
    let (a, b) = (top(&rings[0]), top(&rings[1]));
    tube(&mut verts, &mut idx, &[a, a.lerp(b, 0.5) + Vec3::Y * 0.012, b], &[0.018], SIDES, false, SPINE2 as u8, &leather);
    (verts, idx)
}

/// Una de las dos mallas, ya en la GPU.
struct Mesh {
    bind: wgpu::BindGroup,
    vbuf: wgpu::Buffer,
    ibuf: wgpu::Buffer,
    body: u32,
    all: u32,
    harness_vbuf: wgpu::Buffer,
    harness_ibuf: wgpu::Buffer,
    harness: u32,
}

pub struct Herd {
    pub species: &'static Species,
    pub layout: wgpu::BindGroupLayout,
    samp: wgpu::Sampler,
    skeleton: Option<[(Option<usize>, Vec3); BONES]>,
    mini: Option<Mesh>,
    full: Option<Mesh>,
    coming: Option<Receiver<anyhow::Result<Data>>>,
    failed: bool,
}

impl Herd {
    pub fn new(device: &wgpu::Device, species: &'static Species) -> Self {
        let dim = wgpu::TextureViewDimension::D2;
        Self {
            species,
            layout: layout(device, "caballo", &[l_tex(0, dim, false), l_tex(1, dim, false), l_tex(2, dim, false), l_samp(3)]),
            samp: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("caballo"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: 4,
                ..Default::default()
            }),
            skeleton: None,
            mini: None,
            full: None,
            coming: None,
            failed: false,
        }
    }

    fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, d: &Data) -> Mesh {
        let views: Vec<wgpu::TextureView> = d
            .maps
            .iter()
            .enumerate()
            .map(|(i, (size, levels))| {
                let tex = texture(device, TexSpec {
                    label: "caballo",
                    size: (*size, *size, 1),
                    format: if i == 1 { wgpu::TextureFormat::Rgba8Unorm } else { wgpu::TextureFormat::Rgba8UnormSrgb },
                    mips: levels.len() as u32,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                });
                for (m, px) in levels.iter().enumerate() {
                    let s = size >> m;
                    upload(queue, &tex, m as u32, (s, s, 1), 4, px);
                }
                tex.create_view(&Default::default())
            })
            .collect();
        let buf = |contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("caballo"), contents, usage });
        let (mut hv, hi) = harness(&d.rings);
        if hv.is_empty() {
            // Un jinete no lleva arnés, y un búfer no puede quedar vacío.
            hv.push(Zeroable::zeroed());
        }
        Mesh {
            bind: bind(device, "caballo", &self.layout, &[tex_view(&views[0]), tex_view(&views[1]), tex_view(&views[2]), wgpu::BindingResource::Sampler(&self.samp)]),
            vbuf: buf(bytemuck::cast_slice(&d.verts), wgpu::BufferUsages::VERTEX),
            ibuf: buf(bytemuck::cast_slice(&d.indices), wgpu::BufferUsages::INDEX),
            body: d.indices.len() as u32 - d.hair,
            all: d.indices.len() as u32,
            harness_vbuf: buf(bytemuck::cast_slice(&hv), wgpu::BufferUsages::VERTEX),
            harness_ibuf: buf(bytemuck::cast_slice(&hi), wgpu::BufferUsages::INDEX),
            harness: hi.len() as u32,
        }
    }

    /// Prepara lo que haga falta. La malla mínima se carga en el acto; la normal,
    /// en otro hilo y solo si se va a usar (`wait` la espera).
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, full: bool, wait: bool) {
        if self.mini.is_none() && !self.failed {
            match load(&self.species.mini) {
                Ok(d) => {
                    self.skeleton = Some(d.bind);
                    self.mini = Some(self.upload(device, queue, &d));
                }
                Err(e) => {
                    log::error!("{}: {e:#}", self.species.name);
                    self.failed = true;
                }
            }
        }
        if full && self.full.is_none() && !self.failed {
            let species = self.species;
            let rx = self.coming.get_or_insert_with(|| {
                let (tx, rx) = channel();
                std::thread::spawn(move || tx.send(load(&species.full)));
                rx
            });
            let got = if wait { rx.recv().ok() } else { rx.try_recv().ok() };
            match got {
                Some(Ok(d)) => {
                    self.full = Some(self.upload(device, queue, &d));
                    self.coming = None;
                }
                Some(Err(e)) => log::warn!("{} detallado: {e:#}", species.name),
                None => {}
            }
        }
    }

    /// Suelta la malla detallada de un animal que ya no se usa.
    pub fn release(&mut self) {
        (self.full, self.coming) = (None, None);
    }

    fn mesh(&self, full: bool) -> Option<&Mesh> {
        self.full.as_ref().filter(|_| full).or(self.mini.as_ref())
    }

    /// Cuerpo, y pelo recortado, de un animal.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipes: &[wgpu::RenderPipeline; 2], full: bool, body: u32) {
        let Some(m) = self.mesh(full) else { return };
        pass.set_bind_group(2, &m.bind, &[]);
        pass.set_vertex_buffer(0, m.vbuf.slice(..));
        pass.set_index_buffer(m.ibuf.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_pipeline(&pipes[0]);
        pass.draw_indexed(0..m.body, 0, body..body + 1);
        pass.set_pipeline(&pipes[1]);
        pass.draw_indexed(m.body..m.all, 0, body..body + 1);
    }

    /// El arnés va con el dibujo de las mallas sin textura.
    pub fn draw_harness(&self, pass: &mut wgpu::RenderPass<'_>, full: bool, first: u32) {
        let Some(m) = self.mesh(full) else { return };
        pass.set_vertex_buffer(0, m.harness_vbuf.slice(..));
        pass.set_index_buffer(m.harness_ibuf.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..m.harness, 0, first..first + 1);
    }

    /// Matrices de un jinete sobre el lomo `back` (en el espacio del animal). El torso y
    /// la cabeza compensan el vaivén y la inclinación `pitch`; `headless` esconde la cabeza a quien mira por sus ojos.
    pub fn ride(&self, back: Mat4, g: &Gait, pitch: f32, headless: bool) -> [Mat4; BONES] {
        let Some(bones) = &self.skeleton else { return [Mat4::from_scale(Vec3::ZERO); BONES] };
        let steady = Quat::from_mat4(&back).inverse();
        let ease = |k: f32| Quat::IDENTITY.slerp(steady, k);
        let beat = (g.phase * std::f32::consts::TAU).sin() * g.stride;
        let mut rot = [Quat::IDENTITY; BONES];
        rot[1] = ease(0.55) * Quat::from_rotation_x(-0.55 * pitch) * Quat::from_rotation_x(-0.05 * g.effort * g.stride + 0.025 * beat) * Quat::from_rotation_z(0.03 * (g.time * 0.7 + g.seed).sin());
        rot[2] = ease(0.35) * Quat::from_rotation_y(0.28 * (g.time * 0.23 + g.seed * 1.7).sin()) * Quat::from_rotation_x(0.05 * (g.time * 0.31 + g.seed).sin() - 0.02 * beat);
        let mut skin = gait::skin(bones, &rot, Vec3::ZERO).map(|m| back * m);
        if headless {
            let neck = bones[2].1;
            skin[2] = skin[1] * Mat4::from_translation(neck) * Mat4::from_scale(Vec3::splat(0.001)) * Mat4::from_translation(-neck);
        }
        skin
    }

    /// Matrices de piel: el galope común, con el alcance y la cola de la especie.
    pub fn pose(&self, g: &Gait) -> [Mat4; BONES] {
        use std::f32::consts::TAU;
        let Some(bones) = &self.skeleton else { return [Mat4::IDENTITY; BONES] };
        let mut rot = [Quat::IDENTITY; BONES];
        let (base, bob) = match self.species.step {
            Step::Gallop => gait::motion(g),
            step => gait::amble(g, step == Step::Walk),
        };
        rot[..gait::BONES].copy_from_slice(&base);
        let amp = (0.55 + 0.45 * g.effort) * g.stride;
        let tail = self.species.tail;
        // Galope más abierto: las delanteras se adelantan y cada par va menos a la vez.
        for (legs, reach, lead) in [(FRONT, self.species.reach[0], 0.0), (HIND, self.species.reach[1], 0.45)] {
            for (k, leg) in legs.into_iter().enumerate() {
                let a = g.phase * TAU - lead - if k == 0 { 0.0 } else { 0.55 };
                rot[leg] *= Quat::from_rotation_x(reach * amp * if lead == 0.0 { -a.sin() } else { a.sin() });
            }
        }
        // La cola flota hacia atrás con la marcha y cada tramo sigue al anterior.
        let sway = |lag: f32| (g.phase * TAU - lag).sin();
        let drift = |lag: f32| 0.16 * tail * (g.time * 0.9 + g.seed - lag).sin();
        let lift = -0.55 * amp * tail;
        rot[TAIL] = Quat::from_rotation_z(drift(0.0) * 0.5) * Quat::from_rotation_x(lift - 0.12 * amp * sway(0.9));
        rot[TAIL2] = Quat::from_rotation_z(drift(0.7)) * Quat::from_rotation_x(lift * 0.55 - 0.16 * amp * sway(1.8));
        rot[TAIL3] = Quat::from_rotation_z(drift(1.4) * 1.3) * Quat::from_rotation_x(lift * 0.25 - 0.22 * amp * sway(2.8));
        if self.species.step == Step::Walk {
            // La trompa va algo recogida al frente y cada tramo sigue al anterior.
            for (i, r) in rot[TRUNK..].iter_mut().enumerate() {
                let lag = i as f32 * 0.8;
                *r = Quat::from_rotation_z(0.10 * (g.time * 1.1 + g.seed - lag).sin()) * Quat::from_rotation_x(0.16 + 0.05 * i as f32 + 0.13 * (g.time * 0.8 - lag).sin());
            }
        }
        gait::skin(bones, &rot, bob)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn las_mallas_estan_completas() {
        std::thread::scope(|scope| {
            for s in [&HORSE, &REINDEER, &CAMEL, &ELEPHANT, &MELCHIOR, &CASPAR, &BALTHAZAR] {
                let [full, mini] = [&s.full, &s.mini].map(|f| scope.spawn(|| load(f).unwrap()));
                scope.spawn(move || {
                    let (full, mini) = (full.join().unwrap(), mini.join().unwrap());
                    for d in [&full, &mini] {
                        assert!(d.indices.iter().all(|i| (*i as usize) < d.verts.len()));
                        assert!(d.verts.iter().all(|v| v.weights.iter().map(|w| *w as u32).sum::<u32>() == 255 && v.bones.iter().all(|b| (*b as usize) < BONES)));
                        assert!(d.bind.iter().enumerate().all(|(i, (p, _))| p.is_none_or(|p| p < i)));
                    }
                    assert!(mini.indices.len() * 4 < full.indices.len());
                });
            }
        });
    }
}
