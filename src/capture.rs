//! Render offline: sin ventana, a paso de tiempo fijo, un PNG por cuadro.
//! Es determinista, así que el mismo comando produce siempre el mismo video.

use std::{fs::File, io::BufWriter, path::Path};

use anyhow::{Context, Result};

use crate::{
    flight::{self, Controls},
    renderer::{FrameParams, Renderer},
    Settings, Start,
};

const OUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Job<'a> {
    pub dir: &'a str,
    pub frames: u32,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub cloud_steps: u32,
    /// Multiplica las capas de pelo de los renos.
    pub fur_quality: f32,
    /// Mide tiempo por cuadro sin escribir archivos.
    pub bench: bool,
    pub start: &'a Start,
    pub settings: &'a Settings,
}

pub fn run(job: &Job) -> Result<()> {
    let Job { dir, frames, fps, width, height, .. } = *job;
    std::fs::create_dir_all(dir)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let (_adapter, gpu) = pollster::block_on(crate::request_gpu(&instance, None))?;
    let set = job.settings;
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, OUT_FORMAT, width, height, set.lat, set.lon)?;
    renderer.team.visible = job.start.show_team;

    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("captura"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OUT_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let target_view = target.create_view(&Default::default());

    // Las copias a buffer exigen filas alineadas a 256 bytes.
    let row = width * 4;
    let padded_row = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("lectura"),
        size: (padded_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    // Con --pos el trineo se queda en su sitio (los renos siguen galopando);
    // sin él, vuela un recorrido de prueba con curvas suaves.
    let scripted = job.start.sleigh.is_none();
    let mut sleigh = job.start.sleigh.unwrap_or_else(|| flight::start(glam::DVec3::new(0.0, 1500.0, 0.0), 1.22, 0.0));
    if let Some((mut eye, mut look)) = job.start.above_ground {
        // Cargar la zona para conocer el relieve y recolocar sobre él.
        eye.y += 2000.0;
        renderer.settle(&gpu.device, &gpu.queue, &flight::camera(&flight::sleigh_at(eye, look), job.start.view, (0.0, 0.0), job.start.fov));
        eye.y += renderer.terrain.height_at(eye.x, eye.z).unwrap_or(0.0) as f64 - 2000.0;
        look.y += renderer.terrain.height_at(look.x, look.z).unwrap_or(0.0) as f64;
        sleigh = flight::sleigh_at(eye, look);
    }
    let dt = 1.0 / fps as f32;
    let mut pixels = vec![0u8; (row * height) as usize];
    let started = std::time::Instant::now();
    for i in 0..frames {
        let time = i as f32 * dt;
        if scripted {
            if i == 0 {
                // Primero cargar el terreno de la zona para conocer su altura.
                renderer.settle(&gpu.device, &gpu.queue, &flight::camera(&sleigh, job.start.view, (0.0, 0.0), job.start.fov));
                sleigh.pos.y = renderer.terrain.height_at(sleigh.pos.x, sleigh.pos.z).unwrap_or(600.0) as f64 + job.start.altitude;
            }
            let (from, yaw) = (sleigh.pos, sleigh.yaw);
            let terrain = &renderer.terrain;
            let ground = |d: f32| {
                let p = from + glam::DVec3::new(yaw.sin() as f64, 0.0, -yaw.cos() as f64) * d as f64;
                terrain.height_at(p.x, p.z)
            };
            // Mantener unos 380 m sobre el terreno que viene por delante.
            let ahead = [0.0, 500.0, 1200.0].into_iter().filter_map(ground).fold(0.0f32, f32::max);
            let want = ahead as f64 + job.start.altitude;
            let controls = Controls {
                turn: 0.55 * (time * 0.33).sin(),
                climb: (((want - sleigh.pos.y) / 220.0) as f32 - sleigh.pitch * 2.5).clamp(-1.0, 1.0),
                ..Default::default()
            };
            flight::update(&mut sleigh, &controls, dt, ground(0.0));
        }
        let camera = flight::camera(&sleigh, job.start.view, (0.0, 0.0), job.start.fov);
        renderer.settle(&gpu.device, &gpu.queue, &camera);
        renderer.animate(&gpu.queue, &camera, &sleigh, dt, time, job.fur_quality);

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let sky = set.sky(time);
        let frame = FrameParams {
            time,
            frame: i,
            sky: &sky,
            exposure: set.exposure,
            cloud_cover: set.cloud_cover,
            cloud_steps: job.cloud_steps,
            wind: set.wind * time,
            moon_scale: set.moon_scale,
            cloud_layer: (set.cloud_base, set.cloud_base + 1400.0),
        };
        renderer.render(&gpu.queue, &mut encoder, &target_view, &camera, &frame);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded_row), rows_per_image: None },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([encoder.finish()]);

        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("no se pudo mapear el buffer de lectura"));
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        {
            let data = slice.get_mapped_range()?;
            for y in 0..height as usize {
                let src = y * padded_row as usize;
                pixels[y * row as usize..(y + 1) * row as usize].copy_from_slice(&data[src..src + row as usize]);
            }
        }
        readback.unmap();

        if job.bench {
            continue;
        }
        let path = Path::new(dir).join(format!("cuadro_{i:05}.png"));
        write_png(&path, width, height, &pixels).with_context(|| format!("al escribir {}", path.display()))?;
        if i % 30 == 0 || i + 1 == frames {
            log::info!("cuadro {}/{}", i + 1, frames);
        }
    }
    let (tiles, trees) = renderer.terrain.stats();
    let (towns, buildings, lights) = renderer.town.stats();
    log::info!("último cuadro: {tiles} teselas, {trees} árboles; poblaciones: {towns} teselas, {buildings} edificios, {lights} luces, {} coches, {} regalos entregados", renderer.town.life.cars, renderer.town.life.delivered);
    if job.bench {
        println!(
            "{:.2} ms por cuadro ({width}x{height}, {} pasos de nube, incluye lectura a CPU)",
            started.elapsed().as_secs_f64() * 1000.0 / frames as f64,
            job.cloud_steps
        );
        return Ok(());
    }
    println!("{frames} cuadros en {dir}. Para unirlos:\n  ffmpeg -framerate {fps} -i {dir}/cuadro_%05d.png -c:v libx264 -crf 16 -pix_fmt yuv420p salida.mp4");
    Ok(())
}

fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()?.write_image_data(rgba)?;
    Ok(())
}
