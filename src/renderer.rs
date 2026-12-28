//! Renderer. Orden de un cuadro:
//!   1. LUT de cielo (atmósfera iluminada por la luna, a baja resolución)
//!   2. escena HDR con Z invertida: cielo + luna, estrellas, mallas
//!   3. nubes volumétricas a media resolución, compuestas sobre la escena
//!   4. bloom por cadena de mips
//!   5. tonemapping hacia el destino (ventana o textura de captura)

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2};
use wgpu::util::DeviceExt;

use crate::{astro::Sky, camera::Camera, font, geo::{Projection, World, EARTH_RADIUS, MOON_RADIUS_M}, noise, space::Heavens, team::{SleighPose, Team}, terrain::Terrain, town::Town, ufo::Ufos};

pub(crate) const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const BLOOM_LEVELS: u32 = 6;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    equ_to_world: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    moon_dir: [f32; 4],
    sun_dir: [f32; 4],
    resolution: [f32; 4],
    wind: [f32; 4],
    cloud: [f32; 4],
    world: [f32; 4],
    orb: [f32; 4],
    planet: [f32; 4],
    site: [f32; 4],
    guide: [f32; 4],
}

pub struct FrameParams<'a> {
    pub time: f32,
    pub frame: u32,
    pub sky: &'a Sky,
    pub exposure: f32,
    /// Fracción aproximada de cielo cubierto, 0..1.
    pub cloud_cover: f32,
    /// Pasos de raymarching de nubes (64 en tiempo real; más para video).
    pub cloud_steps: u32,
    /// Desplazamiento acumulado del viento, en metros.
    pub wind: Vec2,
    pub heavens: &'a Heavens,
    /// Base y cima de la capa de nubes, metros sobre el nivel del mar.
    pub cloud_layer: (f32, f32),
}

struct Targets {
    hdr_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    cloud_view: wgpu::TextureView,
    bloom_views: Vec<wgpu::TextureView>,
    clouds_bind: wgpu::BindGroup,
    cloud_comp_bind: wgpu::BindGroup,
    /// Fuente de cada pase de reducción: HDR y luego cada mip.
    bloom_down_binds: Vec<wgpu::BindGroup>,
    /// Fuente de cada pase de ampliación: mips 1..N.
    bloom_up_binds: Vec<wgpu::BindGroup>,
    post_bind: wgpu::BindGroup,
}

struct Layouts {
    single: wgpu::BindGroupLayout,
    orbs: wgpu::BindGroupLayout,
    clouds: wgpu::BindGroupLayout,
    post: wgpu::BindGroupLayout,
}

pub struct Renderer {
    width: u32,
    height: u32,
    globals_buf: wgpu::Buffer,
    lut_bind: wgpu::BindGroup,
    scene_bind: wgpu::BindGroup,
    moon_bind: wgpu::BindGroup,
    earth_tex: wgpu::Texture,
    globe: std::sync::mpsc::Receiver<Vec<u8>>,
    /// Demasiado alto para el terreno por teselas.
    pub outer: bool,
    layouts: Layouts,
    clamp_samp: wgpu::Sampler,
    noise_base: wgpu::TextureView,
    noise_detail: wgpu::TextureView,
    skyview_view: wgpu::TextureView,
    skyview_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    stars_pipeline: wgpu::RenderPipeline,
    clouds_pipeline: wgpu::RenderPipeline,
    cloud_comp_pipeline: wgpu::RenderPipeline,
    bloom_down_pipeline: wgpu::RenderPipeline,
    bloom_up_pipeline: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,
    targets: Targets,
    stars_buf: wgpu::Buffer,
    star_count: u32,
    scene_layout: wgpu::BindGroupLayout,
    hud_pipeline: wgpu::RenderPipeline,
    hud_buf: wgpu::Buffer,
    hud_bind: wgpu::BindGroup,
    hud_count: u32,
    /// Altitud de la nieve (m) y calidez del lugar (0..1).
    pub climate: (f32, f32),
    pub terrain: Terrain,
    pub team: Team,
    pub town: Town,
    pub ufos: Ufos,
}

const HUD_MAX: usize = 72_000;

// ------------------------------------------------------------------ ayudas

