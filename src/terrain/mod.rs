//! Terreno por teselas con niveles de detalle (quadtree sobre Web Mercator).
//!
//! Los hilos de trabajo descargan y construyen teselas; el hilo principal las
//! sube a la GPU y decide cada cuadro cuáles dibujar. Una tesela solo se
//! sustituye por sus cuatro hijas cuando todas están listas, así nunca hay huecos.

pub mod build;
mod fetch;

pub use fetch::cache_dir;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{mpsc, Arc, Mutex},
};

use glam::{DVec3, Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::{
    geo::{Projection, TileKey, World},
    renderer::{bind, fullscreen, l_samp, l_tex, l_uniform, layout, pipeline, shader, tex_view, texture, upload, PipeSpec, TexSpec, HDR_FORMAT},
    vram,
};
use build::{TileData, TreeCell, MAX_ZOOM, TEX};

const ROOT_ZOOM: u8 = 7;
/// Una tesela se subdivide cuando la cámara está a menos de SPLIT lados de ella.
const SPLIT: f64 = 1.5;
const VIEW_RADIUS: f64 = 320_000.0;
/// Distancia hasta la que se dibujan árboles individuales, y hasta la que
/// usan la malla detallada.
const TREE_RANGE: f32 = 2400.0;
const TREE_NEAR: f32 = 320.0;
const MAX_TILES: usize = 420;
const MEGABYTES: u64 = 260;
const UPLOADS_PER_FRAME: usize = 6;

struct Tile {
    origin: DVec3,
    size: f32,
    heights: Vec<f32>,
    /// 1 donde hay bosque o agua.
    cover: Vec<u8>,
    min_h: f32,
    max_h: f32,
    vbuf: wgpu::Buffer,
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    trees: Option<wgpu::Buffer>,
    cells: Vec<TreeCell>,
    last_used: u64,
    bytes: u64,
}

enum Slot {
    Loading,
    /// No cupo en la tarjeta gráfica, y en qué cuadro se supo.
    Failed(u64),
    Ready(Box<Tile>),
}

struct TreeDraw {
    key: TileKey,
    first: u32,
    count: u32,
    near: bool,
}

struct MeshRange {
    first_index: u32,
    index_count: u32,
    base_vertex: i32,
}

pub struct Terrain {
    proj: Projection,
    tiles: HashMap<TileKey, Slot>,
    jobs: mpsc::Sender<TileKey>,
    done: mpsc::Receiver<Result<Box<TileData>, TileKey>>,
    /// Por dónde anda la cámara, para no construir lo que ya quedó atrás.
    whereabouts: Arc<Mutex<(f64, f64)>>,
    ready_queue: VecDeque<TileData>,
    loading: usize,
    retries: HashSet<TileKey>,
    frame: u64,
    tile_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    index_buf: wgpu::Buffer,
    index_count: u32,
    terrain_pipeline: wgpu::RenderPipeline,
    tree_pipeline: wgpu::RenderPipeline,
    tree_vbuf: wgpu::Buffer,
    tree_ibuf: wgpu::Buffer,
    tree_near: MeshRange,
    tree_far: MeshRange,
    pub budget: vram::Budget,
    /// Le faltó memoria: que la ciudad ceda.
    pub starved: bool,
    draw_tiles: Vec<TileKey>,
    draw_trees: Vec<TreeDraw>,
}

/// Malla de revolución de un árbol. Cada vértice lleva el perfil (altura,
/// radio) de conífera y de frondosa; el shader elige según la especie.
fn tree_mesh(conifer: &[(f32, f32)], deciduous: &[(f32, f32)], segments: usize, verts: &mut Vec<[f32; 6]>, idx: &mut Vec<u16>) -> MeshRange {
    let base = verts.len();
    let first_index = idx.len();
    for (c, d) in conifer.iter().zip(deciduous) {
        for s in 0..segments {
            let a = s as f32 / segments as f32 * std::f32::consts::TAU;
            verts.push([c.0, c.1, d.0, d.1, a.cos(), a.sin()]);
        }
    }
    for k in 0..conifer.len() - 1 {
        for s in 0..segments {
            let at = |kk: usize, ss: usize| (kk * segments + ss % segments) as u16;
            idx.extend([at(k, s), at(k + 1, s), at(k, s + 1), at(k, s + 1), at(k + 1, s), at(k + 1, s + 1)]);
        }
    }
    MeshRange { first_index: first_index as u32, index_count: (idx.len() - first_index) as u32, base_vertex: base as i32 }
}

impl Terrain {
    pub fn new(device: &wgpu::Device, scene_layout: &wgpu::BindGroupLayout, proj: Projection) -> Self {

        // Hilos de trabajo: comparten la cola de pedidos.
        let (jobs, job_rx) = mpsc::channel::<TileKey>();
        let (done_tx, done) = mpsc::channel();
        let whereabouts = Arc::new(Mutex::new((0.0, 0.0)));
        let job_rx = Arc::new(Mutex::new(job_rx));
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2)).clamp(2, 8);
        for _ in 0..workers {
            let (job_rx, done_tx, whereabouts) = (job_rx.clone(), done_tx.clone(), whereabouts.clone());
            std::thread::spawn(move || loop {
                let Ok(key) = job_rx.lock().unwrap().recv() else { break };
                let (cx, cz) = *whereabouts.lock().unwrap();
                let (x0, z0, size) = proj.tile_bounds(key);
                if key.z > ROOT_ZOOM && (x0 + size * 0.5 - cx).hypot(z0 + size * 0.5 - cz) > size * 6.0 {
                    if done_tx.send(Err(key)).is_err() {
                        break;
                    }
                    continue;
                }
                if proj.world != World::Earth {
                    if done_tx.send(Ok(Box::new(build::build(key, &proj, None, None)))).is_err() {
                        break;
                    }
                    continue;
                }
                let png = fetch::terrarium(key).map_err(|e| crate::offline_notice(&format!("relieve {key:?}: {e:#}"))).ok();
                // Cobertura real del suelo (bosques, zonas urbanas) desde el mapa vectorial.
                let map = (key.z >= build::MAP_MIN_ZOOM).then(|| crate::vector::fetch(key).map_err(|e| crate::offline_notice(&format!("mapa {key:?}: {e:#}"))).ok()).flatten();
                if done_tx.send(Ok(Box::new(build::build(key, &proj, png.as_deref(), map.as_deref())))).is_err() {
                    break;
                }
            });
        }

        let tile_layout = layout(device, "tesela", &[l_uniform(0), l_tex(1, wgpu::TextureViewDimension::D2, false), l_samp(2)]);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let indices = build::indices();
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terreno índices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let m_terrain = shader(device, "terrain", include_str!("../shaders/terrain.wgsl"), true);
        let m_trees = shader(device, "trees", include_str!("../shaders/trees.wgsl"), true);
        let depth = Some((true, wgpu::CompareFunction::Greater));
        let terrain_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2];
        let terrain_pipeline = pipeline(device, PipeSpec {
            depth,
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 20, step_mode: wgpu::VertexStepMode::Vertex, attributes: &terrain_attrs })],
            cull: Some(wgpu::Face::Back),
            ..fullscreen("terrain", &[scene_layout, &tile_layout], &m_terrain, HDR_FORMAT)
        });
        let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2];
        let inst_attrs = wgpu::vertex_attr_array![2 => Float32x3, 3 => Uint32];
        let tree_pipeline = pipeline(device, PipeSpec {
            depth,
            buffers: &[
                Some(wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex, attributes: &mesh_attrs }),
                Some(wgpu::VertexBufferLayout { array_stride: 16, step_mode: wgpu::VertexStepMode::Instance, attributes: &inst_attrs }),
            ],
            ..fullscreen("trees", &[scene_layout, &tile_layout], &m_trees, HDR_FORMAT)
        });

        // Perfiles (altura, radio) relativos a la altura del árbol.
        let (mut tv, mut ti) = (Vec::new(), Vec::new());
        let tree_near = tree_mesh(
            &[(0.0, 0.035), (0.1, 0.035), (0.1, 0.42), (0.36, 0.2), (0.36, 0.33), (0.6, 0.13), (0.6, 0.23), (0.84, 0.07), (1.0, 0.0)],
            &[(0.0, 0.03), (0.16, 0.03), (0.16, 0.2), (0.3, 0.38), (0.5, 0.46), (0.7, 0.42), (0.86, 0.3), (0.96, 0.14), (1.0, 0.0)],
            8, &mut tv, &mut ti,
        );
        let tree_far = tree_mesh(
            &[(0.08, 0.4), (0.5, 0.2), (1.0, 0.0)],
            &[(0.16, 0.24), (0.55, 0.46), (1.0, 0.08)],
            4, &mut tv, &mut ti,
        );
        let tree_vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("árbol"),
            contents: bytemuck::cast_slice(&tv),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let tree_ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("árbol índices"),
            contents: bytemuck::cast_slice(&ti),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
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
            sampler,
            index_buf,
            index_count: indices.len() as u32,
            terrain_pipeline,
            tree_pipeline,
            tree_vbuf,
            tree_ibuf,
            tree_near,
            tree_far,
            budget: vram::Budget::new(MEGABYTES),
            starved: false,
            draw_tiles: Vec::new(),
            draw_trees: Vec::new(),
        }
    }

    /// Teselas pedidas que aún no están en la GPU.
    pub fn loading(&self) -> usize {
        self.loading
    }

    /// Elevación del terreno (m) con el mejor dato cargado; `None` si la zona aún no llegó.
    pub fn height_at(&self, x: f64, z: f64) -> Option<f32> {
        for zoom in (ROOT_ZOOM..=MAX_ZOOM).rev() {
            if let Some(Slot::Ready(t)) = self.tiles.get(&self.proj.tile_at(zoom, x, z)) {
                let px = ((x - t.origin.x) / t.size as f64 + 0.5) * TEX as f64 - 0.5;
                let pz = ((z - t.origin.z) / t.size as f64 + 0.5) * TEX as f64 - 0.5;
                let (px, pz) = (px.clamp(0.0, TEX as f64 - 1.0), pz.clamp(0.0, TEX as f64 - 1.0));
                let (x0, z0) = (px.floor() as usize, pz.floor() as usize);
                let (x1, z1) = ((x0 + 1).min(TEX - 1), (z0 + 1).min(TEX - 1));
                let (fx, fz) = ((px - x0 as f64) as f32, (pz - z0 as f64) as f32);
                let h = |xx: usize, zz: usize| t.heights[zz * TEX + xx];
                let a = h(x0, z0) + (h(x1, z0) - h(x0, z0)) * fx;
                let b = h(x0, z1) + (h(x1, z1) - h(x0, z1)) * fx;
                return Some(a + (b - a) * fz);
            }
        }
        None
    }

    /// ¿Hay bosque o agua en (x, z)? `None` si la zona aún no llegó.
    pub fn covered(&self, x: f64, z: f64) -> Option<bool> {
        for zoom in (ROOT_ZOOM..=MAX_ZOOM).rev() {
            if let Some(Slot::Ready(t)) = self.tiles.get(&self.proj.tile_at(zoom, x, z)) {
                let px = |v: f64| (((v / t.size as f64 + 0.5) * TEX as f64) as isize).clamp(0, TEX as isize - 1) as usize;
                return Some(t.cover[px(z - t.origin.z) * TEX + px(x - t.origin.x)] != 0);
            }
        }
        None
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

    fn ready(&self, key: TileKey) -> bool {
        matches!(self.tiles.get(&key), Some(Slot::Ready(_)))
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, d: TileData) {
        let key = d.key;
        let made = self.budget.room(device).then(|| vram::guarded(device, || self.make(device, queue, d))).flatten();
        let slot = match made {
            Some(tile) => {
                self.budget.used += tile.bytes;
                Slot::Ready(Box::new(tile))
            }
            None => {
                self.starved = true;
                Slot::Failed(self.frame)
            }
        };
        if matches!(self.tiles.insert(key, slot), Some(Slot::Loading)) {
            self.loaded(key);
        }
    }

    fn make(&self, device: &wgpu::Device, queue: &wgpu::Queue, d: TileData) -> Tile {
        let bytes = std::mem::size_of_val(&d.verts[..]) + std::mem::size_of_val(&d.trees[..]) + TEX * TEX * 4;
        let vbuf = vram::buffer(device, queue, "tesela", bytemuck::cast_slice(&d.verts), wgpu::BufferUsages::VERTEX);
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tesela"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let tex = texture(device, TexSpec {
            label: "tesela",
            size: (TEX as u32, TEX as u32, 1),
            format: wgpu::TextureFormat::Rgba8Unorm,
            mips: 1,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        });
        upload(queue, &tex, 0, (TEX as u32, TEX as u32, 1), 4, &d.texture);
        let view = tex.create_view(&Default::default());
        let bind = bind(device, "tesela", &self.tile_layout, &[ubuf.as_entire_binding(), tex_view(&view), wgpu::BindingResource::Sampler(&self.sampler)]);
        let trees = (!d.trees.is_empty()).then(|| {
            vram::buffer(device, queue, "árboles", bytemuck::cast_slice(&d.trees), wgpu::BufferUsages::VERTEX)
        });
        Tile {
            origin: d.origin,
            size: d.size,
            cover: d.texture.chunks_exact(4).map(|p| (p[2] > 50 || p[3] == 0) as u8).collect(),
            heights: d.heights,
            min_h: d.min_h,
            max_h: d.max_h,
            vbuf,
            ubuf,
            bind,
            trees,
            cells: d.cells,
            last_used: self.frame,
            bytes: bytes as u64,
        }
    }

    /// Distancia de la cámara a la caja de una tesela.
    fn distance(&self, key: TileKey, heights: (f32, f32), cam: DVec3) -> (f64, f64) {
        let (x0, z0, size) = self.proj.tile_bounds(key);
        let dx = (x0 - cam.x).max(cam.x - (x0 + size)).max(0.0);
        let dz = (z0 - cam.z).max(cam.z - (z0 + size)).max(0.0);
        let dy = (heights.0 as f64 - cam.y).max(cam.y - heights.1 as f64).max(0.0);
        ((dx * dx + dy * dy + dz * dz).sqrt(), size)
    }

    fn select(&mut self, key: TileKey, parent_heights: (f32, f32), cam: DVec3) {
        self.request(key);
        let frame = self.frame;
        let heights = match self.tiles.get_mut(&key) {
            Some(Slot::Ready(t)) => {
                // Marcar también los nodos intermedios: un padre no debe
                // caducar mientras sus hijas se usan.
                t.last_used = frame;
                (t.min_h, t.max_h)
            }
            _ => parent_heights,
        };
        let (dist, size) = self.distance(key, heights, cam);
        if key.z < MAX_ZOOM && dist < size * SPLIT {
            let children = key.children();
            for c in children {
                self.request(c);
            }
            // Las que esperan a sus hermanas también cuentan como usadas.
            for c in children {
                if let Some(Slot::Ready(t)) = self.tiles.get_mut(&c) {
                    t.last_used = frame;
                }
            }
            if children.iter().all(|c| self.ready(*c)) {
                for c in children {
                    self.select(c, heights, cam);
                }
                return;
            }
        }
        if self.ready(key) {
            self.draw_tiles.push(key);
        }
    }

    /// Recibe teselas terminadas, elige las visibles y prepara sus datos por cuadro.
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

        self.draw_tiles.clear();
        self.draw_trees.clear();
        let (_, _, root_size) = self.proj.tile_bounds(TileKey { z: ROOT_ZOOM, x: 0, y: 0 });
        let reach = (VIEW_RADIUS / root_size).ceil() as i64;
        let center = self.proj.tile_at(ROOT_ZOOM, cam.x, cam.z);
        let n = 1i64 << ROOT_ZOOM;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (x, y) = (center.x as i64 + dx, center.y as i64 + dy);
                if x < 0 || y < 0 || x >= n || y >= n {
                    continue;
                }
                let key = TileKey { z: ROOT_ZOOM, x: x as u32, y: y as u32 };
                if self.distance(key, (0.0, 0.0), DVec3::new(cam.x, 0.0, cam.z)).0 < VIEW_RADIUS {
                    self.select(key, (0.0, 4000.0), cam);
                }
            }
        }

        // Planos laterales del frustum (espacio relativo a la cámara).
        let r = |i: usize| view_proj.row(i);
        let planes = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1)];
        let sphere_visible = |c: Vec3, rad: f32| planes.iter().all(|p| p.truncate().dot(c) + p.w > -rad * p.truncate().length());

        let mut visible = Vec::with_capacity(self.draw_tiles.len());
        for &key in &self.draw_tiles {
            let Some(Slot::Ready(t)) = self.tiles.get(&key) else { continue };
            let off = (t.origin - cam).as_vec3();
            let half = t.size * 0.5;
            // La curvatura hunde lo lejano: la caja se alarga hacia abajo.
            let far = Vec3::new(off.x.abs() + half, 0.0, off.z.abs() + half).length();
            let drop = far * far / (2.0 * self.proj.radius() as f32);
            let mid = Vec3::new(off.x, off.y + (t.min_h + t.max_h) * 0.5 - drop * 0.5, off.z);
            let ext = Vec3::new(half, (t.max_h - t.min_h) * 0.5 + drop * 0.5 + 30.0, half);
            if !sphere_visible(mid, ext.length()) {
                continue;
            }
            queue.write_buffer(&t.ubuf, 0, bytemuck::cast_slice(&[off.x, off.y, off.z, t.size, TREE_RANGE, key.z as f32, 0.0, 0.0]));
            visible.push(key);
            for cell in &t.cells {
                let c = off + cell.center;
                let c = Vec3::new(c.x, c.y - (c.x * c.x + c.z * c.z) / (2.0 * self.proj.radius() as f32), c.z);
                let d = c.length();
                if d - cell.radius < TREE_RANGE && sphere_visible(c, cell.radius) {
                    self.draw_trees.push(TreeDraw { key, first: cell.first, count: cell.count, near: d - cell.radius < TREE_NEAR });
                }
            }
        }
        self.draw_tiles = visible;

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
        self.budget.used = self.tiles.values().map(|s| if let Slot::Ready(t) = s { t.bytes } else { 0 }).sum();
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.terrain_pipeline);
        pass.set_index_buffer(self.index_buf.slice(..), wgpu::IndexFormat::Uint16);
        for key in &self.draw_tiles {
            let Some(Slot::Ready(t)) = self.tiles.get(key) else { continue };
            pass.set_bind_group(1, &t.bind, &[]);
            pass.set_vertex_buffer(0, t.vbuf.slice(..));
            pass.draw_indexed(0..self.index_count, 0, 0..1);
        }

        pass.set_pipeline(&self.tree_pipeline);
        pass.set_index_buffer(self.tree_ibuf.slice(..), wgpu::IndexFormat::Uint16);
        pass.set_vertex_buffer(0, self.tree_vbuf.slice(..));
        let mut bound = None;
        for d in &self.draw_trees {
            let Some(Slot::Ready(t)) = self.tiles.get(&d.key) else { continue };
            let Some(trees) = &t.trees else { continue };
            if bound != Some(d.key) {
                pass.set_bind_group(1, &t.bind, &[]);
                pass.set_vertex_buffer(1, trees.slice(..));
                bound = Some(d.key);
            }
            let m = if d.near { &self.tree_near } else { &self.tree_far };
            pass.draw_indexed(m.first_index..m.first_index + m.index_count, m.base_vertex, d.first..d.first + d.count);
        }
    }

    /// Árboles y teselas dibujados en el último cuadro (para diagnóstico).
    pub fn stats(&self) -> (usize, u32) {
        (self.draw_tiles.len(), self.draw_trees.iter().map(|d| d.count).sum())
    }
}
