//! Poblaciones: edificios, calles y luces sacados de OpenStreetMap.
//!
//! Dos niveles: cerca de la cámara, teselas de nivel 14 con toda la
//! geometría; hasta el horizonte cercano, teselas de nivel 13 que solo
//! aportan puntos de luz (farolas, ventanas, guirnaldas).

mod build;
mod elves;
mod life;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{mpsc, Arc, Mutex},
};

use glam::{DVec3, Mat4, Vec3};

use crate::{
    geo::{Projection, TileKey, World, EARTH_RADIUS},
    renderer::{fullscreen, l_uniform, layout, pipeline, shader, PipeSpec, ADDITIVE, HDR_FORMAT},
    team::SleighPose,
    vector, vram,
};
pub(crate) use build::Rng;
use build::{Light, Puff, RoadPath, TownData, TownVertex};

const FAR_ZOOM: u8 = 13;
/// Hasta aquí se ven las luces de las poblaciones.
const FAR_RADIUS: f64 = 17_000.0;
/// Dentro de esta distancia se construye la geometría completa.
const NEAR_RADIUS: f64 = 3_000.0;
const UPLOADS_PER_FRAME: usize = 3;
const MAX_TILES: usize = 260;
/// Una tesela del centro de una gran ciudad pesa como cien del campo.
const MEGABYTES: u64 = 900;
/// Con muy poca memoria no hay edificios completos, solo las luces.
const LEAST_RADIUS: f64 = 0.0;

struct Tile {
    origin: DVec3,
    size: f32,
    min_h: f32,
    max_h: f32,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    mesh: Option<(wgpu::Buffer, wgpu::Buffer, u32)>,
    lights: Option<(wgpu::Buffer, u32)>,
    smoke: Option<(wgpu::Buffer, u32)>,
    elves: Option<(wgpu::Buffer, u32)>,
    buildings: u32,
    roads: Vec<RoadPath>,
    cars: Vec<life::Car>,
    ends: HashMap<(i32, i32), Vec<(u32, bool)>>,
    chimneys: Vec<Vec3>,
    blocked: Vec<u8>,
    roofs: build::Roofs,
    last_used: u64,
    bytes: u64,
}

enum Slot {
    Loading,
    /// No cupo en la tarjeta gráfica, y en qué cuadro se supo.
    Failed(u64),
    Ready(Box<Tile>),
}

pub struct Town {
    proj: Projection,
    tiles: HashMap<TileKey, Slot>,
    jobs: mpsc::Sender<TileKey>,
    done: mpsc::Receiver<Result<Box<TownData>, TileKey>>,
    whereabouts: Arc<Mutex<(f64, f64)>>,
    ready_queue: VecDeque<TownData>,
    loading: usize,
    retries: HashSet<TileKey>,
    frame: u64,
    tile_layout: wgpu::BindGroupLayout,
    mesh_pipeline: wgpu::RenderPipeline,
    light_pipeline: wgpu::RenderPipeline,
    smoke_pipeline: wgpu::RenderPipeline,
    /// En el Polo y en la Luna.
    elves: Option<elves::Elves>,
    pub budget: vram::Budget,
    /// Alcance actual de los edificios completos.
    near: f64,
    draw: Vec<TileKey>,
    /// Teselas completas cercanas, se vean o no: ahí sigue la vida.
    active: Vec<TileKey>,
    pub life: life::Life,
    pub visible: bool,
}