pub(crate) fn shader(device: &wgpu::Device, label: &str, body: &str, common: bool) -> wgpu::ShaderModule {
    let src = if common { format!("{}\n{}", include_str!("shaders/common.wgsl"), body) } else { body.to_string() };
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    })
}

pub(crate) fn l_uniform(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub(crate) fn l_tex(binding: u32, dim: wgpu::TextureViewDimension, depth: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: if depth {
                wgpu::TextureSampleType::Depth
            } else {
                wgpu::TextureSampleType::Float { filterable: true }
            },
            view_dimension: dim,
            multisampled: false,
        },
        count: None,
    }
}

pub(crate) fn l_samp(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

pub(crate) fn layout(device: &wgpu::Device, label: &str, entries: &[wgpu::BindGroupLayoutEntry]) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
}

pub(crate) fn bind(device: &wgpu::Device, label: &str, layout: &wgpu::BindGroupLayout, res: &[wgpu::BindingResource]) -> wgpu::BindGroup {
    let entries: Vec<_> = res
        .iter()
        .enumerate()
        .map(|(i, r)| wgpu::BindGroupEntry { binding: i as u32, resource: r.clone() })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &entries })
}

pub(crate) fn tex_view(r: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(r)
}

pub(crate) fn sampler(device: &wgpu::Device, u: wgpu::AddressMode, v: wgpu::AddressMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: u,
        address_mode_v: v,
        address_mode_w: u,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

pub(crate) struct TexSpec<'a> {
    pub label: &'a str,
    pub size: (u32, u32, u32),
    pub format: wgpu::TextureFormat,
    pub mips: u32,
    pub usage: wgpu::TextureUsages,
}

pub(crate) fn texture(device: &wgpu::Device, s: TexSpec) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(s.label),
        size: wgpu::Extent3d { width: s.size.0, height: s.size.1, depth_or_array_layers: s.size.2 },
        mip_level_count: s.mips,
        sample_count: 1,
        dimension: if s.size.2 > 1 { wgpu::TextureDimension::D3 } else { wgpu::TextureDimension::D2 },
        format: s.format,
        usage: s.usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

pub(crate) fn upload(queue: &wgpu::Queue, tex: &wgpu::Texture, mip: u32, size: (u32, u32, u32), bytes_per_px: u32, data: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: mip, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size.0 * bytes_per_px), rows_per_image: Some(size.1) },
        wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: size.2 },
    );
}

/// Imagen RGBA a color lineal con alfa premultiplicado.
pub(crate) fn decode_figure(bytes: &[u8]) -> anyhow::Result<(usize, usize, Vec<[f32; 4]>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
    let mut data = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut data)?;
    anyhow::ensure!(info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight, "formato inesperado");
    let lin: Vec<f32> = (0..256)
        .map(|b| {
            let v = b as f32 / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
        .collect();
    let px = data[..info.buffer_size()]
        .chunks_exact(4)
        .map(|p| {
            let a = p[3] as f32 / 255.0;
            [lin[p[0] as usize] * a, lin[p[1] as usize] * a, lin[p[2] as usize] * a, a]
        })
        .collect();
    Ok((info.width as usize, info.height as usize, px))
}

/// Sube una textura sRGB y sus reducciones, promediadas en lineal.
pub(crate) fn upload_mips(queue: &wgpu::Queue, tex: &wgpu::Texture, mut px: Vec<[f32; 4]>, size: (usize, usize), mips: u32) {
    let (mut w, mut h) = size;
    for mip in 0..mips {
        let enc = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            (s * 255.0 + 0.5) as u8
        };
        let bytes: Vec<u8> = px.iter().flat_map(|p| [enc(p[0]), enc(p[1]), enc(p[2]), (p[3] * 255.0 + 0.5) as u8]).collect();
        upload(queue, tex, mip, (w as u32, h as u32, 1), 4, &bytes);
        let (nw, nh) = (w / 2, h / 2);
        px = (0..nw * nh)
            .map(|i| {
                let (x, y) = (i % nw * 2, i / nw * 2);
                let q = [px[y * w + x], px[y * w + x + 1], px[(y + 1) * w + x], px[(y + 1) * w + x + 1]];
                std::array::from_fn(|k| q.iter().map(|p| p[k]).sum::<f32>() * 0.25)
            })
            .collect();
        (w, h) = (nw, nh);
    }
}

