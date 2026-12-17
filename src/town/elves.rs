//! Los elfos de la aldea: figuras recortadas que muestran la vista que toca
//! según desde dónde se les mire, con sombra, vaho y abrigos de varios colores.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::renderer::{bind, decode_figure, fullscreen, l_samp, l_tex, layout, pipeline, sampler, shader, tex_view, texture, upload_mips, PipeSpec, TexSpec, HDR_FORMAT};

/// Una tira de cinco vistas por personaje (ver `herramientas/elfo.py`).
const CAST: [&[u8]; 4] = [include_bytes!("../../assets/elfo_1.png"), include_bytes!("../../assets/elfo_2.png"), include_bytes!("../../assets/elfo_3.png"), include_bytes!("../../assets/alien.png")];
/// Estatura de cada uno; el tercero ya es más bajo en su celda.
const STATURE: [f32; CAST.len()] = [1.0, 0.96, 1.0, 1.0];
/// El último del reparto no es un elfo.
const ALIEN: usize = CAST.len() - 1;
const STRIP: (usize, usize) = (288 * 5, 720);
const MIPS: u32 = 5;

/// Colores del paño, en lineal; el primero es el de la foto.
const CLOTH: [Vec3; 7] = [
    Vec3::new(0.230, 0.017, 0.024),
    Vec3::new(0.030, 0.125, 0.042),
    Vec3::new(0.028, 0.070, 0.200),
    Vec3::new(0.330, 0.165, 0.025),
    Vec3::new(0.130, 0.030, 0.125),
    Vec3::new(0.020, 0.130, 0.140),
    Vec3::new(0.150, 0.088, 0.048),
];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Elf {
    /// Los pies, o el centro de la vuelta si patina.
    pos: [f32; 3],
    /// Hacia dónde mira (rad, de +X a +Z), estatura, radio de la vuelta y fase.
    look: [f32; 4],
    /// Paño (raíz del lineal) y personaje·2 + espejo.
    cloth: [u8; 4],
}

impl Elf {
    /// `r` son tres números al azar entre 0 y 1; `orbit` > 0 lo pone a patinar.
    pub fn new(pos: Vec3, angle: f32, orbit: f32, r: [f32; 3]) -> Self {
        let pick = (r[0] * 6.999 * 64.0) as usize;
        let c = CLOTH[pick / 64];
        let who = pick % 64 % ALIEN;
        let q = |v: f32| (v.sqrt() * 255.0 + 0.5) as u8;
        Self { pos: pos.to_array(), look: [angle, (1.24 + 0.28 * r[1]) * STATURE[who], orbit, r[2]], cloth: [q(c.x), q(c.y), q(c.z), (who * 2 + pick % 2) as u8] }
    }
}

impl Elf {
    /// Un visitante de otro mundo, de poco más de un metro.
    pub fn alien(pos: Vec3, angle: f32, r: [f32; 3]) -> Self {
        let tall = (0.98 + 0.16 * r[1]) * 690.0 / 585.0;
        Self { pos: pos.to_array(), look: [angle, tall, 0.0, r[2]], cloth: [0, 0, 0, (ALIEN * 2) as u8 + (r[0] < 0.5) as u8] }
    }
}

pub struct Elves {
    solid: wgpu::RenderPipeline,
    fringe: wgpu::RenderPipeline,
    air: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
}

impl Elves {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene: &wgpu::BindGroupLayout, tile: &wgpu::BindGroupLayout) -> anyhow::Result<Self> {
        let mut px = Vec::with_capacity(STRIP.0 * STRIP.1 * CAST.len());
        for png in CAST {
            let (w, h, p) = decode_figure(png)?;
            anyhow::ensure!((w, h) == STRIP, "elfo de tamaño inesperado");
            px.extend(p);
        }
        let size = (STRIP.0, STRIP.1 * CAST.len());
        let tex = texture(device, TexSpec {
            label: "elfos",
            size: (size.0 as u32, size.1 as u32, 1),
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            mips: MIPS,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        });
        upload_mips(queue, &tex, px, size, MIPS);
        let look = layout(device, "elfos", &[l_tex(0, wgpu::TextureViewDimension::D2, false), l_samp(1)]);
        let samp = sampler(device, wgpu::AddressMode::ClampToEdge, wgpu::AddressMode::ClampToEdge);
        let bind = bind(device, "elfos", &look, &[tex_view(&tex.create_view(&Default::default())), wgpu::BindingResource::Sampler(&samp)]);

        let layouts = [scene, tile, &look];
        let body = shader(device, "elfos", concat!(include_str!("../shaders/elf_common.wgsl"), include_str!("../shaders/elf.wgsl")), true);
        let around = shader(device, "elfos, aire", concat!(include_str!("../shaders/elf_common.wgsl"), include_str!("../shaders/elf_air.wgsl")), true);
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Unorm8x4];
        let buffers = [Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Elf>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })];
        let make = |label, module, fs, solid: bool| {
            pipeline(device, PipeSpec {
                fs,
                depth: Some((solid, wgpu::CompareFunction::Greater)),
                blend: (!solid).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                buffers: &buffers,
                ..fullscreen(label, &layouts, module, HDR_FORMAT)
            })
        };
        Ok(Self { solid: make("elfos", &body, "fs_solid", true), fringe: make("elfos, borde", &body, "fs_fringe", false), air: make("elfos, aire", &around, "fs", false), bind })
    }

    /// Lo opaco de la figura, con profundidad.
    pub fn draw<'a>(&self, pass: &mut wgpu::RenderPass<'_>, tiles: impl Iterator<Item = (&'a wgpu::BindGroup, &'a wgpu::Buffer, u32)>) {
        pass.set_bind_group(2, &self.bind, &[]);
        pass.set_pipeline(&self.solid);
        for (tile, buf, count) in tiles {
            pass.set_bind_group(1, tile, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..6, 0..count);
        }
    }

    /// Sombra, vaho y el borde suave de pelo y piel, mezclados sobre la escena.
    pub fn draw_soft<'a>(&self, pass: &mut wgpu::RenderPass<'_>, tiles: impl Iterator<Item = (&'a wgpu::BindGroup, &'a wgpu::Buffer, u32)>) {
        pass.set_bind_group(2, &self.bind, &[]);
        for (tile, buf, count) in tiles {
            pass.set_bind_group(1, tile, &[]);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.set_pipeline(&self.air);
            pass.draw(0..18, 0..count);
            pass.set_pipeline(&self.fringe);
            pass.draw(0..6, 0..count);
        }
    }
}
