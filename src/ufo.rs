//! Ovnis: pasan como quien no quiere la cosa, camino de la Luna, sobre ella y,
//! alguna vez, encima de una población de la Tierra.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec2, Vec3};
use wgpu::util::DeviceExt;

use crate::{
    renderer::{fullscreen, pipeline, shader, PipeSpec, ADDITIVE, HDR_FORMAT},
    team::SleighPose,
    town::Rng,
};

const MAX: usize = 4;

/// Por dónde anda el trineo: decide cuántos hay y cada cuánto asoman.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Where {
    Space,
    Moon,
    /// Sobre una población (o la aldea de Santa).
    Town,
    /// Campo abierto: aquí no se les ha visto.
    Wild,
}

impl Where {
    /// Cuántos a la vez y la espera (s) entre uno y otro.
    fn traffic(self) -> (usize, f32, f32) {
        match self {
            Self::Space => (3, 2.0, 6.0),
            Self::Moon => (3, 4.0, 14.0),
            Self::Town => (1, 45.0, 110.0),
            Self::Wild => (0, 20.0, 40.0),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    kind: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Ship {
    at: [f32; 4],
    tilt: [f32; 4],
    glow: [f32; 4],
}

struct Saucer {
    /// Respecto al trineo, en ejes del mundo.
    off: DVec3,
    vel: Vec3,
    /// Rumbo del tramo en curso y lo que le queda (s).
    want: Vec3,
    leg: f32,
    hover: bool,
    age: f32,
    life: f32,
    /// Altura preferida: sobre el suelo, o respecto al trineo en el espacio.
    height: f32,
    enter: Vec3,
    radius: f32,
    color: Vec3,
    beam: f32,
    seed: f32,
}

const COLORS: [Vec3; 4] = [Vec3::new(0.15, 1.0, 0.40), Vec3::new(0.25, 0.75, 1.0), Vec3::new(0.95, 0.35, 1.0), Vec3::new(1.0, 0.62, 0.18)];

/// Entrada y salida: llegan frenando desde lejos y se van de un tirón.
const ARRIVE: f32 = 2600.0;

pub struct Ufos {
    solid: wgpu::RenderPipeline,
    soft: wgpu::RenderPipeline,
    mesh: wgpu::Buffer,
    verts: u32,
    ships: wgpu::Buffer,
    count: u32,
    fleet: Vec<Saucer>,
    wait: f32,
    zone: Where,
    last: Option<DVec3>,
    rng: Rng,
}

/// Casco, cúpula y panza, de revolución, con radio 1.
fn hull() -> Vec<Vertex> {
    let mut out = Vec::new();
    let mut turn = |profile: &[(f32, f32)], kind: f32| {
        const SIDES: usize = 48;
        for (i, w) in profile.windows(2).enumerate() {
            // Normal suave: promedio de los tramos vecinos.
            let slope = |k: usize| {
                let (a, b) = (profile[k], profile[k + 1]);
                Vec2::new(b.1 - a.1, a.0 - b.0).normalize_or_zero()
            };
            let here = slope(i);
            let before = if i > 0 { (slope(i - 1) + here).normalize_or(here) } else { here };
            let after = if i + 2 < profile.len() { (slope(i + 1) + here).normalize_or(here) } else { here };
            for s in 0..SIDES {
                let v = |k: usize, end: usize| {
                    let (sn, c) = (k as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                    let (p, n) = (w[end], if end == 0 { before } else { after });
                    Vertex { pos: [p.0 * c, p.1, p.0 * sn], normal: [n.x * c, n.y, n.x * sn], kind }
                };
                out.extend([v(s, 0), v(s + 1, 0), v(s, 1), v(s, 1), v(s + 1, 0), v(s + 1, 1)]);
            }
        }
    };
    turn(&[(0.001, -0.13), (0.42, -0.12), (0.70, -0.07)], 2.0);
    turn(&[(0.70, -0.07), (0.94, -0.025), (1.0, 0.0), (0.96, 0.03), (0.80, 0.075), (0.55, 0.125), (0.36, 0.17)], 0.0);
    let dome: Vec<(f32, f32)> = (0..=8).map(|k| (k as f32 / 8.0 * std::f32::consts::FRAC_PI_2).sin_cos()).map(|(s, c)| ((0.36 * c).max(0.001), 0.165 + 0.27 * s)).collect();
    turn(&dome, 1.0);
    out
}

impl Ufos {
    pub fn new(device: &wgpu::Device, scene: &wgpu::BindGroupLayout) -> Self {
        let layouts = [scene];
        let module = shader(device, "ovnis", include_str!("shaders/ufo.wgsl"), true);
        let mesh_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32];
        let ship_attrs = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
        let ship = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Ship>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &ship_attrs };
        let solid = pipeline(device, PipeSpec {
            depth: Some((true, wgpu::CompareFunction::Greater)),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &mesh_attrs }), Some(ship.clone())],
            ..fullscreen("ovnis", &layouts, &module, HDR_FORMAT)
        });
        let soft = pipeline(device, PipeSpec {
            vs: "vs_soft",
            fs: "fs_soft",
            depth: Some((false, wgpu::CompareFunction::Greater)),
            blend: Some(ADDITIVE),
            buffers: &[Some(ship)],
            ..fullscreen("ovnis, luz", &layouts, &module, HDR_FORMAT)
        });
        let verts = hull();
        Self {
            solid,
            soft,
            mesh: device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("ovnis"), contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX }),
            verts: verts.len() as u32,
            ships: device.create_buffer(&wgpu::BufferDescriptor { label: Some("ovnis"), size: (MAX * std::mem::size_of::<Ship>()) as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            count: 0,
            fleet: Vec::new(),
            wait: 12.0,
            zone: Where::Wild,
            last: None,
            rng: Rng(0x0f0_0f0),
        }
    }

    /// Hace asomar uno enseguida (capturas).
    pub fn summon(&mut self) {
        self.wait = 0.0;
    }

    fn spawn(&mut self, s: &SleighPose) -> Saucer {
        let r = &mut self.rng;
        let space = self.zone == Where::Space;
        let yaw = s.yaw + r.range(-0.75, 0.75);
        let dist = if space { r.range(90.0, 420.0) } else { r.range(320.0, 800.0) };
        let ahead = Vec3::new(yaw.sin(), 0.0, -yaw.cos());
        let from = Vec3::new(r.range(-1.0, 1.0), r.range(0.05, 0.6), r.range(-1.0, 1.0)).normalize_or(Vec3::Y);
        // En el espacio se vuela hacia arriba: «delante» es el morro.
        let nose = s.rotation() * Vec3::NEG_Z;
        let side = s.rotation() * Vec3::X * r.range(-0.6, 0.6) + s.rotation() * Vec3::Y * r.range(-0.05, 0.45);
        let off = if space { (nose + side).normalize() * dist } else { ahead * dist };
        Saucer {
            off: off.as_dvec3(),
            vel: Vec3::ZERO,
            want: Vec3::ZERO,
            leg: 0.0,
            hover: false,
            age: 0.0,
            life: r.range(24.0, 48.0),
            height: match self.zone {
                Where::Town => r.range(120.0, 230.0),
                _ => r.range(50.0, 220.0),
            },
            enter: from,
            radius: r.range(6.0, 10.0),
            color: COLORS[(r.next() * 3.999) as usize],
            beam: 0.0,
            seed: r.next(),
        }
    }

    /// `ground` da la altitud del suelo, si se conoce.
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, queue: &wgpu::Queue, cam: DVec3, s: &SleighPose, zone: Where, ground: &dyn Fn(f64, f64) -> Option<f32>, dt: f32, time: f32) {
        let space = zone == Where::Space;
        let moved = self.last.replace(s.pos).map_or(DVec3::ZERO, |l| s.pos - l);
        if (zone == Where::Space) != (self.zone == Where::Space) || (zone == Where::Moon) != (self.zone == Where::Moon) || moved.length() > 50_000.0 {
            // Otro mundo, otros ovnis.
            self.fleet.clear();
            self.wait = self.wait.min(zone.traffic().1);
        }
        self.zone = zone;
        let (most, short, long) = zone.traffic();
        self.wait -= dt;
        if self.wait <= 0.0 {
            if self.fleet.len() < most {
                let new = self.spawn(s);
                self.fleet.push(new);
                self.wait = self.rng.range(short, long);
            } else {
                self.wait = 2.0;
            }
        }
        // Acompañan al trineo cuando corre tanto que, si no, ni se verían.
        let follow = if space { 1.0 } else { ((s.speed as f64 - 110.0) / 120.0).clamp(0.0, 1.0) };
        let mut ships = Vec::new();
        let rng = &mut self.rng;
        self.fleet.retain_mut(|u| {
            u.age += dt;
            u.off -= moved * (1.0 - follow);
            u.leg -= dt;
            if u.leg <= 0.0 {
                // Cambia de idea de golpe, como se cuenta que hacen.
                u.hover = !u.hover && rng.next() < 0.55;
                u.leg = if u.hover { rng.range(3.0, 7.0) } else { rng.range(2.0, 5.0) };
                let a = rng.next() * std::f32::consts::TAU;
                // Curiosos: rondan por delante del trineo.
                let nose = s.rotation() * Vec3::NEG_Z;
                let home = if space { nose * 240.0 } else { Vec3::new(nose.x, 0.0, nose.z).normalize_or(Vec3::NEG_Z) * 480.0 };
                let gap = home - u.off.as_vec3();
                let back = gap / if space { 160.0 } else { 260.0 };
                let go = Vec3::new(a.cos(), if space { rng.range(-0.6, 0.6) } else { 0.0 }, a.sin()) + back;
                // Con el trineo en marcha, que no se queden atrás enseguida.
                let drift = if space { Vec3::ZERO } else { s.rotation() * Vec3::NEG_Z * s.speed * 0.6 * (1.0 - follow as f32) };
                u.want = if u.hover { drift * 0.5 } else { go.normalize_or(Vec3::X) * rng.range(22.0, 70.0) + drift };
            }
            // Nunca encima del trineo.
            let near = u.off.as_vec3();
            let shy = if near.length() < 70.0 { near.normalize_or(Vec3::Y) * 40.0 } else { Vec3::ZERO };
            u.vel += (u.want + shy - u.vel) * (1.0 - (-2.6 * dt).exp());
            u.off += (u.vel * dt).as_dvec3();
            let mut world = s.pos + u.off;
            let floor = if space { None } else { ground(world.x, world.z) };
            if let Some(g) = floor {
                // A la vista del trineo, aunque vaya alto.
                let y = (g as f64 + u.height as f64).max(s.pos.y - 60.0 + u.height as f64 * 0.5);
                if u.age < 0.2 {
                    u.off.y = y - s.pos.y;
                } else {
                    u.off.y += (y - s.pos.y - u.off.y) * (1.0 - (-0.9 * dt as f64).exp());
                }
                world = s.pos + u.off;
            }
            let leaving = (u.age - u.life).max(0.0);
            let bob = Vec3::new((time * 0.7 + u.seed * 9.0).sin(), (time * 1.1 + u.seed * 5.0).sin() * 1.2, (time * 0.6).cos()) * 1.5;
            let away = u.enter * ARRIVE * (-u.age * 1.5).exp() + Vec3::new(u.enter.z * 0.6, 0.7, -u.enter.x * 0.6) * 60.0 * ((leaving * 2.6).exp() - 1.0);
            let lit = (u.hover && floor.is_some() && leaving == 0.0 && u.age > 4.0) as i32 as f32;
            u.beam += (lit - u.beam) * (1.0 - (-2.5 * dt).exp());
            let rel = (world - cam).as_vec3() + bob + away;
            let reach = floor.map_or(0.0, |g| (world.y - g as f64) as f32 + bob.y + away.y);
            let lean = u.vel * 0.006;
            ships.push(Ship {
                at: rel.extend(u.radius).to_array(),
                tilt: [lean.x, 1.0, lean.z, u.seed],
                glow: [u.color.x, u.color.y, u.color.z, if u.beam > 0.03 { reach * u.beam } else { 0.0 }],
            });
            leaving < 2.0 && u.off.length() < 4000.0
        });
        ships.truncate(MAX);
        self.count = ships.len() as u32;
        if self.count > 0 {
            queue.write_buffer(&self.ships, 0, bytemuck::cast_slice(&ships));
        }
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.count > 0 {
            pass.set_pipeline(&self.solid);
            pass.set_vertex_buffer(0, self.mesh.slice(..));
            pass.set_vertex_buffer(1, self.ships.slice(..));
            pass.draw(0..self.verts, 0..self.count);
        }
    }

    /// Resplandor y haz, al final de la escena.
    pub fn draw_soft(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.count > 0 {
            pass.set_pipeline(&self.soft);
            pass.set_vertex_buffer(0, self.ships.slice(..));
            pass.draw(0..12, 0..self.count);
        }
    }
}