impl Town {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene_layout: &wgpu::BindGroupLayout, proj: Projection) -> Self {
        let (jobs, job_rx) = mpsc::channel::<TileKey>();
        let (done_tx, done) = mpsc::channel();
        let whereabouts = Arc::new(Mutex::new((0.0, 0.0)));
        let job_rx = Arc::new(Mutex::new(job_rx));
        for _ in 0..4 {
            let (job_rx, done_tx, whereabouts) = (job_rx.clone(), done_tx.clone(), whereabouts.clone());
            std::thread::spawn(move || loop {
                let Ok(key) = job_rx.lock().unwrap().recv() else { break };
                let (cx, cz) = *whereabouts.lock().unwrap();
                let (x0, z0, size) = proj.tile_bounds(key);
                let reach = size + if key.z == FAR_ZOOM { FAR_RADIUS + 2000.0 } else { NEAR_RADIUS + 3500.0 };
                if (x0 + size * 0.5 - cx).hypot(z0 + size * 0.5 - cz) > reach {
                    if done_tx.send(Err(key)).is_err() {
                        break;
                    }
                    continue;
                }
                // Sin mapa (sin red ni caché) la tesela queda vacía.
                let bytes = if proj.world == World::Earth { vector::fetch(key).map_err(|e| crate::offline_notice(&format!("mapa {key:?}: {e:#}"))).unwrap_or_default() } else { Vec::new() };
                if done_tx.send(Ok(Box::new(build::build(key, &proj, &bytes)))).is_err() {
                    break;
                }
            });
        }

        let tile_layout = layout(device, "población", &[l_uniform(0)]);
        let layouts = [scene_layout, &tile_layout];
        let m_mesh = shader(device, "town", include_str!("../shaders/town.wgsl"), true);
        let m_light = shader(device, "lights", include_str!("../shaders/lights.wgsl"), true);
        let m_smoke = shader(device, "smoke", include_str!("../shaders/smoke.wgsl"), true);