const RT: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);
const SAMPLED: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);

pub(crate) struct PipeSpec<'a> {
    pub label: &'a str,
    pub layouts: &'a [&'a wgpu::BindGroupLayout],
    pub module: &'a wgpu::ShaderModule,
    pub vs: &'a str,
    pub fs: &'a str,
    pub format: wgpu::TextureFormat,
    pub blend: Option<wgpu::BlendState>,
    /// `None`: el pase no tiene profundidad. `Some((escribe, comparación))`.
    pub depth: Option<(bool, wgpu::CompareFunction)>,
    pub buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub topology: wgpu::PrimitiveTopology,
    pub cull: Option<wgpu::Face>,
}

pub(crate) fn pipeline(device: &wgpu::Device, s: PipeSpec) -> wgpu::RenderPipeline {
    let bgls: Vec<_> = s.layouts.iter().map(|l| Some(*l)).collect();
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(s.label),
        bind_group_layouts: &bgls,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(s.label),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: s.module,
            entry_point: Some(s.vs),
            compilation_options: Default::default(),
            buffers: s.buffers,
        },
        primitive: wgpu::PrimitiveState { topology: s.topology, cull_mode: s.cull, ..Default::default() },
        depth_stencil: s.depth.map(|(write, compare)| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: s.module,
            entry_point: Some(s.fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format: s.format, blend: s.blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn fullscreen<'a>(
    label: &'a str,
    layouts: &'a [&'a wgpu::BindGroupLayout],
    module: &'a wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> PipeSpec<'a> {
    PipeSpec {
        label,
        layouts,
        module,
        vs: "vs",
        fs: "fs",
        format,
        blend: None,
        depth: None,
        buffers: &[],
        topology: wgpu::PrimitiveTopology::TriangleList,
        cull: None,
    }
}

pub(crate) const ADDITIVE: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent::REPLACE,
};

/// destino = fuente + destino * alfa de la fuente (alfa = transmitancia).
const OVER_TRANSMITTANCE: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::SrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

fn color_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

const CLEAR: wgpu::LoadOp<wgpu::Color> = wgpu::LoadOp::Clear(wgpu::Color::BLACK);

/// Decodifica el mapa lunar y construye su cadena de mips.
fn moon_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> anyhow::Result<wgpu::TextureView> {
    let decoder = png::Decoder::new(std::io::Cursor::new(&include_bytes!("../assets/moon.png")[..]));
    let mut reader = decoder.read_info()?;
    let mut rgb = vec![0u8; reader.output_buffer_size().ok_or_else(|| anyhow::anyhow!("mapa lunar demasiado grande"))?];
    let info = reader.next_frame(&mut rgb)?;
    anyhow::ensure!(info.color_type == png::ColorType::Rgb && info.bit_depth == png::BitDepth::Eight, "formato inesperado del mapa lunar");
    let (mut w, mut h) = (info.width, info.height);
    let mut level: Vec<u8> = rgb[..(w * h * 3) as usize].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    let mips = 32 - w.max(h).leading_zeros();
    let tex = texture(device, TexSpec { label: "luna", size: (w, h, 1), format: wgpu::TextureFormat::Rgba8UnormSrgb, mips, usage: SAMPLED });
    for mip in 0..mips {
        upload(queue, &tex, mip, (w, h, 1), 4, &level);
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |xx: u32, yy: u32| level[((yy.min(h - 1) * w + xx.min(w - 1)) * 4 + c) as usize] as u32;
                    let s = at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1);
                    next[((y * nw + x) * 4 + c) as usize] = ((s + 2) / 4) as u8;
                }
            }
        }
        level = next;
        (w, h) = (nw, nh);
    }
    Ok(tex.create_view(&Default::default()))
}

