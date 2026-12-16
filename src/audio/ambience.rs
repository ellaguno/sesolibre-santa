//! Sonidos del vuelo, sintetizados: viento, cascabeles del arnés, cascos y
//! patines sobre la nieve.

use std::f32::consts::TAU;

use super::Scene;

pub struct Rng(pub u32);

impl Rng {
    /// Uniforme en 0..1.
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    pub fn noise(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

/// Un cascabel: tres parciales agudos inarmónicos que se apagan rápido.
struct Bell {
    freq: [f32; 3],
    phase: [f32; 3],
    amp: f32,
    pan: f32,
}

pub struct Ambience {
    sr: f32,
    rng: Rng,
    // Viento: ruido entre dos pasabajos, por oído, con ráfagas lentas.
    wind: [[f32; 2]; 2],
    gust: f32,
    gust_to: f32,
    gust_t: f32,
    bells: Vec<Bell>,
    /// Fase del galope, 0..1.
    gallop: f32,
    hoof_amp: f32,
    hoof_phase: f32,
    hoof_noise: f32,
    hiss: f32,
    // Valores suavizados de la escena.
    speed: f32,
    air: f32,
}

impl Ambience {
    pub fn new(sr: f32) -> Self {
        let mut rng = Rng(0x9e37_79b9);
        let bells = (0..7)
            .map(|i| {
                let f = 2400.0 + 520.0 * i as f32 + 300.0 * rng.next();
                Bell { freq: [f, f * 1.48 + 90.0, f * 2.27 + 40.0], phase: [0.0; 3], amp: 0.0, pan: rng.noise() * 0.7 }
            })
            .collect();
        Self { sr, rng, wind: [[0.0; 2]; 2], gust: 0.5, gust_to: 0.5, gust_t: 0.0, bells, gallop: 0.0, hoof_amp: 0.0, hoof_phase: 0.0, hoof_noise: 0.0, hiss: 0.0, speed: 0.0, air: 1.0 }
    }

    /// Una muestra estéreo.
    pub fn sample(&mut self, scene: &Scene) -> (f32, f32) {
        let dt = 1.0 / self.sr;
        self.speed += (scene.speed - self.speed) * 3.0 * dt;
        self.air += (scene.air - self.air) * 3.0 * dt;
        let (speed, air) = (self.speed, self.air);
        let (mut l, mut r) = (0.0f32, 0.0f32);

        // Viento.
        self.gust_t -= dt;
        if self.gust_t <= 0.0 {
            self.gust_t = 0.8 + 2.5 * self.rng.next();
            self.gust_to = 0.25 + 0.75 * self.rng.next();
        }
        self.gust += (self.gust_to - self.gust) * 0.9 * dt;
        let level = (speed / 60.0).clamp(0.0, 1.6);
        let wind_gain = 0.045 * level.powf(1.4) * (0.15 + 0.85 * air) * (0.5 + 0.5 * self.gust);
        let hi = 1.0 - (-TAU * (260.0 + 700.0 * level * self.gust) * dt).exp();
        let lo = 1.0 - (-TAU * 70.0 * dt).exp();
        for (ch, out) in [&mut l, &mut r].into_iter().enumerate() {
            let n = self.rng.noise();
            let w = &mut self.wind[ch];
            w[0] += (n - w[0]) * hi;
            w[1] += (w[0] - w[1]) * lo;
            *out += (w[0] - w[1]) * wind_gain * 6.0;
        }

        // Galope: marca cascabeles y, en tierra, cascos.
        let stride = air.max((speed / 14.0).min(1.0));
        let before = self.gallop;
        self.gallop = (self.gallop + dt * 1.8 * (0.25 + 0.75 * stride)).fract();
        if stride > 0.05 {
            for beat in [0.0f32, 0.12, 0.47, 0.58] {
                let crossed = if before <= self.gallop { before < beat && self.gallop >= beat } else { beat > before || beat <= self.gallop };
                if !crossed {
                    continue;
                }
                for _ in 0..2 {
                    let i = (self.rng.next() * self.bells.len() as f32) as usize % self.bells.len();
                    self.bells[i].amp = self.bells[i].amp.max((0.35 + 0.65 * self.rng.next()) * stride);
                }
                if air < 0.5 {
                    self.hoof_amp = (1.0 - air) * (0.6 + 0.4 * self.rng.next());
                    self.hoof_phase = 0.0;
                }
            }
        }
        let bell_decay = (-dt / 0.085).exp();
        for b in &mut self.bells {
            if b.amp < 1e-4 {
                continue;
            }
            let mut s = 0.0;
            for (p, f) in b.phase.iter_mut().zip(b.freq) {
                *p = (*p + f * dt).fract();
                s += (*p * TAU).sin();
            }
            let s = s * b.amp * 0.012;
            l += s * (1.0 - b.pan) * 0.5;
            r += s * (1.0 + b.pan) * 0.5;
            b.amp *= bell_decay;
        }

        // Cascos: golpe sordo más un soplo de nieve.
        if self.hoof_amp > 1e-4 {
            self.hoof_phase = (self.hoof_phase + (45.0 + 70.0 * self.hoof_amp) * dt).fract();
            self.hoof_noise += (self.rng.noise() - self.hoof_noise) * 0.08;
            let s = ((self.hoof_phase * TAU).sin() * 0.11 + self.hoof_noise * 0.10) * self.hoof_amp;
            l += s;
            r += s;
            self.hoof_amp *= (-dt / 0.05).exp();
        }
        // Patines sobre la nieve.
        let slide = (1.0 - air) * (speed / 20.0).min(1.0);
        if slide > 1e-3 {
            self.hiss += (self.rng.noise() - self.hiss) * 0.35;
            l += self.hiss * slide * 0.035;
            r += self.hiss * slide * 0.035;
        }
        (l, r)
    }
}
