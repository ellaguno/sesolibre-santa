//! El tiro: ocho renos o caballos enganchados de dos en dos, el trineo y sus correas.
//! O los tres animales de los Reyes Magos, sin trineo: uno montado y dos a los lados.

mod gait;
mod herd;
pub mod panel;
mod saddle;
mod sdf;
pub mod sleigh;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

use crate::renderer::{fullscreen, l_tex, l_uniform, layout, pipeline, shader, PipeSpec, HDR_FORMAT};
use gait::Gait;
use sdf::{Material, SkinVertex};

const ANIMALS: usize = 8;
/// Huesos por cuerpo: los del galope, dos más en la cola y cuatro en la trompa.
const BONES: usize = 31;
const BODIES: usize = 10;
/// Los Reyes ocupan los lugares que deja libres el tiro.
const KING_BODY: usize = 3;
const SPINE: usize = 1;
const SLEIGH_BODY: usize = 8;
const RIBBON_BODY: usize = 9;
const RIBBON_VERTS: usize = 6144;

/// Quién tira del trineo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Animal {
    Reindeer,
    Horse,
    /// Los Reyes Magos: el jugador va con uno y los otros dos lo acompañan.
    Kings(King),
}

/// Cada rey con su animal; el orden es el de `HERDS` y demás tablas de la caravana.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum King {
    /// Gaspar, en dromedario.
    Caspar,
    /// Melchor, a caballo.
    Melchior,
    /// Baltasar, en elefante.
    Balthazar,
}

impl King {
    pub fn next(self) -> Self {
        match self {
            King::Caspar => King::Melchior,
            King::Melchior => King::Balthazar,
            King::Balthazar => King::Caspar,
        }
    }

    /// Sus ojos, en el espacio del trineo.
    pub fn eye(self) -> Vec3 {
        EYES[self as usize]
    }

    /// Sitio de cada uno en la caravana (m): este rey al centro y los otros a los lados.
    fn places(self) -> [Vec3; 3] {
        const RIDDEN: Vec3 = Vec3::ZERO;
        const LEFT: Vec3 = Vec3::new(-3.6, 0.25, -5.0);
        const RIGHT: Vec3 = Vec3::new(4.8, -0.35, -6.6);
        match self {
            King::Caspar => [RIDDEN, LEFT, RIGHT],
            // El caballo es más bajo: el dromedario se aparta para que quepa entero.
            King::Melchior => [Vec3::new(-4.3, -0.6, -7.2), RIDDEN, RIGHT],
            King::Balthazar => [RIGHT, LEFT, RIDDEN],
        }
    }
}

/// Ojos de cada rey cuando va al centro.
const EYES: [Vec3; 3] = [Vec3::new(0.0, 3.10, -0.10), Vec3::new(0.0, 2.30, -0.17), Vec3::new(0.0, 3.68, -0.06)];
/// Luz cálida que acompaña a cada animal cuando va al lado (x hacia el centro): dónde y cuánta.
const LAMPS: [(Vec3, f32); 3] = [(Vec3::new(1.1, 3.2, 0.6), 0.6), (Vec3::new(0.9, 2.7, 0.6), 0.45), (Vec3::new(1.9, 3.5, 0.6), 1.3)];
/// Manos de cada rey de la caravana, a la derecha (la otra es su reflejo).
const HANDS: [Vec3; 3] = [Vec3::new(0.146, 2.55, -0.30), Vec3::new(0.19, 1.76, -0.42), Vec3::new(0.176, 3.13, -0.30)];
/// Su lugar en `Team::herds`.
const HERDS: [usize; 3] = [2, 1, 3];

impl Animal {
    /// Distancia del enganche a la primera fila y de una fila a la siguiente (m).
    fn rows(self) -> (f32, f32) {
        match self {
            Animal::Horse => (2.60, 3.10),
            _ => (2.35, 2.75),
        }
    }

