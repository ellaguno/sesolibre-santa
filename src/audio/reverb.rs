//! Reverberación de sala: peines con amortiguación en paralelo y pasatodos en
//! serie (el esquema clásico de Schroeder–Moorer), una rama por oído.

struct Comb {
    buf: Vec<f32>,
    pos: usize,
    store: f32,
}

struct Allpass {
    buf: Vec<f32>,
    pos: usize,
}

struct Side {
    combs: Vec<Comb>,
    allpasses: Vec<Allpass>,
}

pub struct Reverb {
    sides: [Side; 2],
    feedback: f32,
    damp: f32,
}

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASSES: [usize; 4] = [556, 441, 341, 225];

impl Reverb {
    pub fn new(sr: f32) -> Self {
        let side = |spread: usize| {
            let len = |n: usize| (((n + spread) as f32 * sr / 44_100.0) as usize).max(1);
            Side {
                combs: COMBS.iter().map(|n| Comb { buf: vec![0.0; len(*n)], pos: 0, store: 0.0 }).collect(),
                allpasses: ALLPASSES.iter().map(|n| Allpass { buf: vec![0.0; len(*n)], pos: 0 }).collect(),
            }
        };
        Self { sides: [side(0), side(23)], feedback: 0.86, damp: 0.28 }
    }

    /// Entrada mono, salida estéreo.
    pub fn process(&mut self, input: f32) -> (f32, f32) {
        let mut out = [0.0f32; 2];
        for (side, o) in self.sides.iter_mut().zip(&mut out) {
            let mut acc = 0.0;
            for c in &mut side.combs {
                let y = c.buf[c.pos];
                c.store = y * (1.0 - self.damp) + c.store * self.damp;
                c.buf[c.pos] = input + c.store * self.feedback;
                c.pos = (c.pos + 1) % c.buf.len();
                acc += y;
            }
            for a in &mut side.allpasses {
                let b = a.buf[a.pos];
                a.buf[a.pos] = acc + b * 0.5;
                a.pos = (a.pos + 1) % a.buf.len();
                acc = b - acc;
            }
            *o = acc;
        }
        (out[0], out[1])
    }
}
