//! Lo que se mueve en las poblaciones: coches que respetan semáforos y los
//! regalos que el trineo deja caer hacia las chimeneas.

use std::collections::{HashMap, HashSet};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat3, Quat, Vec2, Vec3};
use wgpu::util::DeviceExt;

use super::{
    build::{car_paint, mix, signal_state, Light, Rng, RoadPath, PLAIN},
    Slot, Tile,
};
use crate::{
    geo::TileKey,
    renderer::{fullscreen, pipeline, shader, PipeSpec, ADDITIVE, HDR_FORMAT},
    team::SleighPose,
};

const MAX_PROPS: usize = 8192;
const MAX_LIGHTS: usize = 16384;
const MAX_BEAMS: usize = 2048;
/// Más allá de esto los coches no se dibujan.
const CAR_RANGE: f32 = 3600.0;

/// Caja orientada: carrocerías y paquetes.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Prop {
    pos: [f32; 3],
    half: [f32; 3],
    quat: [f32; 4],
    /// rgb (raíz cuadrada del albedo) y brillo.
    color: [u8; 4],
}

/// Haz de los faros sobre la calzada.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Beam {
    pos: [f32; 3],
    dir: [f32; 3],
    power: f32,
}

pub struct Car {
    road: u32,
    s: f32,
    dir: f32,
    v: f32,
    paint: u8,
}

type Ends = HashMap<(i32, i32), Vec<(u32, bool)>>;

fn end_key(p: Vec3) -> (i32, i32) {
    ((p.x / 1.5).round() as i32, (p.z / 1.5).round() as i32)
}

/// Qué calles se tocan por sus extremos, para que un coche pueda seguir.
pub fn ends(roads: &[RoadPath]) -> Ends {
    let mut map = Ends::new();
    for (i, r) in roads.iter().enumerate() {
        map.entry(end_key(r.pts[0])).or_default().push((i as u32, true));
        map.entry(end_key(r.pts[r.pts.len() - 1])).or_default().push((i as u32, false));
    }
    map
}

pub fn spawn_cars(roads: &[RoadPath], seed: u32) -> Vec<Car> {
    let mut rng = Rng(seed);
    let mut cars = Vec::new();
    for (i, r) in roads.iter().enumerate() {
        let len = r.cum[r.cum.len() - 1];
        let expected = len / 1000.0 * r.density;
        let count = expected.floor() as usize + (rng.next() < expected.fract()) as usize;
        for _ in 0..count {
            cars.push(Car { road: i as u32, s: rng.next() * len, dir: if rng.next() < 0.5 { 1.0 } else { -1.0 }, v: r.speed * rng.range(0.6, 1.0), paint: (rng.next() * 8.0) as u8 });
        }
    }
    cars
}

/// Punto y tangente del eje a una distancia dada.
fn along(r: &RoadPath, s: f32) -> (Vec3, Vec3) {
    let i = r.cum.partition_point(|c| *c < s).clamp(1, r.cum.len() - 1);
    let (a, b) = (r.pts[i - 1], r.pts[i]);
    let t = ((s - r.cum[i - 1]) / (r.cum[i] - r.cum[i - 1]).max(1e-3)).clamp(0.0, 1.0);
    (a.lerp(b, t), (b - a).normalize_or(Vec3::X))
}

struct Gift {
    p0: DVec3,
    v0: Vec3,
    p1: DVec3,
    last: DVec3,
    t: f32,
    dur: f32,
    hue: u8,
}

/// Terrón de nieve que salta al tocar el suelo.
struct Clod {
    pos: DVec3,
    vel: Vec3,
    life: f32,
    size: f32,
    shade: f32,
}

struct Spark {
    pos: DVec3,
    vel: Vec3,
    life: f32,
    span: f32,
    color: Vec3,
}

pub struct Life {
    prop_pipeline: wgpu::RenderPipeline,
    beam_pipeline: wgpu::RenderPipeline,
    cube: wgpu::Buffer,
    props_buf: wgpu::Buffer,
    lights_buf: wgpu::Buffer,
    beams_buf: wgpu::Buffer,
    counts: (u32, u32, u32),
    ubuf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    gifts: Vec<Gift>,
    sparks: Vec<Spark>,
    clods: Vec<Clod>,
    targeted: HashSet<(TileKey, u32)>,
    cooldown: f32,
    rng: Rng,
    /// Falso cuando el trineo va demasiado bajo para repartir.
    pub dropping: bool,
    /// Regalos que ya entraron por su chimenea.
    pub delivered: u32,
    pub cars: u32,
}

