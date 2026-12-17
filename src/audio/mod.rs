//! Sonido: sintetizador de muestras, secuenciador de villancicos, sala y
//! ambiente del vuelo. Todo se calcula aquí, muestra a muestra.

mod ambience;
mod bank;
mod files;
pub mod output;
mod reverb;
mod songs;

use ambience::{Ambience, Rng};
use bank::{Bank, Inst};
use reverb::Reverb;
use songs::Arrangement;

/// Lo que el sonido necesita saber del juego.
#[derive(Clone, Copy)]
pub struct Scene {
    /// Velocidad del trineo, m/s.
    pub speed: f32,
    /// 1 en vuelo, 0 posado.
    pub air: f32,
    pub delivered: u32,
    /// Golpes contados y la fuerza del último, 0..1.
    pub hits: u32,
    pub power: f32,
}

impl Default for Scene {
    fn default() -> Self {
        Self { speed: 45.0, air: 1.0, delivered: 0, hits: 0, power: 0.0 }
    }
}

struct Voice {
    inst: Inst,
    sample: usize,
    pos: f64,
    step: f64,
    age: f32,
    /// Segundos hasta que empieza a soltarse.
    hold: f32,
    attack: f32,
    release: f32,
    left: f32,
    right: f32,
    send: f32,
}

pub struct Engine {
    sr: f32,
    bank: Bank,
    voices: Vec<Voice>,
    reverb: Reverb,
    ambience: Ambience,
    rng: Rng,
    song: usize,
    arrangement: Arrangement,
    next: usize,
    clock: f32,
    delivered: u32,
    chime_wait: f32,
    hits: u32,
    /// Golpe sonando: fuerza, segundos desde que pegó y ruido filtrado.
    thud: (f32, f32, f32),
    pub music: bool,
    pub effects: bool,
    pub volume: f32,
}

/// Notas de los avisos de regalo entregado: pentatónica aguda.
const CHIME: [f32; 5] = [84.0, 86.0, 88.0, 91.0, 93.0];

impl Engine {
    pub fn new(sr: f32, song: usize) -> anyhow::Result<Self> {
        let arrangement = songs::arrange(song);
        log::info!("música: {}", arrangement.title);
        Ok(Self {
            sr,
            bank: Bank::load()?,
            voices: Vec::new(),
            reverb: Reverb::new(sr),
            ambience: Ambience::new(sr),
            rng: Rng(0x1234_5678),
            song,
            arrangement,
            next: 0,
            clock: -1.5,
            delivered: 0,
            chime_wait: 0.0,
            hits: 0,
            thud: (0.0, 9.0, 0.0),
            music: true,
            effects: true,
            volume: 1.0,
        })
    }

    /// Pone o quita la música; al volver sigue donde se quedó.
    pub fn set_music(&mut self, on: bool) {
        self.music = on;
        if !on {
            for v in &mut self.voices {
                v.hold = v.hold.min(v.age);
                v.release = v.release.min(0.7);
            }
        }
    }

    fn start(&mut self, inst: Inst, midi: f32, dur: f32, vel: f32, pan: f32) {
        let info = inst.info();
        let (sample, s) = self.bank.pick(inst, midi);
        if self.voices.len() >= 96 {
            self.voices.remove(0);
        }
        let gain = vel * info.gain;
        self.voices.push(Voice {
            inst,
            sample,
            pos: 0.0,
            step: 2f64.powf(((midi - s.note) / 12.0) as f64) * (bank::SAMPLE_RATE / self.sr) as f64,
            age: 0.0,
            hold: dur + info.ring,
            attack: info.attack,
            release: info.release,
            left: gain * (1.0 - pan).min(1.0),
            right: gain * (1.0 + pan).min(1.0),
            send: info.send,
        });
    }

