//! Salida de audio en vivo. El motor se prepara en otro hilo (decodificar las
//! muestras tarda un momento) y empieza a sonar cuando está listo.

use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::{Engine, Scene};

pub struct Shared {
    pub engine: Option<Engine>,
    pub scene: Scene,
}

pub struct Output {
    pub shared: Arc<Mutex<Shared>>,
    _stream: cpal::Stream,
}

impl Output {
    pub fn start(song: usize, music: bool, volume: f32) -> Result<Self> {
        let device = cpal::default_host().default_output_device().context("no hay dispositivo de salida de audio")?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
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

        let for_stream = shared.clone();
        let mut stereo: Vec<f32> = Vec::new();
        let mut fill = move |frames: usize| -> Vec<f32> {
            stereo.clear();
            stereo.resize(frames * 2, 0.0);
            if let Ok(mut s) = for_stream.lock() {
                let scene = s.scene;
                if let Some(e) = s.engine.as_mut() {
                    e.render(&mut stereo, &scene);
                }
            }
            std::mem::take(&mut stereo)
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