    /// Los lugares de `Team::herds` que ocupa.
    fn herds(self) -> &'static [usize] {
        match self {
            Animal::Reindeer => &[0],
            Animal::Horse => &[1],
            Animal::Kings(_) => &[1, 2, 3],
        }
    }

    /// De dónde sale cada quien.
    pub fn home(self) -> crate::geo::World {
        if self.mounted() { crate::geo::World::Desert } else { crate::geo::World::Pole }
    }

    /// Va montado, sin trineo ni tablero.
    pub fn mounted(self) -> bool {
        self.rider().is_some()
    }

    /// Con qué rey va el jugador.
    pub fn rider(self) -> Option<King> {
        match self {
            Animal::Kings(k) => Some(k),
            _ => None,
        }
    }
}

/// Postura del trineo en el mundo. `yaw` 0 mira al norte (-Z) y crece hacia el
/// este; `roll` positivo inclina a la derecha.
#[derive(Clone, Copy)]
pub struct SleighPose {
    pub pos: DVec3,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub yaw_rate: f32,
    pub pitch_rate: f32,
    pub speed: f32,
    /// 1 en vuelo, 0 posado en la nieve.
    pub air: f32,
}

pub fn orientation(yaw: f32, pitch: f32, roll: f32) -> Quat {
    Quat::from_rotation_y(-yaw) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(-roll)
}

impl SleighPose {
    pub fn rotation(&self) -> Quat {
        orientation(self.yaw, self.pitch, self.roll)
    }

    /// Punto del espacio del trineo llevado al mundo.
    pub fn to_world(&self, local: Vec3) -> DVec3 {
        self.pos + (self.rotation() * local).as_dvec3()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TeamUniform {
    bones: [[[f32; 4]; 4]; BODIES * BONES],
    info: [[f32; 4]; BODIES],
    lights: [[f32; 4]; 3],
}

pub struct Team {
    pub animal: Animal,
    /// Esperar a la malla detallada en vez de mostrar antes la mínima (captura).
    pub patient: bool,
    herds: [herd::Herd; 4],
    /// Los Reyes, en el orden de `King`.
    kings: [herd::Herd; 3],
    /// Sus monturas: vértices, índices y cuántos.
    saddles: Vec<(wgpu::Buffer, wgpu::Buffer, u32)>,
    herd_pipelines: [wgpu::RenderPipeline; 2],
    /// Filas con la malla detallada.
    detailed_rows: usize,
    device: wgpu::Device,
    pipeline: wgpu::RenderPipeline,
    ribbon_pipeline: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    sleigh_vbuf: wgpu::Buffer,
    sleigh_ibuf: wgpu::Buffer,
    sleigh_indices: u32,
    metal_vbuf: wgpu::Buffer,
    metal_ibuf: wgpu::Buffer,
    metal_indices: u32,
    decal_pipeline: wgpu::RenderPipeline,
    decal_bind: wgpu::BindGroup,
    decal_layout: wgpu::BindGroupLayout,
    decal_samp: wgpu::Sampler,
    decal_vbuf: wgpu::Buffer,
    decal_count: u32,
    needles: panel::Needles,
    /// Lecturas que muestra el tablero.
    pub dash: panel::Dash,
    ribbon_vbuf: wgpu::Buffer,
    ribbon_count: u32,
    phases: [f32; ANIMALS],
    pub visible: bool,
}

/// Vaivén propio de cada animal de la caravana (m): cercanía, altura y adelanto. Dos ondas
/// lentas de periodos que no casan, distintas en cada uno, para que nunca vayan a la par.
fn wander(i: usize, time: f32) -> Vec3 {
    const REACH: Vec3 = Vec3::new(0.50, 0.55, 0.90);
    let axis = |k: usize| {
        let (a, b) = (seeded(i, 5.0 + k as f32), seeded(i, 9.0 + k as f32));
        let slow = 0.24 + 0.05 * k as f32 + 0.07 * a;
        0.65 * (time * slow + a * 17.0).sin() + 0.35 * (time * slow * 2.37 + b * 17.0).sin()
    };
    Vec3::new(axis(0), axis(1), axis(2)) * REACH
}

fn seeded(i: usize, salt: f32) -> f32 {
    ((i as f32 * 12.9898 + salt * 78.233).sin() * 43_758.547).fract().abs()
}

impl Team {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene_layout: &wgpu::BindGroupLayout) -> Self {
        let t0 = std::time::Instant::now();
        let (sleigh_verts, sleigh_idx) = sleigh::build();
        let (metal_verts, metal_idx) = panel::build();
        log::info!(
            "trineo generado en {:.0} ms: {} triángulos",
            t0.elapsed().as_secs_f32() * 1000.0,
            sleigh_idx.len() / 3
        );

        let team_layout = layout(device, "tiro", &[l_uniform(0)]);
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tiro"),
            size: std::mem::size_of::<TeamUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tiro"),
            layout: &team_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });

