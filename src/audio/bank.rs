//! Banco de instrumentos: muestras Ogg incrustadas, decodificadas al arrancar.

use std::io::Cursor;

use anyhow::{Context, Result};
use lewton::inside_ogg::OggStreamReader;

use super::files::FILES;

/// Frecuencia de las muestras guardadas.
pub const SAMPLE_RATE: f32 = 48_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inst {
    Harp,
    Vibes,
    Bells,
    Cello,
    Viola,
    Violin,
    Flute,
    Horn,
    Pizz,
    Chimes,
}

pub struct Info {
    dir: &'static str,
    /// Semitonos entre el número del archivo y la nota que de verdad suena
    /// (medido: varias familias están nombradas una octava abajo).
    offset: f32,
    pub attack: f32,
    pub release: f32,
    /// Segundos que la nota sigue sonando tras su duración escrita.
    pub ring: f32,
    pub gain: f32,
    /// Cuánto va a la reverberación.
    pub send: f32,
}

impl Inst {
    pub const ALL: [Inst; 10] = [Inst::Harp, Inst::Vibes, Inst::Bells, Inst::Cello, Inst::Viola, Inst::Violin, Inst::Flute, Inst::Horn, Inst::Pizz, Inst::Chimes];

    pub fn info(self) -> Info {
        let i = |dir, offset, attack, release, ring, gain, send| Info { dir, offset, attack, release, ring, gain, send };
        match self {
            Inst::Harp => i("harp", 0.0, 0.002, 0.25, 1.6, 0.75, 0.30),
            Inst::Vibes => i("vibes", 12.0, 0.002, 0.35, 1.8, 0.80, 0.35),
            Inst::Bells => i("tubular_bells", 0.0, 0.002, 1.2, 4.0, 0.55, 0.45),
            Inst::Cello => i("cello_sus", 12.0, 0.09, 0.35, 0.0, 1.5, 0.30),
            Inst::Viola => i("viola_sus", 12.0, 0.12, 0.40, 0.0, 1.1, 0.35),
            Inst::Violin => i("violin_sus", 12.0, 0.10, 0.35, 0.0, 1.2, 0.35),
            Inst::Flute => i("flute_sus", 12.0, 0.04, 0.18, 0.0, 1.9, 0.35),
            Inst::Horn => i("horn_sus", 12.0, 0.08, 0.30, 0.0, 2.2, 0.40),
            Inst::Pizz => i("cello_pizz", 12.0, 0.002, 0.20, 0.8, 0.8, 0.20),
            Inst::Chimes => i("windchimes", 0.0, 0.002, 1.0, 8.0, 0.8, 0.50),
        }
    }
}

pub struct Sample {
    /// Nota MIDI que suena al reproducirla sin transportar.
    pub note: f32,
    pub data: Vec<f32>,
}

pub struct Bank {
    inst: Vec<Vec<Sample>>,
}

fn decode(bytes: &[u8]) -> Result<Vec<f32>> {
    let mut r = OggStreamReader::new(Cursor::new(bytes))?;
    let ch = r.ident_hdr.audio_channels.max(1) as usize;
    let mut out = Vec::new();
    while let Some(p) = r.read_dec_packet_itl()? {
        out.extend(p.chunks_exact(ch).map(|f| f.iter().map(|s| *s as f32).sum::<f32>() / (ch as f32 * 32768.0)));
    }
    Ok(out)
}

impl Bank {
    pub fn load() -> Result<Self> {
        let started = std::time::Instant::now();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let mut decoded: Vec<Option<Result<Vec<f32>>>> = FILES.iter().map(|_| None).collect();
        std::thread::scope(|scope| {
            let per = FILES.len().div_ceil(threads);
            for (files, out) in FILES.chunks(per).zip(decoded.chunks_mut(per)) {
                scope.spawn(move || {
                    for (f, o) in files.iter().zip(out) {
                        *o = Some(decode(f.2));
                    }
                });
            }
        });
        let mut inst: Vec<Vec<Sample>> = Inst::ALL.iter().map(|_| Vec::new()).collect();
        for (f, d) in FILES.iter().zip(decoded) {
            let data = d.unwrap().with_context(|| format!("muestra {}/{}", f.0, f.1))?;
            let (i, which) = Inst::ALL.iter().enumerate().find(|(_, w)| w.info().dir == f.0).with_context(|| format!("instrumento desconocido: {}", f.0))?;
            inst[i].push(Sample { note: f.1 as f32 + which.info().offset, data });
        }
        log::info!("{} muestras de instrumentos decodificadas en {} ms", FILES.len(), started.elapsed().as_millis());
        Ok(Self { inst })
    }

    /// Muestra más cercana a una nota.
    pub fn pick(&self, inst: Inst, midi: f32) -> (usize, &Sample) {
        let list = &self.inst[inst as usize];
        let i = (0..list.len()).min_by(|a, b| (list[*a].note - midi).abs().total_cmp(&(list[*b].note - midi).abs())).unwrap_or(0);
        (i, &list[i])
    }

    pub fn sample(&self, inst: Inst, i: usize) -> &Sample {
        &self.inst[inst as usize][i]
    }
}
