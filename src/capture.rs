//! Render offline: sin ventana, a paso de tiempo fijo, un PNG por cuadro.
//! Es determinista, así que el mismo comando produce siempre el mismo video.

use std::{fs::File, io::BufWriter, path::Path};

use anyhow::{Context, Result};

use crate::{
    flight::{self, Controls},
    game::Game,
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

    // Con --pos y sin rutina el trineo se queda en su sitio (los renos siguen
    // galopando); si no, vuela el piloto automático.
    let mut start_pose = job.start.sleigh;
    if let Some((mut eye, mut look)) = job.start.above_ground {
        // Cargar la zona para conocer el relieve y recolocar sobre él.
        eye.y += 2000.0;
        renderer.settle(&gpu.device, &gpu.queue, &flight::camera(&flight::sleigh_at(eye, look), job.start.view, (0.0, 0.0), job.start.fov));
        eye.y += renderer.terrain.height_at(eye.x, eye.z).unwrap_or(0.0) as f64 - 2000.0;
        look.y += renderer.terrain.height_at(look.x, look.z).unwrap_or(0.0) as f64;
        start_pose = Some(flight::sleigh_at(eye, look));
    }
    let mut game = Game::new(set.clone(), &Start { sleigh: start_pose, goto: None, ..*job.start });
    if let Some(name) = &job.start.goto {
        anyhow::ensure!(game.jump_to(name), "destino desconocido: {name}");
    }
    let dt = 1.0 / fps as f32;
    let mut pixels = vec![0u8; (row * height) as usize];
    let started = std::time::Instant::now();
    let mut last_label = "";
    const AUDIO_RATE: u32 = 48_000;
    let mut engine = if job.start.audio && !job.bench { Some(crate::audio::Engine::new(AUDIO_RATE as f32, job.start.song)?) } else { None };
    if let Some(e) = engine.as_mut() {
        e.music = job.start.music;
        e.volume = job.start.volume;
    }
    let mut sound: Vec<f32> = Vec::new();
    for i in 0..frames {
        let time = i as f32 * dt;
        let camera = game.step(&gpu.device, &gpu.queue, &mut renderer, &Controls::default(), dt, time, true);
        if !game.frozen && game.pilot.label() != last_label {
            last_label = game.pilot.label();
            let p = game.flight.pose;
            log::info!("t={time:.1}s {last_label}: altitud {:.0} m, suelo {:.0} m, {:.0} km/h", p.pos.y, game.flight.agl.unwrap_or(-1.0), p.speed * 3.6);
        }
        if job.start.menu {
            game.open_menu();
        }
        let sleigh = game.flight.pose;
        let set = &game.settings;
        renderer.animate(&gpu.queue, &camera, &sleigh, dt, time, job.fur_quality);
        if let Some(e) = engine.as_mut() {
            // Las muestras de audio que corresponden exactamente a este cuadro.
            let upto = ((i as u64 + 1) * AUDIO_RATE as u64 / fps as u64) as usize * 2;
            let from = sound.len();
            sound.resize(upto, 0.0);
            e.render(&mut sound[from..], &game.scene(&renderer));
        }
        let hud = game.hud(width, height, &renderer);
        renderer.set_hud(&gpu.queue, &hud);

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
    log::info!("último cuadro: {tiles} teselas, {trees} árboles; poblaciones: {towns} teselas, {buildings} edificios, {lights} luces, {} coches, {} regalos entregados", renderer.town.life.cars, game.delivered(&renderer));
    if job.bench {
        println!(
            "{:.2} ms por cuadro ({width}x{height}, {} pasos de nube, incluye lectura a CPU)",
            started.elapsed().as_secs_f64() * 1000.0 / frames as f64,
            job.cloud_steps
        );
        return Ok(());
    }
    if engine.is_some() {
        crate::audio::write_wav(&Path::new(dir).join("audio.wav"), AUDIO_RATE, &sound)?;
        println!("{frames} cuadros y audio.wav en {dir}. Para unirlos:\n  ffmpeg -framerate {fps} -i {dir}/cuadro_%05d.png -i {dir}/audio.wav -c:v libx264 -crf 16 -pix_fmt yuv420p -c:a aac -b:a 192k -shortest salida.mp4");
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