        let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float32x2, 3 => Unorm8x4, 4 => Uint8x4];
        let mesh_pipeline = pipeline(device, PipeSpec {
            depth: Some((true, wgpu::CompareFunction::Greater)),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<TownVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &mesh_attrs,
            })],
            ..fullscreen("town", &layouts, &m_mesh, HDR_FORMAT)
        });
        let light_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4, 2 => Uint8x4];
        let light_pipeline = pipeline(device, PipeSpec {
            depth: Some((false, wgpu::CompareFunction::Greater)),
            blend: Some(ADDITIVE),
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Light>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &light_attrs,
            })],
            ..fullscreen("lights", &layouts, &m_light, HDR_FORMAT)
        });
        let smoke_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
        let smoke_pipeline = pipeline(device, PipeSpec {
            depth: Some((false, wgpu::CompareFunction::Greater)),
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Puff>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &smoke_attrs,
            })],
            ..fullscreen("smoke", &layouts, &m_smoke, HDR_FORMAT)
        });

        let life = life::Life::new(device, scene_layout, &tile_layout);
        let elves = (proj.world != World::Earth).then(|| elves::Elves::new(device, queue, scene_layout, &tile_layout).map_err(|e| log::warn!("elfos: {e:#}")).ok()).flatten();
        Self {
            life,
            elves,
            active: Vec::new(),
            proj,
            tiles: HashMap::new(),
            jobs,
            done,
            whereabouts,
            ready_queue: VecDeque::new(),
            loading: 0,
            retries: HashSet::new(),
            frame: 0,
            tile_layout,
            mesh_pipeline,
            light_pipeline,
            smoke_pipeline,
            budget: vram::Budget::new(MEGABYTES),
            near: NEAR_RADIUS,
            draw: Vec::new(),
            visible: true,
        }
    }

    pub fn loading(&self) -> usize {
        self.loading
    }

    fn loaded(&mut self, key: TileKey) {
        if !self.retries.remove(&key) {
            self.loading -= 1;
        }
    }

    fn request(&mut self, key: TileKey) {
        let wanted = match self.tiles.get(&key) {
            None => true,
            Some(Slot::Failed(at)) => self.frame - at > vram::RETRY,
            _ => false,
        };
        if wanted {
            // Los reintentos no cuentan: nadie debe quedarse esperándolos.
            if self.tiles.insert(key, Slot::Loading).is_some() {
                self.retries.insert(key);
            } else {
                self.loading += 1;
            }
            let _ = self.jobs.send(key);
        }
    }

    /// Lista para dibujarse; de paso la marca como usada.
    fn touch(&mut self, key: TileKey) -> bool {
        let frame = self.frame;
        match self.tiles.get_mut(&key) {
            Some(Slot::Ready(t)) => {
                t.last_used = frame;
                true
            }
            _ => false,
        }
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, d: TownData) {
        let key = d.key;
        let made = self.budget.room(device).then(|| vram::guarded(device, || self.make(device, queue, d))).flatten();
        let slot = match made {
            Some(tile) => {
                self.budget.used += tile.bytes;
                Slot::Ready(Box::new(tile))
            }
            None => {
                self.budget.tighten();
                Slot::Failed(self.frame)
            }
        };
        if matches!(self.tiles.insert(key, slot), Some(Slot::Loading)) {
            self.loaded(key);
        }
    }

    fn make(&self, device: &wgpu::Device, queue: &wgpu::Queue, d: TownData) -> Tile {
        let bytes = std::mem::size_of_val(&d.verts[..]) + std::mem::size_of_val(&d.indices[..]) + std::mem::size_of_val(&d.lights[..]) + std::mem::size_of_val(&d.smoke[..]) + std::mem::size_of_val(&d.elves[..]);
        let buf = |label, contents: &[u8], usage| vram::buffer(device, queue, label, contents, usage);
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("población"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("población"),
            layout: &self.tile_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        Tile {
            origin: d.origin,
            size: d.size,
            min_h: d.min_h,
            max_h: d.max_h,
            ubuf,
            bind,
            mesh: (!d.indices.is_empty()).then(|| {
                (
                    buf("población", bytemuck::cast_slice(&d.verts), wgpu::BufferUsages::VERTEX),
                    buf("población", bytemuck::cast_slice(&d.indices), wgpu::BufferUsages::INDEX),
                    d.indices.len() as u32,
                )
            }),
            lights: (!d.lights.is_empty()).then(|| (buf("luces", bytemuck::cast_slice(&d.lights), wgpu::BufferUsages::VERTEX), d.lights.len() as u32)),
            smoke: (!d.smoke.is_empty()).then(|| (buf("humo", bytemuck::cast_slice(&d.smoke), wgpu::BufferUsages::VERTEX), d.smoke.len() as u32)),
            elves: (!d.elves.is_empty()).then(|| (buf("elfos", bytemuck::cast_slice(&d.elves), wgpu::BufferUsages::VERTEX), d.elves.len() as u32)),
            buildings: d.buildings,
            cars: life::spawn_cars(&d.roads, d.key.x.wrapping_mul(31) ^ d.key.y),
            ends: life::ends(&d.roads),
            roads: d.roads,
            chimneys: d.chimneys,
            blocked: d.blocked,
            roofs: d.roofs,
            last_used: self.frame,
            bytes: bytes as u64,
        }
    }

    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, cam: DVec3, view_proj: Mat4) {
        self.frame += 1;
        *self.whereabouts.lock().unwrap() = (cam.x, cam.z);
        let arrived: Vec<_> = self.done.try_iter().collect();
        for r in arrived {
            match r {
                Ok(d) => self.ready_queue.push_back(*d),
                Err(key) => {
                    self.tiles.remove(&key);
                    self.loaded(key);
                }
            }
        }
        for _ in 0..UPLOADS_PER_FRAME {
            let Some(d) = self.ready_queue.pop_front() else { break };
            self.upload(device, queue, d);
        }

        self.draw.clear();
        self.active.clear();
        let (_, _, size) = self.proj.tile_bounds(TileKey { z: FAR_ZOOM, x: 0, y: 0 });
        let reach = (FAR_RADIUS / size).ceil() as i64;
        let center = self.proj.tile_at(FAR_ZOOM, cam.x, cam.z);
        let n = 1i64 << FAR_ZOOM;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y) = (center.x as i64 + dx, center.y as i64 + dy);
                if x < 0 || y < 0 || x >= n || y >= n {
                    continue;
                }
                let key = TileKey { z: FAR_ZOOM, x: x as u32, y: y as u32 };
                let (x0, z0, size) = self.proj.tile_bounds(key);
                let (ddx, ddz) = ((x0 - cam.x).max(cam.x - (x0 + size)).max(0.0), (z0 - cam.z).max(cam.z - (z0 + size)).max(0.0));
                let dist = ddx.hypot(ddz);
                if dist > FAR_RADIUS {
                    continue;
                }
                self.request(key);
                let far_ready = self.touch(key);
                if dist < self.near {
                    let children = key.children();
                    for c in children {
                        self.request(c);
                    }
                    let ready: Vec<bool> = children.iter().map(|c| self.touch(*c)).collect();
                    if ready.iter().all(|r| *r) {
                        self.draw.extend(children);
                        self.active.extend(children);
                        continue;
                    }
                }
                if far_ready {
                    self.draw.push(key);
                }
            }
        }

        let r = |i: usize| view_proj.row(i);
        let planes = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1)];
        let tiles = &self.tiles;
        self.draw.retain(|key| {
            let Some(Slot::Ready(t)) = tiles.get(key) else { return false };
            if t.mesh.is_none() && t.lights.is_none() {
                return false;
            }
            let off = (t.origin - cam).as_vec3();
            let half = t.size * 0.5;
            let far = Vec3::new(off.x.abs() + half, 0.0, off.z.abs() + half).length();
            let drop = far * far / (2.0 * EARTH_RADIUS as f32);
            let mid = Vec3::new(off.x, off.y + (t.min_h + t.max_h) * 0.5 - drop * 0.5, off.z);
            let rad = Vec3::new(half, (t.max_h - t.min_h) * 0.5 + drop * 0.5 + 60.0, half).length();
            if !planes.iter().all(|p| p.truncate().dot(mid) + p.w > -rad * p.truncate().length()) {
                return false;
            }
            queue.write_buffer(&t.ubuf, 0, bytemuck::cast_slice(&[off.x, off.y, off.z, t.size, 0.0, key.z as f32, 0.0, 0.0]));
            true
        });

        if self.tiles.len() > MAX_TILES {
            let frame = self.frame;
            self.tiles.retain(|_, s| !matches!(s, Slot::Ready(t) if frame - t.last_used > 600));
        }

        if self.budget.over() {
            let frame = self.frame;
            let idle = self.tiles.iter().filter_map(|(k, s)| match s {
                Slot::Ready(t) if t.last_used + 1 < frame => Some((*k, t.last_used, t.bytes)),
                _ => None,
            });
            for key in self.budget.excess(idle.collect()) {
                self.tiles.remove(&key);
            }
        }
        // Todo lo cargado está a la vista y aun así no cabe: ver menos lejos.
        self.near = (self.near + self.budget.lean()).clamp(LEAST_RADIUS, NEAR_RADIUS);
        self.budget.used = self.tiles.values().map(|s| if let Slot::Ready(t) = s { t.bytes } else { 0 }).sum();
    }

    /// Mueve coches y regalos. `sleigh` es `None` si no hay trineo a la vista.
    pub fn animate(&mut self, queue: &wgpu::Queue, cam: DVec3, sleigh: Option<&SleighPose>, dt: f32, time: f32) {
        self.life.update(&mut self.tiles, &self.active, queue, cam, sleigh, dt, time);
    }

    /// ¿Hay un edificio en (x, z)? `None` si esa zona no está cargada al detalle.
    pub fn built(&self, x: f64, z: f64) -> Option<bool> {
        self.roof(x, z).map(|h| h > 0.0)
    }

    /// Altura de lo construido en (x, z) sobre el suelo, en metros.
    pub fn roof(&self, x: f64, z: f64) -> Option<f32> {
        let Some(Slot::Ready(t)) = self.tiles.get(&self.proj.tile_at(crate::vector::MAX_ZOOM, x, z)) else { return None };
        let cell = |v: f64| (((v / t.size as f64 + 0.5) * build::BLOCK as f64) as isize).clamp(0, build::BLOCK as isize - 1) as usize;
        Some(t.blocked[cell(z - t.origin.z) * build::BLOCK + cell(x - t.origin.x)] as f32 * 2.0)
    }

    /// Altitud del tejado que cubre (x, z), si hay un edificio ahí.
    pub fn rooftop(&self, x: f64, z: f64) -> Option<f32> {
        let Some(Slot::Ready(t)) = self.tiles.get(&self.proj.tile_at(crate::vector::MAX_ZOOM, x, z)) else { return None };
        t.roofs.at((x - t.origin.x) as f32, (z - t.origin.z) as f32)
    }

    /// Chimenea sin regalo más cercana por debajo de `pos`, para el piloto.
    pub fn nearest_chimney(&self, pos: DVec3) -> Option<DVec3> {
        let mut best: Option<(f64, DVec3)> = None;
        for key in &self.active {
            let Some(Slot::Ready(tile)) = self.tiles.get(key) else { continue };
            for (i, c) in tile.chimneys.iter().enumerate() {
                let world = tile.origin + c.as_dvec3();
                let d = (world.x - pos.x).hypot(world.z - pos.z);
                if (90.0..if self.proj.world == World::Moon { 6000.0 } else { 2500.0 }).contains(&d) && world.y < pos.y - 20.0 && best.is_none_or(|b| d < b.0) && self.life.pending(*key, i as u32) {
                    best = Some((d, world));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn ready_tiles(&self) -> impl Iterator<Item = &Tile> {
        self.draw.iter().filter_map(|k| match self.tiles.get(k) {
            Some(Slot::Ready(t)) => Some(&**t),
            _ => None,
        })
    }

    /// Edificios y calles: van con la geometría opaca de la escena.
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible {
            return;
        }
        pass.set_pipeline(&self.mesh_pipeline);
        for t in self.ready_tiles() {
            let Some((vbuf, ibuf, count)) = &t.mesh else { continue };
            pass.set_bind_group(1, &t.bind, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..*count, 0, 0..1);
        }
        self.life.draw_props(pass);
        if let Some(e) = &self.elves {
            e.draw(pass, self.elf_tiles());
        }
    }

    fn elf_tiles(&self) -> impl Iterator<Item = (&wgpu::BindGroup, &wgpu::Buffer, u32)> {
        self.ready_tiles().filter_map(|t| t.elves.as_ref().map(|(buf, count)| (&t.bind, buf, *count)))
    }

    /// Humo y puntos de luz: al final, mezclados sobre lo opaco.
    pub fn draw_effects(&self, pass: &mut wgpu::RenderPass<'_>) {
        if !self.visible {
            return;
        }
        if let Some(e) = &self.elves {
            e.draw_soft(pass, self.elf_tiles());
        }
        pass.set_pipeline(&self.smoke_pipeline);
        for t in self.ready_tiles() {
            let Some((buf, count)) = &t.smoke else { continue };
            pass.set_bind_group(1, &t.bind, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..4, 0..*count);
        }
        pass.set_pipeline(&self.light_pipeline);
        for t in self.ready_tiles() {
            let Some((buf, count)) = &t.lights else { continue };
            pass.set_bind_group(1, &t.bind, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..4, 0..*count);
        }
        self.life.draw_effects(pass, &self.light_pipeline);
    }

    /// (teselas dibujadas, edificios con geometría, luces) del último cuadro.
    pub fn stats(&self) -> (usize, u32, u32) {
        self.ready_tiles().fold((0, 0, 0), |(n, b, l), t| (n + 1, b + if t.mesh.is_some() { t.buildings } else { 0 }, l + t.lights.as_ref().map_or(0, |x| x.1)))
    }
}