const WRAP: [Vec3; 5] = [Vec3::new(0.5, 0.02, 0.02), Vec3::new(0.02, 0.3, 0.06), Vec3::new(0.05, 0.1, 0.5), Vec3::new(0.6, 0.6, 0.62), Vec3::new(0.4, 0.05, 0.35)];
const GOLD: Vec3 = Vec3::new(1.0, 0.78, 0.3);

fn rgba(c: Vec3, a: f32) -> [u8; 4] {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [q(c.x.sqrt()), q(c.y.sqrt()), q(c.z.sqrt()), q(a)]
}

impl Life {
    pub fn new(device: &wgpu::Device, scene_layout: &wgpu::BindGroupLayout, tile_layout: &wgpu::BindGroupLayout) -> Self {
        let layouts = [scene_layout, tile_layout];
        let m_props = shader(device, "props", include_str!("../shaders/props.wgsl"), true);
        let m_beam = shader(device, "beam", include_str!("../shaders/beam.wgsl"), true);
        let cube_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3];
        let prop_attrs = wgpu::vertex_attr_array![2 => Float32x3, 3 => Float32x3, 4 => Float32x4, 5 => Unorm8x4];
        let prop_pipeline = pipeline(device, PipeSpec {
            depth: Some((true, wgpu::CompareFunction::Greater)),
            buffers: &[
                Some(wgpu::VertexBufferLayout { array_stride: 24, step_mode: wgpu::VertexStepMode::Vertex, attributes: &cube_attrs }),
                Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Prop>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &prop_attrs }),
            ],
            ..fullscreen("props", &layouts, &m_props, HDR_FORMAT)
        });
        let beam_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        let beam_pipeline = pipeline(device, PipeSpec {
            depth: Some((false, wgpu::CompareFunction::Greater)),
            blend: Some(ADDITIVE),
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Beam>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &beam_attrs })],
            ..fullscreen("beam", &layouts, &m_beam, HDR_FORMAT)
        });

        // Cubo unitario con normales por cara.
        let mut cube: Vec<[f32; 6]> = Vec::with_capacity(36);
        for axis in 0..3 {
            for sign in [-1.0f32, 1.0] {
                let mut n = Vec3::ZERO;
                n[axis] = sign;
                let (u, v) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
                for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., -1.), (1., 1.), (-1., 1.)] {
                    let p = n + u * a + v * b;
                    cube.push([p.x, p.y, p.z, n.x, n.y, n.z]);
                }
            }
        }
        let dynamic = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        // Todo lo dinámico va ya relativo a la cámara: desplazamiento cero.
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vida"),
            contents: bytemuck::cast_slice(&[0.0f32, 0.0, 0.0, 0.0, 0.0, 14.0, 0.0, 0.0]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vida"),
            layout: tile_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }],
        });
        Self {
            prop_pipeline,
            beam_pipeline,
            cube: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("cubo"), contents: bytemuck::cast_slice(&cube), usage: wgpu::BufferUsages::VERTEX }),
            props_buf: dynamic("cajas", MAX_PROPS * std::mem::size_of::<Prop>()),
            lights_buf: dynamic("luces vivas", MAX_LIGHTS * std::mem::size_of::<Light>()),
            beams_buf: dynamic("faros", MAX_BEAMS * std::mem::size_of::<Beam>()),
            counts: (0, 0, 0),
            ubuf,
            bind,
            gifts: Vec::new(),
            sparks: Vec::new(),
            clods: Vec::new(),
            targeted: HashSet::new(),
            cooldown: 1.0,
            dropping: true,
            rng: Rng(0x5a17a),
            delivered: 0,
            cars: 0,
        }
    }

    /// Rociada de nieve (o de polvo, si `shade` es oscuro) alrededor de un golpe.
    pub fn splash(&mut self, pos: DVec3, vel: Vec3, power: f32, shade: f32) {
        let count = (40.0 + power * 260.0) as usize;
        for _ in 0..count.min(900 - self.clods.len().min(900)) {
            let a = self.rng.next() * std::f32::consts::TAU;
            let out = self.rng.range(0.5, 2.6);
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            self.clods.push(Clod {
                pos: pos + (dir * out).as_dvec3(),
                vel: dir * self.rng.range(1.0, 4.0 + 7.0 * power) + Vec3::Y * self.rng.range(1.0, 3.0 + 8.0 * power) + vel * self.rng.range(0.1, 0.7),
                life: self.rng.range(0.5, 1.8),
                size: 0.02 + 0.10 * self.rng.next().powi(3),
                shade,
            });
        }
    }

    pub(super) fn pending(&self, key: TileKey, i: u32) -> bool {
        !self.targeted.contains(&(key, i))
    }

    pub(super) fn update(&mut self, tiles: &mut HashMap<TileKey, Slot>, active: &[TileKey], queue: &wgpu::Queue, cam: DVec3, sleigh: Option<&SleighPose>, dt: f32, time: f32) {
        let _ = &self.ubuf;
        let mut props: Vec<Prop> = Vec::new();
        let mut lights: Vec<Light> = Vec::new();
        let mut beams: Vec<Beam> = Vec::new();
        let light = |lights: &mut Vec<Light>, p: Vec3, c: Vec3, power: f32, radius: f32| {
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            lights.push(Light { pos: p.to_array(), color: [q(c.x), q(c.y), q(c.z), q(power)], misc: [PLAIN, (radius * 100.0) as u8, 0, 0] });
        };

        // ------------------------------------------------------------ coches
        self.cars = 0;
        for key in active {
            let Some(Slot::Ready(tile)) = tiles.get_mut(key) else { continue };
            let Tile { roads, cars, ends, origin, .. } = &mut **tile;
            if roads.is_empty() {
                continue;
            }
            let off = (*origin - cam).as_vec3();
            let ahead: Vec<(u32, f32, f32)> = cars.iter().map(|c| (c.road, c.dir, c.s)).collect();
            for (ci, car) in cars.iter_mut().enumerate() {
                let road = &roads[car.road as usize];
                let len = road.cum[road.cum.len() - 1];
                // Distancia libre hasta lo que obliga a parar: un semáforo
                // que no está en verde o el coche de delante.
                let mut free = f32::MAX;
                for &(s, phase) in &road.signals {
                    let d = (s - car.s) * car.dir;
                    if d > 2.0 && signal_state(time, phase) != 0 {
                        free = free.min(d - 8.0);
                    }
                }
                for (oi, &(r, dir, s)) in ahead.iter().enumerate() {
                    let d = (s - car.s) * car.dir;
                    if oi != ci && r == car.road && dir == car.dir && d > 0.0 {
                        free = free.min(d - 8.0);
                    }
                }
                let target = if free < 60.0 { road.speed.min((2.0 * 2.4 * free.max(0.0)).sqrt()) } else { road.speed };
                let braking = target < car.v - 0.3;
                car.v = (car.v + (target - car.v).clamp(-6.0 * dt, 1.8 * dt)).max(0.0);
                car.s += car.dir * car.v * dt;
                if car.s < 0.0 || car.s > len {
                    // Fin de la calle: seguir por otra que salga del mismo punto.
                    let at_start = car.s < 0.0;
                    let here = if at_start { road.pts[0] } else { road.pts[road.pts.len() - 1] };
                    let options: Vec<(u32, bool)> = ends.get(&end_key(here)).map(|v| v.iter().copied().filter(|e| e.0 != car.road).collect()).unwrap_or_default();
                    let pick = mix(ci as u32 ^ (time * 60.0) as u32);
                    let (next, from_start) = if options.is_empty() {
                        // Sale de la zona: otro coche entra por algún extremo.
                        ((pick % roads.len() as u32), pick & 256 == 0)
                    } else {
                        options[pick as usize % options.len()]
                    };
                    car.road = next;
                    car.dir = if from_start { 1.0 } else { -1.0 };
                    let next_len = roads[next as usize].cum[roads[next as usize].cum.len() - 1];
                    car.s = if from_start { 0.0 } else { next_len };
                    continue;
                }
                let (p, tangent) = along(road, car.s);
                let f = tangent * car.dir;
                let right = f.cross(Vec3::Y).normalize_or(Vec3::Z);
                let up = right.cross(f);
                let pos = off + p + right * (road.half * 0.48).min(1.8);
                if pos.length() > CAR_RANGE {
                    continue;
                }
                self.cars += 1;
                let quat = Quat::from_mat3(&Mat3::from_cols(f, up, right)).to_array();
                let paint = car_paint(car.paint as usize);
                props.push(Prop { pos: (pos + up * 0.62).to_array(), half: [2.15, 0.37, 0.88], quat, color: rgba(paint, 0.8) });
                props.push(Prop { pos: (pos + up * 1.26 - f * 0.25).to_array(), half: [1.15, 0.28, 0.78], quat, color: rgba(paint * 0.25, 1.0) });
                for side in [-0.62, 0.62] {
                    light(&mut lights, pos + f * 2.2 + right * side + up * 0.66, Vec3::new(1.0, 0.95, 0.82), 0.9, 0.12);
                    light(&mut lights, pos - f * 2.2 + right * side + up * 0.72, Vec3::new(1.0, 0.04, 0.02), if braking || car.v < 0.3 { 0.85 } else { 0.3 }, 0.09);
                }
                beams.push(Beam { pos: (pos + f * 2.2 + up * 0.12).to_array(), dir: f.to_array(), power: 1.0 });
            }
        }

        // ----------------------------------------------------------- regalos
        if let Some(s) = sleigh {
            self.cooldown -= dt;
            let forward = s.rotation() * Vec3::NEG_Z;
            if self.dropping && self.cooldown <= 0.0 && self.gifts.len() < 48 {
                self.cooldown = 0.15;
                let mut best: Option<(f64, TileKey, u32, DVec3)> = None;
                for key in active {
                    let Some(Slot::Ready(tile)) = tiles.get(key) else { continue };
                    for (i, c) in tile.chimneys.iter().enumerate() {
                        let world = tile.origin + c.as_dvec3();
                        let d = world - s.pos;
                        let flat = Vec2::new(d.x as f32, d.z as f32);
                        let dist = flat.length();
                        if !(50.0..460.0).contains(&dist) || d.y > -20.0 || flat.normalize().dot(Vec2::new(forward.x, forward.z).normalize_or_zero()) < 0.15 {
                            continue;
                        }
                        if best.is_none_or(|b| (dist as f64) < b.0) && !self.targeted.contains(&(*key, i as u32)) {
                            best = Some((dist as f64, *key, i as u32, world));
                        }
                    }
                }
                if let Some((dist, key, i, world)) = best {
                    self.targeted.insert((key, i));
                    self.cooldown = self.rng.range(0.2, 0.5);
                    let side = if self.rng.next() < 0.5 { 1.0 } else { -1.0 };
                    let q = s.rotation();
                    let drop_h = (s.pos.y - world.y) as f32;
                    self.gifts.push(Gift {
                        p0: s.to_world(Vec3::new(side * 2.4, -0.7, -2.2)),
                        v0: forward * s.speed + q * Vec3::new(side * 9.0, 7.0, 0.0),
                        p1: world,
                        last: s.to_world(Vec3::new(side * 2.4, -0.7, -2.2)),
                        t: 0.0,
                        dur: (dist as f32 / 70.0 + drop_h / 60.0).clamp(1.6, 8.0),
                        hue: (self.rng.next() * 5.0) as u8,
                    });
                }
            }
        }
        let mut i = 0;
        while i < self.gifts.len() {
            let g = &mut self.gifts[i];
            g.t += dt;
            let u = (g.t / g.dur).min(1.0);
            // Curva de Hermite: sale con el impulso del trineo y entra en
            // vertical por la boca de la chimenea.
            let (u2, u3) = (u * u, u * u * u);
            let (h00, h10, h01, h11) = (2.0 * u3 - 3.0 * u2 + 1.0, u3 - 2.0 * u2 + u, -2.0 * u3 + 3.0 * u2, u3 - u2);
            let v1 = Vec3::new(0.0, -26.0, 0.0);
            let world = g.p0 * h00 as f64 + (g.v0 * g.dur * h10).as_dvec3() + g.p1 * h01 as f64 + (v1 * g.dur * h11).as_dvec3();
            let rel = (world - cam).as_vec3();
            let quat = Quat::from_euler(glam::EulerRot::YXZ, g.t * 2.3 + g.hue as f32, g.t * 3.1, 0.0);
            let (qa, wrap) = (quat.to_array(), WRAP[g.hue as usize % WRAP.len()]);
            props.push(Prop { pos: rel.to_array(), half: [0.42, 0.34, 0.42], quat: qa, color: rgba(wrap, 0.6) });
            props.push(Prop { pos: rel.to_array(), half: [0.44, 0.36, 0.07], quat: qa, color: rgba(Vec3::new(0.8, 0.6, 0.12), 1.0) });
            props.push(Prop { pos: rel.to_array(), half: [0.07, 0.36, 0.44], quat: qa, color: rgba(Vec3::new(0.8, 0.6, 0.12), 1.0) });
            // La estela nace donde el regalo ya pasó: sobre él no brilla nada.
            let moved = (world - g.last).as_vec3();
            let heading = moved.normalize_or(Vec3::Y);
            g.last = world;
            let r = |k: u32| (mix((g.t * 977.0) as u32 ^ k.wrapping_mul(0x9e37_79b9)) >> 8) as f32 / (1 << 24) as f32 - 0.5;
            for k in 0..2 {
                let back = 1.5 + moved.length() * (k as f32 * 0.5 + r(5 + k) * 0.5 + 0.25);
                if g.t * moved.length() / dt.max(1e-4) > back {
                    let jitter = Vec3::new(r(1 + k), r(11 + k), r(21 + k)) * 0.3;
                    self.sparks.push(Spark { pos: world + (jitter - heading * back).as_dvec3(), vel: jitter * 1.5, life: 1.1, span: 1.1, color: GOLD });
                }
            }
            if u >= 1.0 {
                self.delivered += 1;
                self.gifts.swap_remove(i);
            } else {
                i += 1;
            }
        }
        self.sparks.retain_mut(|s| {
            s.life -= dt;
            s.vel.y -= 0.8 * dt;
            s.pos += (s.vel * dt).as_dvec3();
            s.life > 0.0
        });
        for s in &self.sparks {
            let k = s.life / s.span;
            light(&mut lights, (s.pos - cam).as_vec3(), s.color, k * (0.22 + 0.14 * (s.life * 37.0).sin()), 0.08);
        }

        self.clods.retain_mut(|c| {
            c.life -= dt;
            c.vel.y -= 9.8 * dt;
            c.vel *= 1.0 - (1.2 * dt).min(0.5);
            c.pos += (c.vel * dt).as_dvec3();
            c.life > 0.0
        });
        for c in &self.clods {
            let half = c.size * (c.life * 3.0).min(1.0);
            props.push(Prop { pos: (c.pos - cam).as_vec3().to_array(), half: [half; 3], quat: Quat::from_rotation_y(c.size * 90.0).to_array(), color: rgba(Vec3::splat(c.shade), 0.0) });
        }

        props.truncate(MAX_PROPS);
        lights.truncate(MAX_LIGHTS);
        beams.truncate(MAX_BEAMS);
        self.counts = (props.len() as u32, lights.len() as u32, beams.len() as u32);
        queue.write_buffer(&self.props_buf, 0, bytemuck::cast_slice(&props));
        queue.write_buffer(&self.lights_buf, 0, bytemuck::cast_slice(&lights));
        queue.write_buffer(&self.beams_buf, 0, bytemuck::cast_slice(&beams));
    }

    pub fn draw_props(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.counts.0 > 0 {
            pass.set_pipeline(&self.prop_pipeline);
            pass.set_bind_group(1, &self.bind, &[]);
            pass.set_vertex_buffer(0, self.cube.slice(..));
            pass.set_vertex_buffer(1, self.props_buf.slice(..));
            pass.draw(0..36, 0..self.counts.0);
        }
    }

    /// Haces de faros y luces sueltas; `light_pipeline` es el de las poblaciones.
    pub fn draw_effects(&self, pass: &mut wgpu::RenderPass<'_>, light_pipeline: &wgpu::RenderPipeline) {
        pass.set_bind_group(1, &self.bind, &[]);
        if self.counts.2 > 0 {
            pass.set_pipeline(&self.beam_pipeline);
            pass.set_vertex_buffer(0, self.beams_buf.slice(..));
            pass.draw(0..4, 0..self.counts.2);
        }
        if self.counts.1 > 0 {
            pass.set_pipeline(light_pipeline);
            pass.set_vertex_buffer(0, self.lights_buf.slice(..));
            pass.draw(0..4, 0..self.counts.1);
        }
    }
}
