//! Salida de audio en vivo. El motor se prepara en otro hilo (decodificar las
//! muestras tarda un momento) y empieza a sonar cuando está listo.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::{Engine, Scene};

pub struct Shared {
    pub engine: Option<Engine>,
    pub scene: Scene,
}

/// Segundos de música calculados por adelantado: si la máquina se ocupa en otra
/// cosa un momento, no se oye.
const AHEAD: f32 = 0.12;
/// Cuadros por tanda.
const CHUNK: usize = 512;

pub struct Output {
    pub shared: Arc<Mutex<Shared>>,
    _stream: cpal::Stream,
}

impl Output {
    pub fn start(song: usize, music: bool, volume: f32) -> Result<Self> {
        let device = cpal::default_host().default_output_device().context("no hay dispositivo de salida de audio")?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let range = *supported.buffer_size();
        #[allow(unused_mut)]
        let mut config: cpal::StreamConfig = supported.into();
        // En Linux el tamaño habitual deja muy poco margen.
        #[cfg(target_os = "linux")]
        if let cpal::SupportedBufferSize::Range { min, max } = range {
            if min <= 2048 && max >= 4096 {
                config.buffer_size = cpal::BufferSize::Fixed(2048);
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = range;
        let sr = config.sample_rate as f32;
        let channels = config.channels as usize;
        let shared = Arc::new(Mutex::new(Shared { engine: None, scene: Scene::default() }));

        let loader = shared.clone();
        std::thread::spawn(move || match Engine::new(sr, song) {
            Ok(mut e) => {
                e.music = music;
                e.volume = volume;
                loader.lock().unwrap().engine = Some(e);
            }
            Err(e) => log::warn!("sin música: {e:#}"),
        });

        // Un hilo calcula y la salida solo recoge lo que ya está listo.
        let ring = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        let (from, to) = (Arc::downgrade(&shared), ring.clone());
        std::thread::spawn(move || {
            let mut block = vec![0.0f32; CHUNK * 2];
            let want = ((sr * AHEAD) as usize).max(4096) * 2;
            // Termina cuando se cierra la salida.
            while let Some(shared) = from.upgrade() {
                let mut ready = to.lock().map_or(0, |r| r.len());
                while ready < want {
                    block.fill(0.0);
                    if let Ok(mut s) = shared.lock() {
                        let scene = s.scene;
                        if let Some(e) = s.engine.as_mut() {
                            e.render(&mut block, &scene);
                        }
                    }
                    if let Ok(mut r) = to.lock() {
                        r.extend(&block);
                    }
                    ready += block.len();
                }
                drop(shared);
                std::thread::sleep(Duration::from_millis(8));
            }
        });
        let fill = move |frames: usize| -> Vec<f32> {
            let mut out = vec![0.0; frames * 2];
            if let Ok(mut r) = ring.lock() {
                let n = r.len().min(out.len());
                for (o, s) in out.iter_mut().zip(r.drain(..n)) {
                    *o = s;
                }
            }
            out
        };
        let err = |e| log::warn!("audio: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_output_stream(
                config.clone(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let buf = fill(data.len() / channels);
                    for (frame, s) in data.chunks_mut(channels).zip(buf.chunks(2)) {
                        for (c, o) in frame.iter_mut().enumerate() {
                            *o = if channels == 1 { (s[0] + s[1]) * 0.5 } else if c < 2 { s[c] } else { 0.0 };
                        }
                    }
                },
                err,
                None,
            )?,
            cpal::SampleFormat::I16 => device.build_output_stream(
                config.clone(),
                move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    let buf = fill(data.len() / channels);
                    for (frame, s) in data.chunks_mut(channels).zip(buf.chunks(2)) {
                        for (c, o) in frame.iter_mut().enumerate() {
                            let v = if channels == 1 { (s[0] + s[1]) * 0.5 } else if c < 2 { s[c] } else { 0.0 };
                            *o = (v * 32767.0) as i16;
                        }
                    }
                },
                err,
                None,
            )?,
            other => anyhow::bail!("formato de audio no previsto: {other:?}"),
        };
        stream.play()?;
        log::info!("audio: {} Hz, {} canales", sr, channels);
        Ok(Self { shared, _stream: stream })
    }
}