    /// Rellena `out` (estéreo intercalado).
    pub fn render(&mut self, out: &mut [f32], scene: &Scene) {
        let dt = 1.0 / self.sr;
        for block in out.chunks_mut(128) {
            let frames = block.len() / 2;
            let span = frames as f32 * dt;
            // Secuenciador.
            if self.music {
                while self.next < self.arrangement.events.len() && self.arrangement.events[self.next].t < self.clock + span {
                    let e = &self.arrangement.events[self.next];
                    let (inst, midi, dur, vel, pan) = (e.inst, e.midi, e.dur, e.vel, e.pan);
                    self.start(inst, midi, dur, vel, pan);
                    self.next += 1;
                }
                self.clock += span;
                if self.clock > self.arrangement.length {
                    self.song = (self.song + 1) % songs::count();
                    self.arrangement = songs::arrange(self.song);
                    log::info!("música: {}", self.arrangement.title);
                    self.next = 0;
                    self.clock = -1.0;
                }
            }
            // Cada regalo entregado suena como una nota de vibráfono.
            self.chime_wait -= span;
            if scene.delivered < self.delivered {
                self.delivered = scene.delivered;
            }
            if self.effects && scene.delivered > self.delivered && self.chime_wait <= 0.0 {
                self.delivered = scene.delivered;
                self.chime_wait = 0.35;
                let note = CHIME[(self.rng.next() * CHIME.len() as f32) as usize % CHIME.len()];
                let pan = self.rng.noise() * 0.6;
                self.start(Inst::Vibes, note, 0.3, 0.22, pan);
            }

            if scene.hits != self.hits {
                self.hits = scene.hits;
                self.thud = (0.25 + 0.75 * scene.power, 0.0, 0.0);
            }

            let mut dry = [[0.0f32; 2]; 64];
            let mut wet = [0.0f32; 64];
            for v in &mut self.voices {
                let data = &self.bank.sample(v.inst, v.sample).data;
                for i in 0..frames {
                    let p = v.pos as usize;
                    if p + 1 >= data.len() {
                        v.age = f32::MAX;
                        break;
                    }
                    let f = (v.pos - p as f64) as f32;
                    let mut s = data[p] + (data[p + 1] - data[p]) * f;
                    s *= (v.age / v.attack).min(1.0);
                    if v.age > v.hold {
                        let k = 1.0 - (v.age - v.hold) / v.release;
                        if k <= 0.0 {
                            v.age = f32::MAX;
                            break;
                        }
                        s *= k * k;
                    }
                    dry[i][0] += s * v.left;
                    dry[i][1] += s * v.right;
                    wet[i] += s * (v.left + v.right) * 0.5 * v.send;
                    v.pos += v.step;
                    v.age += dt;
                }
            }
            self.voices.retain(|v| v.age != f32::MAX);

            for i in 0..frames {
                let (rl, rr) = self.reverb.process(wet[i] * 0.03);
                let (al, ar) = if self.effects { self.ambience.sample(scene) } else { (0.0, 0.0) };
                // Golpe: un bombo grave y el crujido de la nieve.
                let mut hit = 0.0;
                if self.effects && self.thud.1 < 1.2 {
                    let t = self.thud.1;
                    self.thud.2 += (self.rng.noise() - self.thud.2) * 0.16;
                    let boom = (std::f32::consts::TAU * (42.0 * t + 6.0 * (1.0 - (-18.0 * t).exp()))).sin() * (-7.0 * t).exp();
                    hit = self.thud.0 * (0.75 * boom + 0.9 * self.thud.2 * (-5.0 * t).exp()) * (t * 300.0).min(1.0);
                    self.thud.1 += dt;
                }
                let (al, ar) = (al + hit, ar + hit);
                // Limitador suave: nunca recorta.
                block[i * 2] = (dry[i][0] * 0.30 + rl + al).tanh() * self.volume;
                block[i * 2 + 1] = (dry[i][1] * 0.30 + rr + ar).tanh() * self.volume;
            }
        }
    }

    /// Solo la melodía de una canción con un instrumento, para verificar notas.
    pub fn render_melody(sr: f32, song: usize) -> anyhow::Result<(Vec<f32>, Vec<(f32, f32, f32)>)> {
        let mut e = Self::new(sr, song)?;
        e.music = false;
        e.effects = false;
        let line = songs::melody_line(song);
        let total = line.last().map_or(0.0, |n| n.0 + n.1) + 1.0;
        let mut out = vec![0.0f32; (total * sr) as usize * 2];
        let mut next = 0;
        let scene = Scene::default();
        for (k, block) in out.chunks_mut(128).enumerate() {
            let t = k as f32 * 64.0 / sr;
            while next < line.len() && line[next].0 <= t {
                e.start(Inst::Flute, line[next].2, line[next].1 * 0.9, 0.6, 0.0);
                next += 1;
            }
            e.render(block, &scene);
        }
        Ok((out, line))
    }
}

/// WAV PCM de 16 bits estéreo.
pub fn write_wav(path: &std::path::Path, sr: u32, samples: &[f32]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bytes = (samples.len() * 2) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&1u16.to_le_bytes())?;
    f.write_all(&2u16.to_le_bytes())?;
    f.write_all(&sr.to_le_bytes())?;
    f.write_all(&(sr * 4).to_le_bytes())?;
    f.write_all(&4u16.to_le_bytes())?;
    f.write_all(&16u16.to_le_bytes())?;
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for s in samples {
        f.write_all(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())?;
    }
    f.flush()
}