/// Atlas de letras con sus reducciones.
fn letters(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    const MIPS: u32 = 4;
    let (mut w, mut h) = (font::W, font::H);
    let tex = texture(device, TexSpec { label: "letras", size: (w as u32, h as u32, 1), format: wgpu::TextureFormat::R8Unorm, mips: MIPS, usage: SAMPLED });
    let mut level = font::get().cover.clone();
    for mip in 0..MIPS {
        upload(queue, &tex, mip, (w as u32, h as u32, 1), 1, &level);
        let at = |x: usize, y: usize| level[y * w + x] as u32;
        level = (0..(w / 2) * (h / 2))
            .map(|i| (i % (w / 2) * 2, i / (w / 2) * 2))
            .map(|(x, y)| ((at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1) + 2) / 4) as u8)
            .collect();
        (w, h) = (w / 2, h / 2);
    }
    tex.create_view(&Default::default())
}

/// Retrato y logotipos de los créditos.
fn pictures(device: &wgpu::Device, queue: &wgpu::Queue) -> anyhow::Result<wgpu::TextureView> {
    let (w, h, px) = decode_figure(crate::credits::PICTURES)?;
    let tex = texture(device, TexSpec { label: "creditos", size: (w as u32, h as u32, 1), format: wgpu::TextureFormat::Rgba8UnormSrgb, mips: 4, usage: SAMPLED });
    upload_mips(queue, &tex, px, (w, h), 4);
    Ok(tex.create_view(&Default::default()))
}

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, out_format: wgpu::TextureFormat, width: u32, height: u32, proj: Projection) -> anyhow::Result<Self> {
        use wgpu::{AddressMode::*, TextureViewDimension as Dim};

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lut_samp = sampler(device, Repeat, ClampToEdge);
        let clamp_samp = sampler(device, ClampToEdge, ClampToEdge);
        let rep_samp = sampler(device, Repeat, Repeat);

        // Grupo 0 de los pases que leen la atmósfera. El pase que genera la
        // LUT de cielo usa una variante sin ella (no puede leer lo que escribe).
        let lut_layout = layout(device, "lut", &[l_uniform(0), l_tex(1, Dim::D2, false), l_samp(3)]);
        let scene_layout = layout(device, "escena", &[l_uniform(0), l_tex(1, Dim::D2, false), l_tex(2, Dim::D2, false), l_samp(3), l_tex(4, Dim::D2, false), l_samp(5)]);
        let layouts = Layouts {
            single: layout(device, "una textura", &[l_tex(0, Dim::D2, false), l_samp(1)]),
            orbs: layout(device, "astros", &[l_tex(0, Dim::D2, false), l_samp(1), l_tex(2, Dim::D2, false)]),
            clouds: layout(device, "nubes", &[l_tex(0, Dim::D3, false), l_tex(1, Dim::D3, false), l_tex(2, Dim::D2, true)]),
            post: layout(device, "post", &[l_tex(0, Dim::D2, false), l_tex(1, Dim::D2, false), l_samp(2)]),
        };

        let trans_view = texture(device, TexSpec { label: "transmitancia", size: (256, 64, 1), format: HDR_FORMAT, mips: 1, usage: RT })
            .create_view(&Default::default());
        let skyview_view = texture(device, TexSpec { label: "cielo", size: (256, 128, 1), format: HDR_FORMAT, mips: 1, usage: RT })
            .create_view(&Default::default());

        let noise2d = texture(device, TexSpec { label: "ruido 2D", size: (noise::TILE2D_SIZE, noise::TILE2D_SIZE, 1), format: wgpu::TextureFormat::Rgba8Unorm, mips: 1, usage: SAMPLED });
        upload(queue, &noise2d, 0, (noise::TILE2D_SIZE, noise::TILE2D_SIZE, 1), 4, &noise::tile2d());
        let noise2d_view = noise2d.create_view(&Default::default());

        let g = globals_buf.as_entire_binding();
        let lut_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lut"),
            layout: &lut_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: g.clone() },
                wgpu::BindGroupEntry { binding: 1, resource: tex_view(&trans_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&lut_samp) },
            ],
        });
        let scene_bind = bind(device, "escena", &scene_layout, &[
            g,
            tex_view(&trans_view),
            tex_view(&skyview_view),
            wgpu::BindingResource::Sampler(&lut_samp),
            tex_view(&noise2d_view),
            wgpu::BindingResource::Sampler(&rep_samp),
        ]);

        let moon_view = moon_texture(device, queue)?;
        let earth_tex = texture(device, TexSpec { label: "Tierra", size: (1024, 512, 1), format: wgpu::TextureFormat::Rgba8Unorm, mips: 1, usage: SAMPLED });
        // Mientras llega el mapa, un océano.
        upload(queue, &earth_tex, 0, (1024, 512, 1), 4, &[26u8, 48, 77, 0].repeat(1024 * 512));
        let (globe_tx, globe) = std::sync::mpsc::channel();
        std::thread::spawn(move || match crate::terrain::build::globe() {
            Ok(px) => drop(globe_tx.send(px)),
            Err(e) => log::debug!("sin mapa de la Tierra entera: {e:#}"),
        });
        let moon_bind = bind(device, "luna", &layouts.orbs, &[tex_view(&moon_view), wgpu::BindingResource::Sampler(&rep_samp), tex_view(&earth_tex.create_view(&Default::default()))]);

        // Ruido 3D de nubes.
        let t0 = std::time::Instant::now();
        let nb = noise::BASE_SIZE;
        let base_tex = texture(device, TexSpec { label: "ruido base", size: (nb, nb, nb), format: wgpu::TextureFormat::Rgba8Unorm, mips: 1, usage: SAMPLED });
        upload(queue, &base_tex, 0, (nb, nb, nb), 4, &noise::cloud_base());
        let nd = noise::DETAIL_SIZE;
        let detail_tex = texture(device, TexSpec { label: "ruido fino", size: (nd, nd, nd), format: wgpu::TextureFormat::R8Unorm, mips: 1, usage: SAMPLED });
        upload(queue, &detail_tex, 0, (nd, nd, nd), 1, &noise::cloud_detail());
        log::info!("ruido de nubes generado en {:.0} ms", t0.elapsed().as_secs_f32() * 1000.0);
        let noise_base = base_tex.create_view(&Default::default());
        let noise_detail = detail_tex.create_view(&Default::default());

        let m_trans = shader(device, "lut_trans", include_str!("shaders/lut_trans.wgsl"), true);
        let m_skyview = shader(device, "lut_sky", include_str!("shaders/lut_sky.wgsl"), true);
        let m_sky = shader(device, "sky", include_str!("shaders/sky.wgsl"), true);
        let m_stars = shader(device, "stars", include_str!("shaders/stars.wgsl"), true);
        let m_clouds = shader(device, "clouds", include_str!("shaders/clouds.wgsl"), true);
        let m_post = shader(device, "post", include_str!("shaders/post.wgsl"), true);
        let m_comp = shader(device, "cloud_comp", include_str!("shaders/cloud_comp.wgsl"), false);
        let m_bloom = shader(device, "bloom", include_str!("shaders/bloom.wgsl"), false);

        use wgpu::CompareFunction::GreaterEqual;
        let trans_pipeline = pipeline(device, fullscreen("lut_trans", &[], &m_trans, HDR_FORMAT));
        let skyview_pipeline = pipeline(device, fullscreen("lut_sky", &[&lut_layout], &m_skyview, HDR_FORMAT));
        let sky_pipeline = pipeline(device, PipeSpec { depth: Some((false, GreaterEqual)), ..fullscreen("sky", &[&scene_layout, &layouts.orbs], &m_sky, HDR_FORMAT) });
        let star_attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32, 2 => Float32x3];
        let stars_pipeline = pipeline(device, PipeSpec {
            depth: Some((false, GreaterEqual)),
            blend: Some(ADDITIVE),
            buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 28, step_mode: wgpu::VertexStepMode::Instance, attributes: &star_attrs })],
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..fullscreen("stars", &[&scene_layout], &m_stars, HDR_FORMAT)
        });
        let clouds_pipeline = pipeline(device, fullscreen("clouds", &[&scene_layout, &layouts.clouds], &m_clouds, HDR_FORMAT));
        let cloud_comp_pipeline = pipeline(device, PipeSpec { blend: Some(OVER_TRANSMITTANCE), ..fullscreen("cloud_comp", &[&layouts.single], &m_comp, HDR_FORMAT) });
        let bloom_down_pipeline = pipeline(device, PipeSpec { fs: "down", ..fullscreen("bloom_down", &[&layouts.single], &m_bloom, HDR_FORMAT) });
        let bloom_up_pipeline = pipeline(device, PipeSpec { fs: "up", blend: Some(ADDITIVE), ..fullscreen("bloom_up", &[&layouts.single], &m_bloom, HDR_FORMAT) });
        let post_pipeline = pipeline(device, fullscreen("post", &[&scene_layout, &layouts.post], &m_post, out_format));

        // La transmitancia no cambia: se calcula una vez.
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = color_pass(&mut encoder, "lut_trans", &trans_view, CLEAR, None);
            pass.set_pipeline(&trans_pipeline);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);

        let star_bytes = include_bytes!("../assets/stars.bin");
        let stars_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("estrellas"),
            contents: star_bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let m_hud = shader(device, "hud", include_str!("shaders/hud.wgsl"), false);
        let hud_pipeline = pipeline(device, PipeSpec {
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<crate::hud::HudVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4, 2 => Float32x2],
            })],
            ..fullscreen("hud", &[&layouts.orbs], &m_hud, out_format)
        });
        let hud_bind = bind(device, "letras", &layouts.orbs, &[tex_view(&letters(device, queue)), wgpu::BindingResource::Sampler(&clamp_samp), tex_view(&pictures(device, queue)?)]);
        let hud_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("letrero"),
            size: (HUD_MAX * std::mem::size_of::<crate::hud::HudVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let terrain = Terrain::new(device, &scene_layout, proj);
        let team = Team::new(device, queue, &scene_layout);
        let ufos = Ufos::new(device, &scene_layout);
        let town = Town::new(device, queue, &scene_layout, proj);

        let targets = Self::make_targets(device, &layouts, &clamp_samp, &noise_base, &noise_detail, width, height);
        Ok(Self {
            width,
            height,
            globals_buf,
            lut_bind,
            scene_bind,
            moon_bind,
            earth_tex,
            globe,
            outer: false,
            layouts,
            clamp_samp,
            noise_base,
            noise_detail,
            skyview_view,
            skyview_pipeline,
            sky_pipeline,
            stars_pipeline,
            clouds_pipeline,
            cloud_comp_pipeline,
            bloom_down_pipeline,
            bloom_up_pipeline,
            post_pipeline,
            targets,
            stars_buf,
            star_count: (star_bytes.len() / 28) as u32,
            scene_layout,
            hud_pipeline,
            hud_buf,
            hud_bind,
            hud_count: 0,
            climate: (400.0, 0.0),
            terrain,
            team,
            ufos,
            town,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn make_targets(
        device: &wgpu::Device,
        layouts: &Layouts,
        clamp_samp: &wgpu::Sampler,
        noise_base: &wgpu::TextureView,
        noise_detail: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Targets {
        let samp = || wgpu::BindingResource::Sampler(clamp_samp);
        let hdr_view = texture(device, TexSpec { label: "hdr", size: (width, height, 1), format: HDR_FORMAT, mips: 1, usage: RT })
            .create_view(&Default::default());
        let depth_view = texture(device, TexSpec { label: "profundidad", size: (width, height, 1), format: DEPTH_FORMAT, mips: 1, usage: RT })
            .create_view(&Default::default());
        let half = ((width / 2).max(64), (height / 2).max(64));
        let cloud_view = texture(device, TexSpec { label: "nubes", size: (half.0, half.1, 1), format: HDR_FORMAT, mips: 1, usage: RT })
            .create_view(&Default::default());
        let bloom_tex = texture(device, TexSpec { label: "bloom", size: (half.0, half.1, 1), format: HDR_FORMAT, mips: BLOOM_LEVELS, usage: RT });
        let bloom_views: Vec<_> = (0..BLOOM_LEVELS)
            .map(|m| {
                bloom_tex.create_view(&wgpu::TextureViewDescriptor { base_mip_level: m, mip_level_count: Some(1), ..Default::default() })
            })
            .collect();

        let clouds_bind = bind(device, "nubes", &layouts.clouds, &[
            tex_view(noise_base),
            tex_view(noise_detail),
            tex_view(&depth_view),
        ]);
        let cloud_comp_bind = bind(device, "nubes comp", &layouts.single, &[tex_view(&cloud_view), samp()]);
        let mut bloom_down_binds = vec![bind(device, "bloom", &layouts.single, &[tex_view(&hdr_view), samp()])];
        for v in &bloom_views[..bloom_views.len() - 1] {
            bloom_down_binds.push(bind(device, "bloom", &layouts.single, &[tex_view(v), samp()]));
        }
        let bloom_up_binds = bloom_views[1..].iter().map(|v| bind(device, "bloom", &layouts.single, &[tex_view(v), samp()])).collect();
        let post_bind = bind(device, "post", &layouts.post, &[tex_view(&hdr_view), tex_view(&bloom_views[0]), samp()]);
        Targets { hdr_view, depth_view, cloud_view, bloom_views, clouds_bind, cloud_comp_bind, bloom_down_binds, bloom_up_binds, post_bind }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if (width, height) != (self.width, self.height) && width > 0 && height > 0 {
            self.width = width;
            self.height = height;
            self.targets = Self::make_targets(
                device, &self.layouts, &self.clamp_samp, &self.noise_base, &self.noise_detail, width, height,
            );
        }
    }

    /// Faltó memoria: rehacer las imágenes de pantalla y cargar menos mundo.
    pub fn squeeze(&mut self) {
        (self.width, self.height) = (0, 0);
        self.town.budget.tighten();
    }

    /// Cambia el origen del mundo: terreno y poblaciones empiezan de cero allí.
    pub fn relocate(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, proj: Projection) {
        self.terrain = Terrain::new(device, &self.scene_layout, proj);
        self.town = Town::new(device, queue, &self.scene_layout, proj);
    }

    /// Geometría del letrero para el próximo cuadro.
    pub fn set_hud(&mut self, queue: &wgpu::Queue, verts: &[crate::hud::HudVertex]) {
        let verts = &verts[..verts.len().min(HUD_MAX)];
        self.hud_count = verts.len() as u32;
        if !verts.is_empty() {
            queue.write_buffer(&self.hud_buf, 0, bytemuck::cast_slice(verts));
        }
    }

    /// Avanza la animación del tiro. `quality` elige el detalle de los animales.
    pub fn animate(&mut self, queue: &wgpu::Queue, camera: &Camera, sleigh: &SleighPose, dt: f32, time: f32, quality: f32) {
        self.team.update(queue, camera.pos, sleigh, dt, time, quality);
        self.town.animate(queue, camera.pos, self.team.visible.then_some(sleigh), dt, time);
    }

    /// Avanza la carga del terreno para la posición actual de la cámara.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, camera: &Camera) {
        if let Ok(px) = self.globe.try_recv() {
            upload(queue, &self.earth_tex, 0, (1024, 512, 1), 4, &px);
        }
        if self.outer {
            return;
        }
        let aspect = self.width as f32 / self.height as f32;
        self.terrain.update(device, queue, camera.pos, camera.view_proj_relative(aspect));
        if std::mem::take(&mut self.terrain.starved) {
            self.town.budget.tighten();
        }
        self.town.update(device, queue, camera.pos, camera.view_proj_relative(aspect));
    }

    /// Bloquea hasta que todo el terreno visible está cargado (render offline).
    pub fn settle(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, camera: &Camera) {
        loop {
            self.update(device, queue, camera);
            if self.terrain.loading() == 0 && self.town.loading() == 0 {
                break;
            }
            // Entregar lo subido y esperar a la GPU para liberar la memoria de
            // paso: si no, una GPU lenta la acumula hasta agotarla.
            queue.submit([]);
            if let Err(e) = device.poll(wgpu::PollType::wait_indefinitely()) {
                log::warn!("esperando a la GPU: {e}");
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        out_view: &wgpu::TextureView,
        camera: &Camera,
        frame: &FrameParams,
    ) {
        let aspect = self.width as f32 / self.height as f32;
        let view_proj: Mat4 = camera.view_proj_relative(aspect);
        let px_per_rad = self.height as f32 / (2.0 * (camera.fov_y * 0.5).tan());
        let h = frame.heavens;
        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            equ_to_world: Mat4::from_mat3(frame.sky.equ_to_world).to_cols_array_2d(),
            cam_pos: camera.pos.as_vec3().extend(frame.time).to_array(),
            moon_dir: frame.sky.moon_dir.normalize().extend(frame.exposure).to_array(),
            sun_dir: frame.sky.sun_dir.normalize().extend(0.0).to_array(),
            resolution: [self.width as f32, self.height as f32, frame.cloud_cover, frame.cloud_steps as f32],
            wind: [frame.wind.x, frame.wind.y, frame.frame as f32, px_per_rad],
            cloud: [frame.cloud_layer.0, frame.cloud_layer.1, self.climate.0, self.climate.1],
            world: [if h.world == World::Moon { MOON_RADIUS_M } else { EARTH_RADIUS } as f32, h.world.code(), h.space, h.fade],
            orb: h.orb.extend(h.orb_dist).to_array(),
            planet: h.planet.extend(0.0).to_array(),
            site: [h.lat, h.lon, h.aurora, 0.0],
            guide: h.guide.to_array(),
        };
        queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));
        let t = &self.targets;

        {
            let mut pass = color_pass(encoder, "lut_sky", &self.skyview_view, CLEAR, None);
            pass.set_bind_group(0, &self.lut_bind, &[]);
            pass.set_pipeline(&self.skyview_pipeline);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = color_pass(encoder, "escena", &t.hdr_view, CLEAR, Some(&t.depth_view));
            pass.set_bind_group(0, &self.scene_bind, &[]);
            // De cerca a lejos, y el cielo solo donde nada lo tapa.
            self.team.draw(&mut pass);
            self.ufos.draw(&mut pass);
            if !self.outer {
                self.town.draw(&mut pass);
                self.terrain.draw(&mut pass);
            }
            pass.set_bind_group(1, &self.moon_bind, &[]);
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.stars_pipeline);
            pass.set_vertex_buffer(0, self.stars_buf.slice(..));
            pass.draw(0..4, 0..self.star_count);
            if !self.outer {
                self.town.draw_effects(&mut pass);
            }
            self.ufos.draw_soft(&mut pass);
            self.team.draw_panel(&mut pass);
        }
        {
            let mut pass = color_pass(encoder, "nubes", &t.cloud_view, CLEAR, None);
            pass.set_bind_group(0, &self.scene_bind, &[]);
            pass.set_bind_group(1, &t.clouds_bind, &[]);
            pass.set_pipeline(&self.clouds_pipeline);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = color_pass(encoder, "nubes comp", &t.hdr_view, wgpu::LoadOp::Load, None);
            pass.set_bind_group(0, &t.cloud_comp_bind, &[]);
            pass.set_pipeline(&self.cloud_comp_pipeline);
            pass.draw(0..3, 0..1);
        }
        for (i, src) in t.bloom_down_binds.iter().enumerate() {
            let mut pass = color_pass(encoder, "bloom down", &t.bloom_views[i], CLEAR, None);
            pass.set_bind_group(0, src, &[]);
            pass.set_pipeline(&self.bloom_down_pipeline);
            pass.draw(0..3, 0..1);
        }
        for (i, src) in t.bloom_up_binds.iter().enumerate().rev() {
            let mut pass = color_pass(encoder, "bloom up", &t.bloom_views[i], wgpu::LoadOp::Load, None);
            pass.set_bind_group(0, src, &[]);
            pass.set_pipeline(&self.bloom_up_pipeline);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = color_pass(encoder, "post", out_view, CLEAR, None);
            pass.set_bind_group(0, &self.scene_bind, &[]);
            pass.set_bind_group(1, &t.post_bind, &[]);
            pass.set_pipeline(&self.post_pipeline);
            pass.draw(0..3, 0..1);
            if self.hud_count > 0 {
                pass.set_pipeline(&self.hud_pipeline);
                pass.set_bind_group(0, &self.hud_bind, &[]);
                pass.set_vertex_buffer(0, self.hud_buf.slice(..));
                pass.draw(0..self.hud_count, 0..1);
            }
        }
    }
}