        let module = shader(device, "skinned", concat!(include_str!("../shaders/team_common.wgsl"), include_str!("../shaders/skinned.wgsl")), true);
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Uint8x4, 3 => Unorm8x4, 4 => Unorm8x4, 5 => Unorm8x4];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SkinVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        })];
        let layouts = [scene_layout, &team_layout];
        let spec = |cull| PipeSpec {
            depth: Some((true, wgpu::CompareFunction::Greater)),
            buffers: &buffers,
            cull,
            ..fullscreen("skinned", &layouts, &module, HDR_FORMAT)
        };
        let pipeline_main = pipeline(device, spec(Some(wgpu::Face::Back)));
        let ribbon_pipeline = pipeline(device, spec(None));

        let herds = [&herd::REINDEER, &herd::HORSE, &herd::CAMEL, &herd::ELEPHANT].map(|s| herd::Herd::new(device, s));
        let kings = [&herd::CASPAR, &herd::MELCHIOR, &herd::BALTHAZAR].map(|s| herd::Herd::new(device, s));
        let herd_module = shader(device, "animales", concat!(include_str!("../shaders/team_common.wgsl"), include_str!("../shaders/herd.wgsl")), true);
        let herd_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Uint8x4, 3 => Unorm8x4, 4 => Unorm16x2];
        let herd_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<herd::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &herd_attrs,
        })];
        let herd_layouts = [scene_layout, &team_layout, &herds[0].layout];
        let herd_pipelines = [("fs_body", Some(wgpu::Face::Back)), ("fs_hair", None)].map(|(fs, cull)| {
            pipeline(device, PipeSpec { fs, depth: Some((true, wgpu::CompareFunction::Greater)), buffers: &herd_buffers, cull, ..fullscreen("animales", &herd_layouts, &herd_module, HDR_FORMAT) })
        });

        // Calcas del tablero: alfa premultiplicado, sin escribir profundidad.
        let decal_layout = layout(device, "tablero", &[
            l_tex(0, wgpu::TextureViewDimension::D2, false),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ]);
        let samp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tablero"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let decal_bind = crate::renderer::bind(device, "tablero", &decal_layout, &[
            wgpu::BindingResource::TextureView(&panel::atlas(device, queue)),
            wgpu::BindingResource::Sampler(&samp),
        ]);
        let decal_module = shader(device, "panel", concat!(include_str!("../shaders/team_common.wgsl"), include_str!("../shaders/panel.wgsl")), true);
        let decal_layouts = [scene_layout, &team_layout, &decal_layout];
        let decal_pipeline = pipeline(device, PipeSpec {
            depth: Some((false, wgpu::CompareFunction::GreaterEqual)),
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<panel::PanelVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &panel::ATTRS,
            })],
            ..fullscreen("panel", &decal_layouts, &decal_module, HDR_FORMAT)
        });

        let buf = |label, contents: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let ribbon_vbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("correas"),
            size: (RIBBON_VERTS * std::mem::size_of::<SkinVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let saddles = [&saddle::CAMEL, &saddle::HORSE, &saddle::ELEPHANT]
            .map(|s| {
                let (v, i, _) = saddle::build(s);
                (buf("montura", bytemuck::cast_slice(&v), wgpu::BufferUsages::VERTEX), buf("montura", bytemuck::cast_slice(&i), wgpu::BufferUsages::INDEX), i.len() as u32)
            })
            .into();
        Self {
            animal: Animal::Reindeer,
            patient: false,
            herds,
            kings,
            saddles,
            herd_pipelines,
            detailed_rows: 4,
            device: device.clone(),
            pipeline: pipeline_main,
            ribbon_pipeline,
            ubuf,
            bind,
            sleigh_vbuf: buf("trineo", bytemuck::cast_slice(&sleigh_verts), wgpu::BufferUsages::VERTEX),
            sleigh_ibuf: buf("trineo", bytemuck::cast_slice(&sleigh_idx), wgpu::BufferUsages::INDEX),
            sleigh_indices: sleigh_idx.len() as u32,
            metal_vbuf: buf("tablero", bytemuck::cast_slice(&metal_verts), wgpu::BufferUsages::VERTEX),
            metal_ibuf: buf("tablero", bytemuck::cast_slice(&metal_idx), wgpu::BufferUsages::INDEX),
            metal_indices: metal_idx.len() as u32,
            decal_pipeline,
            decal_bind,
            decal_layout,
            decal_samp: samp,
            decal_vbuf: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("calcas"),
                size: (panel::MAX_VERTS * std::mem::size_of::<panel::PanelVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            decal_count: 0,
            needles: Default::default(),
            dash: Default::default(),
            ribbon_vbuf,
            ribbon_count: 0,
            // Las parejas van casi a compás; las filas, desfasadas entre sí.
            phases: std::array::from_fn(|i| (i / 2) as f32 * 0.31 + (i % 2) as f32 * 0.12 + seeded(i, 1.0) * 0.08),
            visible: true,
        }
    }

    /// Vuelve a pintar los rótulos del tablero, por si cambió el idioma.
    pub fn repaint(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        self.decal_bind = crate::renderer::bind(device, "tablero", &self.decal_layout, &[
            wgpu::BindingResource::TextureView(&panel::atlas(device, queue)),
            wgpu::BindingResource::Sampler(&self.decal_samp),
        ]);
    }

    /// Avanza la animación y sube a la GPU huesos, luces y correas.
    /// `quality` elige cuántas filas llevan la malla detallada (1 = todas).
    pub fn update(&mut self, queue: &wgpu::Queue, cam: DVec3, s: &SleighPose, dt: f32, time: f32, quality: f32) {
        // En la calidad más baja, todos con la malla mínima; en las
        // intermedias, solo las filas del fondo.
        self.detailed_rows = if quality < 0.55 { 0 } else if quality < 0.95 { 2 } else { 4 };
        let used = self.animal.herds();
        for (k, h) in self.herds.iter_mut().enumerate() {
            if used.contains(&k) {
                h.prepare(&self.device, queue, self.detailed_rows > 0, self.patient);
            } else {
                h.release();
            }
        }
        for (i, k) in self.kings.iter_mut().enumerate() {
            if let Some(rider) = self.animal.rider() {
                k.prepare(&self.device, queue, self.detailed_rows > if i == rider as usize { 0 } else { 2 }, self.patient);
            } else {
                k.release();
            }
        }
        if let Some(rider) = self.animal.rider() {
            return self.update_caravan(queue, cam, s, dt, time, rider);
        }
        let herd = &self.herds[used[0]];
        let (first_row, row_gap) = self.animal.rows();
        let mut u = TeamUniform::zeroed();
        let rel = |p: DVec3| (p - cam).as_vec3();
        let q = s.rotation();
        let effort = (0.55 + s.pitch * 1.2 + (s.speed - 45.0) / 180.0).clamp(0.3, 1.0);
        // En tierra trotan según la velocidad y se paran al detenerse.
        let stride = s.air.max((s.speed / 14.0).min(1.0));

        // El tiro se curva por delante del trineo siguiendo el giro en curso.
        let bend_yaw = (s.yaw_rate / s.speed.max(10.0)).clamp(-0.035, 0.035);
        let bend_pitch = (s.pitch_rate / s.speed.max(10.0)).clamp(-0.03, 0.03);
        let hitch = s.to_world(sleigh::HITCH);
        let frame_at = |d: f32| {
            let mid = orientation(s.yaw + bend_yaw * d * 0.5, s.pitch + bend_pitch * d * 0.5, 0.0);
            let rot = orientation(s.yaw + bend_yaw * d, s.pitch + bend_pitch * d, s.roll * 0.7);
            (hitch + (mid * Vec3::NEG_Z * d).as_dvec3(), rot)
        };
        let line_at = |d: f32| {
            let (p, rot) = frame_at(d);
            rel(p) + rot * Vec3::new(0.0, 0.25 + 0.036 * (d - 2.35).max(0.0), 0.0)
        };

        let mut hitches = [Vec3::ZERO; ANIMALS];
        let mut collars = [Vec3::ZERO; ANIMALS];
        let row_dist = |row: usize| first_row + row_gap * row as f32;
        for i in 0..ANIMALS {
            let (row, side) = (i / 2, if i % 2 == 0 { 1.0 } else { -1.0 });
            let seed = i as f32 * 7.31 + 1.7;
            let (center, rot) = frame_at(row_dist(row));
            // Cada animal flota un poco a su aire dentro del arnés.
            let drift = Vec3::new(
                0.07 * (time * 0.41 + seed).sin(),
                0.06 * (time * 0.53 + seed * 1.3).sin(),
                0.10 * (time * 0.37 + seed * 0.7).sin(),
            );
            let drift = drift * s.air;
            let own = Quat::from_rotation_z(0.035 * (time * 0.6 + seed).sin()) * Quat::from_rotation_y(0.03 * (time * 0.45 + seed * 2.0).sin());
            let scale = 0.95 + 0.1 * seeded(i, 2.0);
            let origin = rel(center) + rot * (Vec3::new(side * if self.animal == Animal::Horse { 0.80 } else { 0.74 }, -0.30 + 0.10 * row as f32, 0.0) + drift);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(scale), rot * own, origin);

            self.phases[i] = (self.phases[i] + dt * (1.55 + 0.45 * effort) * (0.25 + 0.75 * stride) * (0.985 + 0.03 * seeded(i, 3.0))).fract();
            let gait = Gait { phase: self.phases[i], effort, stride, time, seed };
            let skin = herd.pose(&gait);
            let (hitch, collar) = (herd.species.hitch, herd.species.collar_top);
            for (b, m) in skin.iter().enumerate() {
                u.bones[i * BONES + b] = (model * *m).to_cols_array_2d();
            }
            hitches[i] = (model * skin[hitch.0]).transform_point3(hitch.1);
            collars[i] = (model * skin[collar.0]).transform_point3(collar.1);
            u.info[i] = [0.0, 0.85 + 0.3 * seeded(i, 4.0), seed, 0.0];
        }
        u.bones[SLEIGH_BODY * BONES] = Mat4::from_rotation_translation(q, rel(s.pos)).to_cols_array_2d();
        u.info[SLEIGH_BODY] = [0.0, 1.0, 0.0, 0.0];
        u.bones[RIBBON_BODY * BONES] = Mat4::IDENTITY.to_cols_array_2d();
        u.info[RIBBON_BODY] = [0.0, 1.0, 0.0, 0.0];
        for (i, l) in sleigh::LANTERNS.iter().enumerate() {
            let flicker = 1.0 + 0.05 * (time * 9.0 + i as f32 * 2.0).sin() + 0.04 * (time * 23.0 + i as f32).sin();
            u.lights[i] = rel(s.to_world(*l)).extend(0.16 * flicker).to_array();
        }
        u.lights[2] = rel(s.to_world(panel::GLOW)).extend(0.05).to_array();
        queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));

        let decals = self.needles.update(&self.dash, dt, time);
        self.decal_count = decals.len() as u32;
        queue.write_buffer(&self.decal_vbuf, 0, bytemuck::cast_slice(&decals));

        // Correas: lanza central, tirantes de cada animal y las dos riendas.
        let leather = Material { color: Vec3::new(0.035, 0.016, 0.01), gloss: 0.3, emissive: 0.0 };
        let mut verts: Vec<SkinVertex> = Vec::with_capacity(RIBBON_VERTS);
        let mut ribbon = |points: &[Vec3], width: f32| {
            for w in points.windows(2) {
                let mid = (w[0] + w[1]) * 0.5;
                let side = (w[1] - w[0]).cross(mid).normalize_or_zero() * width * 0.5;
                let n = (-mid).normalize_or_zero();
                let v = |p: Vec3| sdf::vertex(p, n, [0; 4], [255, 0, 0, 0], &leather);
                verts.extend([v(w[0] - side), v(w[0] + side), v(w[1] - side), v(w[1] - side), v(w[0] + side), v(w[1] + side)]);
            }
        };
        let last = row_dist(3) + 0.5;
        let pole: Vec<Vec3> = (0..=28).map(|k| line_at(last * k as f32 / 28.0)).collect();
        ribbon(&std::iter::once(rel(hitch)).chain(pole).collect::<Vec<_>>(), 0.05);
        let sagging = |a: Vec3, b: Vec3, sag: f32, n: usize| -> Vec<Vec3> {
            (0..=n).map(|k| k as f32 / n as f32).map(|t| a.lerp(b, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t)).collect()
        };
        for i in 0..ANIMALS {
            ribbon(&sagging(hitches[i], line_at(row_dist(i / 2) - 1.35), 0.05, 4), 0.03);
        }
        for (i, r) in sleigh::REINS.iter().enumerate() {
            ribbon(&sagging(rel(s.to_world(*r)), collars[i], 0.22, 12), 0.022);
        }
        // La palanca del tablero, que se mueve.
        let o = rel(s.pos);
        for v in panel::lever_mesh(self.needles.lever) {
            let n = q * Vec3::new(v.normal[0] as f32, v.normal[1] as f32, v.normal[2] as f32);
            let mut v = v;
            v.pos = (o + q * Vec3::from_array(v.pos)).to_array();
            v.normal = [n.x as i8, n.y as i8, n.z as i8, 0];
            verts.push(v);
        }
        verts.truncate(RIBBON_VERTS);
        self.ribbon_count = verts.len() as u32;
        queue.write_buffer(&self.ribbon_vbuf, 0, bytemuck::cast_slice(&verts));
    }

    /// Los tres animales de los Reyes, sus riendas y faroles.
    fn update_caravan(&mut self, queue: &wgpu::Queue, cam: DVec3, s: &SleighPose, dt: f32, time: f32, rider: King) {
        let mut u = TeamUniform::zeroed();
        let rel = |p: DVec3| (p - cam).as_vec3();
        let effort = (0.55 + s.pitch * 1.2 + (s.speed - 45.0) / 180.0).clamp(0.3, 1.0);
        let stride = s.air.max((s.speed / 14.0).min(1.0));
        let bend_yaw = (s.yaw_rate / s.speed.max(10.0)).clamp(-0.035, 0.035);
        let bend_pitch = (s.pitch_rate / s.speed.max(10.0)).clamp(-0.03, 0.03);
        let leather = Material { color: Vec3::new(0.10, 0.02, 0.015), gloss: 0.04, emissive: 0.0 };
        let mut verts: Vec<SkinVertex> = Vec::new();
        for (i, place) in rider.places().into_iter().enumerate() {
            let herd = &self.herds[HERDS[i]];
            let ridden = i == rider as usize;
            let seed = i as f32 * 7.31 + 1.7;
            // El que se monta también vaga, pero menos, y solo visto desde fuera: desde sus ojos
            // el animal no se despega de quien mira.
            let inside = ridden && rel(s.to_world(rider.eye())).length() < 0.35;
            let own = if inside { 0.0 } else if ridden { 0.4 * s.air } else { s.air };
            // Los de al lado vuelan a su aire y siguen el giro en curso.
            let d = -place.z;
            let mid = orientation(s.yaw + bend_yaw * d * 0.5, s.pitch + bend_pitch * d * 0.5, 0.0);
            let rot = orientation(s.yaw + bend_yaw * d, s.pitch + bend_pitch * d, s.roll * if ridden { 1.0 } else { 0.7 });
            let drift = wander(i, time) * own;
            // Sube el pecho cuando gana altura y lo baja cuando la pierde.
            let climb = (wander(i, time + 0.5).y - wander(i, time - 0.5).y) * own;
            let side = Vec3::new(place.x, place.y * s.air, 0.0) + drift;
            let origin = rel(s.pos + (mid * Vec3::NEG_Z * d).as_dvec3()) + rot * side;
            let sway = Quat::from_rotation_x(0.22 * climb) * Quat::from_rotation_z(0.04 * own * (time * 0.6 + seed).sin()) * Quat::from_rotation_y(0.05 * own * (time * 0.35 + seed * 2.0).sin());
            let model = Mat4::from_rotation_translation(rot * sway, origin);
            self.phases[i] = (self.phases[i] + dt * (1.55 + 0.45 * effort) * herd.species.rate * (0.25 + 0.75 * stride)).fract();
            let gait = Gait { phase: self.phases[i], effort, stride, time, seed };
            let skin = herd.pose(&gait);
            for (b, m) in skin.iter().enumerate() {
                u.bones[i * BONES + b] = (model * *m).to_cols_array_2d();
            }
            u.info[i] = [0.0, [1.0, 1.0, 1.25][i], seed, 0.16];
            // Desde los ojos de un rey no se ve su propia cabeza.
            let king = self.kings[i].ride(skin[SPINE], &gait, s.pitch, inside);
            for (b, m) in king.iter().enumerate() {
                u.bones[(KING_BODY + i) * BONES + b] = (model * *m).to_cols_array_2d();
            }
            u.info[KING_BODY + i] = [0.0, 1.0, seed, 0.16];
            let flicker = 1.0 + 0.05 * (time * 9.0 + seed).sin() + 0.04 * (time * 23.0 + seed).sin();
            // Al que se monta se le alumbra el cuello; a los demás, el costado que se ve.
            let (lamp, power) = if ridden { (Vec3::new(0.0, rider.eye().y + 0.1, -1.7), 0.35) } else { (LAMPS[i].0 * Vec3::new(-place.x.signum(), 1.0, 1.0), LAMPS[i].1) };
            u.lights[i] = model.transform_point3(lamp).extend(power * flicker).to_array();
            // Riendas: de cada carrillo a las manos del rey, por el costado del cuello.
            const HEAD: usize = 5;
            let cheek = [Vec3::new(0.12, 1.86, -1.72), Vec3::new(0.09, 1.38, -1.12), Vec3::new(0.62, 2.10, -1.72)][i];
            for sx in [1.0, -1.0] {
                let hand = (model * king[1]).transform_point3(HANDS[i] * Vec3::new(sx, 1.0, 1.0));
                let bit = (model * skin[HEAD]).transform_point3(Vec3::new(cheek.x * sx, cheek.y, cheek.z));
                let n = 14;
                let p: Vec<Vec3> = (0..=n).map(|k| k as f32 / n as f32).map(|t| bit.lerp(hand, t) + rot * Vec3::new(sx * 0.75 * t * (1.0 - t), -0.25 * 4.0 * t * (1.0 - t), 0.0)).collect();
                for w in p.windows(2) {
                    let mid = (w[0] + w[1]) * 0.5;
                    let edge = (w[1] - w[0]).cross(mid).normalize_or_zero() * 0.009;
                    let v = |p: Vec3| sdf::vertex(p, (-mid).normalize_or_zero(), [0; 4], [255, 0, 0, 0], &leather);
                    verts.extend([v(w[0] - edge), v(w[0] + edge), v(w[1] - edge), v(w[1] - edge), v(w[0] + edge), v(w[1] + edge)]);
                }
            }
        }
        u.bones[SLEIGH_BODY * BONES] = Mat4::from_rotation_translation(s.rotation(), rel(s.pos)).to_cols_array_2d();
        u.info[SLEIGH_BODY] = [0.0, 1.0, 0.0, 0.0];
        u.bones[RIBBON_BODY * BONES] = Mat4::IDENTITY.to_cols_array_2d();
        u.info[RIBBON_BODY] = [0.0, 1.0, 0.0, 0.0];
        queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));
        self.decal_count = 0;
        self.ribbon_count = verts.len() as u32;
        queue.write_buffer(&self.ribbon_vbuf, 0, bytemuck::cast_slice(&verts));
    }

    fn draw_caravan(&self, pass: &mut wgpu::RenderPass<'_>, rider: King) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.bind, &[]);
        for (i, (vbuf, ibuf, n)) in self.saddles.iter().enumerate() {
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..*n, 0, i as u32..i as u32 + 1);
        }
        // En calidad media solo el que se monta lleva la malla detallada.
        let full = |i: usize| self.detailed_rows > if i == rider as usize { 0 } else { 2 };
        for (i, k) in HERDS.into_iter().enumerate() {
            self.herds[k].draw(pass, &self.herd_pipelines, full(i), i as u32);
            self.kings[i].draw(pass, &self.herd_pipelines, full(i), (KING_BODY + i) as u32);
        }
        pass.set_pipeline(&self.ribbon_pipeline);
        pass.set_vertex_buffer(0, self.ribbon_vbuf.slice(..));
        let first = RIBBON_BODY as u32;
        pass.draw(0..self.ribbon_count, first..first + 1);
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible {
            return;
        }
        if let Some(rider) = self.animal.rider() {
            return self.draw_caravan(pass, rider);
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.bind, &[]);

        pass.set_vertex_buffer(0, self.sleigh_vbuf.slice(..));
        pass.set_index_buffer(self.sleigh_ibuf.slice(..), wgpu::IndexFormat::Uint32);
        let first = SLEIGH_BODY as u32;
        pass.draw_indexed(0..self.sleigh_indices, 0, first..first + 1);

        let herd = &self.herds[self.animal.herds()[0]];
        let full = |i: u32| (i as usize / 2) < self.detailed_rows;
        for i in 0..ANIMALS as u32 {
            herd.draw_harness(pass, full(i), i);
        }
        for i in 0..ANIMALS as u32 {
            herd.draw(pass, &self.herd_pipelines, full(i), i);
        }

        pass.set_pipeline(&self.ribbon_pipeline);
        pass.set_vertex_buffer(0, self.ribbon_vbuf.slice(..));
        let first = RIBBON_BODY as u32;
        pass.draw(0..self.ribbon_count, first..first + 1);

        pass.set_vertex_buffer(0, self.metal_vbuf.slice(..));
        pass.set_index_buffer(self.metal_ibuf.slice(..), wgpu::IndexFormat::Uint32);
        let first = SLEIGH_BODY as u32;
        pass.draw_indexed(0..self.metal_indices, 0, first..first + 1);
    }

    /// Carátulas y agujas; van después de todo lo opaco.
    pub fn draw_panel(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible || self.animal.mounted() {
            return;
        }
        pass.set_pipeline(&self.decal_pipeline);
        pass.set_bind_group(1, &self.bind, &[]);
        pass.set_bind_group(2, &self.decal_bind, &[]);
        pass.set_vertex_buffer(0, self.decal_vbuf.slice(..));
        pass.draw(0..self.decal_count, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_tres_animales_vagan_cada_uno_por_su_lado() {
        let at = |i: usize, t: usize| wander(i, t as f32 * 0.25);
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            let gap: Vec<Vec3> = (0..2400).map(|t| at(a, t) - at(b, t)).collect();
            let (lo, hi) = gap.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), g| (lo.min(*g), hi.max(*g)));
            // Se nota, pero nunca tanto como para tocarse.
            assert!((hi - lo).min_element() > 0.8 && gap.iter().all(|g| g.x.abs() < 1.1 && g.y.abs() < 1.2), "{a}-{b}: {lo} {hi}");
        }
        for i in 0..3 {
            assert!((0..2400).all(|t| (at(i, t + 1) - at(i, t)).length() < 0.25), "va a saltos");
        }
    }

    #[test]
    fn cada_rey_va_al_centro_cuando_se_elige() {
        let mut king = King::Caspar;
        for _ in 0..3 {
            let places = king.places();
            assert_eq!(places[king as usize], Vec3::ZERO);
            assert_eq!(places.iter().filter(|p| p.x < 0.0).count(), 1);
            assert_eq!(places.iter().filter(|p| p.x > 0.0).count(), 1);
            king = king.next();
        }
        assert_eq!(king, King::Caspar);
    }
}
