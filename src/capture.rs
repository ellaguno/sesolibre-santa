//! Render offline: sin ventana, a paso de tiempo fijo, un PNG por cuadro.
//! Es determinista, así que el mismo comando produce siempre el mismo video.

use std::{fs::File, io::BufWriter, path::Path};

use anyhow::{Context, Result};

use crate::{
    flight::{self, Controls},
    game::Game,
    geo::Projection,
    renderer::{FrameParams, Renderer},
    Settings, Start,
};

const OUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub struct Job<'a> {
    pub dir: &'a str,
    /// Si se da, los cuadros van directos a ffmpeg y sale este archivo.
    pub video: Option<&'a str>,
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
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, OUT_FORMAT, width, height, Projection::of(job.start.world, set.lat, set.lon))?;
    renderer.team.visible = job.start.show_team;
    renderer.team.patient = true;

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
        renderer.settle(&gpu.device, &gpu.queue, &flight::camera(&flight::sleigh_at(eye, look), job.start.view, (0.0, 0.0), job.start.fov, job.start.animal.mounted()));
        eye.y += renderer.terrain.height_at(eye.x, eye.z).unwrap_or(0.0) as f64 - 2000.0;
        look.y += renderer.terrain.height_at(look.x, look.z).unwrap_or(0.0) as f64;
        start_pose = Some(flight::sleigh_at(eye, look));
    }
    let mut game = Game::new(set.clone(), &Start { sleigh: start_pose, goto: None, script: Vec::new(), ..*job.start });
    if let Some(name) = &job.start.goto {
        anyhow::ensure!(game.jump_to(name), "destino desconocido: {name}");
    }
    let dt = 1.0 / fps as f32;
    let mut pixels = vec![0u8; (row * height) as usize];
    let started = std::time::Instant::now();
    // Medición: se descartan los primeros cuadros, que cargan el mundo.
    const WARMUP: u32 = 30;
    let mut spent = [0.0f64; 3];
    let mut measured = started;
    let silent_video = Path::new(dir).join("video.mp4");
    let mut encoder_proc = match job.video.filter(|_| !job.bench) {
        Some(_) => Some(
            std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{width}x{height}"), "-r", &fps.to_string(), "-i", "-"])
                .args(["-c:v", "libx264", "-crf", "17", "-preset", "medium", "-pix_fmt", "yuv420p"])
                .arg(&silent_video)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .context("no se pudo ejecutar ffmpeg; instálelo o use --capture DIR")?,
        ),
        None => None,
    };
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
        if i == WARMUP.min(frames - 1) {
            spent = [0.0; 3];
            measured = std::time::Instant::now();
        }
        let t0 = std::time::Instant::now();
        for (_, what) in job.start.script.iter().filter(|(at, _)| (at * fps as f32).round() as u32 == i) {
            anyhow::ensure!(game.act(what), "acción de guion desconocida: {what}");
        }
        let camera = game.step(&gpu.device, &gpu.queue, &mut renderer, &Controls::default(), dt, time, true);
        let t1 = std::time::Instant::now();
        if std::env::var_os("TRINEO_VIAJE").is_some() && i % (fps / 2) == 0 {
            let p = game.flight.pose;
            println!("{time:.1} {:.0} {:.0} {:.2} {:.2} {:.2}", p.pos.y, p.speed, p.yaw, p.pitch, p.roll);
        }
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
        let sky = game.sky(time);
        let heavens = game.heavens(time);
        let frame = FrameParams {
            time,
            frame: i,
            sky: &sky,
            exposure: set.exposure,
            cloud_cover: set.cloud_cover,
            cloud_steps: job.cloud_steps,
            wind: set.wind * time,
            heavens: &heavens,
            cloud_layer: (set.cloud_base, set.cloud_base + 1400.0),
        };
        let t2 = std::time::Instant::now();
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

        let t3 = std::time::Instant::now();
        spent[0] += (t1 - t0).as_secs_f64();
        spent[1] += (t2 - t1).as_secs_f64();
        spent[2] += (t3 - t2).as_secs_f64();
        if job.bench {
            continue;
        }
        if let Some(p) = encoder_proc.as_mut() {
            use std::io::Write;
            p.stdin.as_mut().context("ffmpeg sin entrada")?.write_all(&pixels).context("ffmpeg dejó de aceptar cuadros")?;
            if i % (fps * 5) == 0 || i + 1 == frames {
                log::info!("{:.0} de {:.0} s", (i + 1) as f32 / fps as f32, frames as f32 / fps as f32);
            }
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
    log::info!("memoria gráfica: terreno {} MB, poblaciones {} MB", renderer.terrain.budget.used >> 20, renderer.town.budget.used >> 20);
    log::info!("último cuadro: {tiles} teselas, {trees} árboles; poblaciones: {towns} teselas, {buildings} edificios, {lights} luces, {} coches, {} regalos entregados", renderer.town.life.cars, game.delivered(&renderer));
    if job.bench {
        let n = (frames - WARMUP.min(frames - 1)) as f64;
        let ms = |v: f64| v * 1000.0 / n;
        println!(
            "{:.2} ms por cuadro ({width}x{height}, {} pasos de nube): mundo y vuelo {:.2}, animación {:.2}, dibujo y lectura {:.2}; carga inicial {:.1} s",
            ms(measured.elapsed().as_secs_f64()),
            job.cloud_steps,
            ms(spent[0]),
            ms(spent[1]),
            ms(spent[2]),
            (measured - started).as_secs_f64()
        );
        return Ok(());
    }
    if let (Some(mut p), Some(out)) = (encoder_proc, job.video) {
        drop(p.stdin.take());
        anyhow::ensure!(p.wait()?.success(), "ffmpeg falló al codificar el video");
        if engine.is_some() {
            let wav = Path::new(dir).join("audio.wav");
            crate::audio::write_wav(&wav, AUDIO_RATE, &sound)?;
            let ok = std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&silent_video)
                .arg("-i")
                .arg(&wav)
                .args(["-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-shortest", "-movflags", "+faststart", out])
                .status()?
                .success();
            anyhow::ensure!(ok, "ffmpeg falló al unir el sonido");
        } else {
            std::fs::copy(&silent_video, out)?;
        }
        let _ = std::fs::remove_dir_all(dir);
        println!("{out}: {:.1} s a {fps} cuadros por segundo, {width}x{height}", frames as f32 / fps as f32);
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

pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> Result<()> {
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    enc.write_header()?.write_image_data(rgba)?;
    Ok(())
}
