//! El tiro: ocho renos (o caballos) enganchados de dos en dos, el trineo y sus correas.

mod horse;
pub mod panel;
mod reindeer;
mod sdf;
pub mod sleigh;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Quat, Vec3};
use wgpu::util::DeviceExt;

use crate::renderer::{fullscreen, l_tex, l_uniform, layout, pipeline, shader, PipeSpec, HDR_FORMAT};
use reindeer::Gait;
use sdf::{Material, SkinVertex};

const ANIMALS: usize = 8;
/// Huesos por cuerpo: los del caballo, que tiene dos más que el reno en la cola.
const BONES: usize = 27;
const BODIES: usize = 10;
const SLEIGH_BODY: usize = 8;
const RIBBON_BODY: usize = 9;
/// Capas de pelo por fila, de la más cercana al trineo a la más lejana.
const FUR_LAYERS: [f32; 4] = [12.0, 9.0, 7.0, 5.0];
const RIBBON_VERTS: usize = 6144;

/// Quién tira del trineo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Animal {
    Reindeer,
    Horse,
}

impl Animal {
    /// Distancia del enganche a la primera fila y de una fila a la siguiente (m).
    fn rows(self) -> (f32, f32) {
        match self {
            Animal::Reindeer => (2.35, 2.75),
            Animal::Horse => (2.60, 3.10),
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
    flow: [f32; 4],
}

pub struct Team {
    model: reindeer::Model,
    pub animal: Animal,
    /// Esperar a la malla detallada en vez de mostrar antes la mínima (captura).
    pub patient: bool,
    herd: horse::Herd,
    horse_pipelines: [wgpu::RenderPipeline; 2],
    /// Filas de caballos con la malla detallada.
    detailed_rows: usize,
    device: wgpu::Device,
    pipeline: wgpu::RenderPipeline,
    ribbon_pipeline: wgpu::RenderPipeline,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    reindeer_vbuf: wgpu::Buffer,
    reindeer_ibuf: wgpu::Buffer,
    reindeer_indices: u32,
    reindeer_furred: u32,
    reindeer_coarse: std::ops::Range<u32>,
    fine_fur: bool,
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
    layers: [u32; ANIMALS],
    pub visible: bool,
}

fn seeded(i: usize, salt: f32) -> f32 {
    ((i as f32 * 12.9898 + salt * 78.233).sin() * 43_758.547).fract().abs()
}

impl Team {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene_layout: &wgpu::BindGroupLayout) -> Self {
        let t0 = std::time::Instant::now();
        let model = reindeer::build();
        let (sleigh_verts, sleigh_idx) = sleigh::build();
        let (metal_verts, metal_idx) = panel::build();
        log::info!(
            "modelos generados en {:.0} ms: reno {} triángulos, trineo {}",
            t0.elapsed().as_secs_f32() * 1000.0,
            model.coarse / 3,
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

        let herd = horse::Herd::new(device);
        let horse_module = shader(device, "caballo", concat!(include_str!("../shaders/team_common.wgsl"), include_str!("../shaders/horse.wgsl")), true);
        let horse_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Uint8x4, 3 => Unorm8x4, 4 => Unorm16x2];
        let horse_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<horse::Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &horse_attrs,
        })];
        let horse_layouts = [scene_layout, &team_layout, &herd.layout];
        let horse_pipelines = [("fs_body", Some(wgpu::Face::Back)), ("fs_hair", None)].map(|(fs, cull)| {
            pipeline(device, PipeSpec { fs, depth: Some((true, wgpu::CompareFunction::Greater)), buffers: &horse_buffers, cull, ..fullscreen("caballo", &horse_layouts, &horse_module, HDR_FORMAT) })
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
        Self {
            animal: Animal::Reindeer,
            patient: false,
            herd,
            horse_pipelines,
            detailed_rows: 4,
            device: device.clone(),
            pipeline: pipeline_main,
            ribbon_pipeline,
            ubuf,
            bind,
            reindeer_vbuf: buf("reno", bytemuck::cast_slice(&model.verts), wgpu::BufferUsages::VERTEX),
            reindeer_ibuf: buf("reno", bytemuck::cast_slice(&model.indices), wgpu::BufferUsages::INDEX),
            reindeer_indices: model.coarse,
            reindeer_furred: model.furred,
            reindeer_coarse: model.coarse..model.indices.len() as u32,
            fine_fur: false,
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
            layers: [0; ANIMALS],
            model,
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
    /// `fur_quality` escala el número de capas de pelo (1 = tiempo real).
    pub fn update(&mut self, queue: &wgpu::Queue, cam: DVec3, s: &SleighPose, dt: f32, time: f32, fur_quality: f32) {
        self.fine_fur = fur_quality >= 1.5;
        // En la calidad más baja, todos los caballos con la malla mínima; en las
        // intermedias, solo las filas del fondo.
        self.detailed_rows = if fur_quality < 0.55 { 0 } else if fur_quality < 0.95 { 2 } else { 4 };
        if self.animal == Animal::Horse && !self.herd.prepare(&self.device, queue, self.detailed_rows > 0, self.patient) {
            self.animal = Animal::Reindeer;
        }
        let horses = self.animal == Animal::Horse;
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
            let origin = rel(center) + rot * (Vec3::new(side * if horses { 0.80 } else { 0.74 }, -0.30 + 0.10 * row as f32, 0.0) + drift);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(scale), rot * own, origin);

            self.phases[i] = (self.phases[i] + dt * (1.55 + 0.45 * effort) * (0.25 + 0.75 * stride) * (0.985 + 0.03 * seeded(i, 3.0))).fract();
            let gait = Gait { phase: self.phases[i], effort, stride, time, seed };
            let skin = if horses {
                self.herd.pose(&gait)
            } else {
                let mut all = [Mat4::IDENTITY; BONES];
                all[..reindeer::BONES].copy_from_slice(&self.model.pose(&gait));
                all
            };
            let (hitch, collar) = if horses { (horse::HITCH, horse::COLLAR_TOP) } else { (reindeer::HITCH, reindeer::COLLAR_TOP) };
            for (b, m) in skin.iter().enumerate() {
                u.bones[i * BONES + b] = (model * *m).to_cols_array_2d();
            }
            hitches[i] = (model * skin[hitch.0]).transform_point3(hitch.1);
            collars[i] = (model * skin[collar.0]).transform_point3(collar.1);
            self.layers[i] = ((FUR_LAYERS[row] * fur_quality).round() as u32).clamp(2, 31);
            u.info[i] = [self.layers[i] as f32, 0.85 + 0.3 * seeded(i, 4.0), seed, 0.0];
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
        // El pelo se acuesta hacia atrás por el viento de la marcha y cae por su peso.
        u.flow = (q * Vec3::new(0.0, -0.55, 0.65)).normalize().extend(0.0).to_array();
        queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));

        let decals = self.needles.update(&self.dash, dt, time);
        self.decal_count = decals.len() as u32;
        queue.write_buffer(&self.decal_vbuf, 0, bytemuck::cast_slice(&decals));

        // Correas: lanza central, tirantes de cada animal y las dos riendas.
        let leather = Material { color: Vec3::new(0.035, 0.016, 0.01), gloss: 0.3, emissive: 0.0, fur: 0.0 };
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

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.bind, &[]);

        pass.set_vertex_buffer(0, self.sleigh_vbuf.slice(..));
        pass.set_index_buffer(self.sleigh_ibuf.slice(..), wgpu::IndexFormat::Uint32);
        let first = (SLEIGH_BODY * 32) as u32;
        pass.draw_indexed(0..self.sleigh_indices, 0, first..first + 1);

        let horses = self.animal == Animal::Horse;
        if horses {
            let full = |i: u32| (i as usize / 2) < self.detailed_rows;
            for i in 0..ANIMALS as u32 {
                self.herd.draw_harness(pass, full(i), i * 32);
            }
            for i in 0..ANIMALS as u32 {
                self.herd.draw(pass, &self.horse_pipelines, full(i), i);
            }
        } else {
            pass.set_vertex_buffer(0, self.reindeer_vbuf.slice(..));
            pass.set_index_buffer(self.reindeer_ibuf.slice(..), wgpu::IndexFormat::Uint32);
        }
        for i in 0..if horses { 0 } else { ANIMALS as u32 } {
            // Capa base completa (cuerpo, astas, arnés) y luego las capas de pelo.
            pass.draw_indexed(0..self.reindeer_indices, 0, i * 32..i * 32 + 1);
            let fur = if self.fine_fur { 0..self.reindeer_furred } else { self.reindeer_coarse.clone() };
            pass.draw_indexed(fur, 0, i * 32 + 1..i * 32 + 1 + self.layers[i as usize]);
        }

        pass.set_pipeline(&self.ribbon_pipeline);
        pass.set_vertex_buffer(0, self.ribbon_vbuf.slice(..));
        let first = (RIBBON_BODY * 32) as u32;
        pass.draw(0..self.ribbon_count, first..first + 1);

        pass.set_vertex_buffer(0, self.metal_vbuf.slice(..));
        pass.set_index_buffer(self.metal_ibuf.slice(..), wgpu::IndexFormat::Uint32);
        let first = (SLEIGH_BODY * 32) as u32;
        pass.draw_indexed(0..self.metal_indices, 0, first..first + 1);
    }

    /// Carátulas y agujas; van después de todo lo opaco.
    pub fn draw_panel(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible {
            return;
        }
        pass.set_pipeline(&self.decal_pipeline);
        pass.set_bind_group(1, &self.bind, &[]);
        pass.set_bind_group(2, &self.decal_bind, &[]);
        pass.set_vertex_buffer(0, self.decal_vbuf.slice(..));
        pass.draw(0..self.decal_count, 0..1);
    }
}
