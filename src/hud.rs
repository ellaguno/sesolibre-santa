//! Letrero en pantalla: rectángulos y textos con la tipografía del juego.

use bytemuck::{Pod, Zeroable};

use crate::font::{self, CAP};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct HudVertex {
    pub pos: [f32; 2],
    pub color: [f32; 4],
    /// Lugar en el atlas de letras; negativo si es un rectángulo liso, y de 2 a 3
    /// en la tira de imágenes.
    pub uv: [f32; 2],
}

/// Emes por unidad de escala: las mayúsculas miden unas siete y media.
const EM: f32 = 10.8;

pub const WHITE: [f32; 4] = [0.92, 0.92, 0.88, 1.0];
pub const GOLD: [f32; 4] = [1.0, 0.72, 0.22, 1.0];
pub const DIM: [f32; 4] = [0.55, 0.60, 0.68, 1.0];
pub const PANEL: [f32; 4] = [0.0, 0.01, 0.03, 0.62];

/// Acumula la geometría del letrero en píxeles (origen arriba a la izquierda).
pub struct Hud {
    pub verts: Vec<HudVertex>,
    w: f32,
    h: f32,
}

impl Hud {
    pub fn new(w: u32, h: u32) -> Self {
        Self { verts: Vec::new(), w: w as f32, h: h as f32 }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let p = |px: f32, py: f32| HudVertex { pos: [px / self.w * 2.0 - 1.0, 1.0 - py / self.h * 2.0], color, uv: [-1.0; 2] };
        let (a, b, c, d) = (p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h));
        self.verts.extend([a, b, c, a, c, d]);
    }

    /// Placa de madera con filo de latón.
    pub fn plaque(&mut self, s: f32, [x, y, w, h]: [f32; 4]) {
        for (k, c) in [(5.0, [0.42, 0.26, 0.07, 1.0]), (3.0, [0.05, 0.02, 0.01, 1.0]), (2.0, [0.62, 0.40, 0.12, 1.0]), (1.0, [0.045, 0.018, 0.009, 1.0])] {
            self.rect(x - k * s, y - k * s, w + 2.0 * k * s, h + 2.0 * k * s, c);
        }
    }

    /// Cuadro `i` de los `n` de la tira de imágenes.
    pub fn picture(&mut self, i: usize, n: usize, x: f32, y: f32, side: f32) {
        // Las imágenes van de 2 a 3 en la coordenada horizontal.
        let v = |a: f32, b: f32| HudVertex {
            pos: [(x + a * side) / self.w * 2.0 - 1.0, 1.0 - (y + b * side) / self.h * 2.0],
            color: [1.0; 4],
            uv: [2.0 + (i as f32 + a) / n as f32, b],
        };
        let (a, b, c, d) = (v(0., 0.), v(1., 0.), v(1., 1.), v(0., 1.));
        self.verts.extend([a, b, c, a, c, d]);
    }

    /// Ancho en píxeles de un texto a cierta escala.
    pub fn width(text: &str, scale: f32) -> f32 {
        font::get().width(text) * EM * scale
    }

    /// Escala, no mayor que `scale`, a la que el texto cabe en `room` píxeles.
    pub fn fit(text: &str, scale: f32, room: f32) -> f32 {
        scale * (room / Self::width(text, scale).max(1.0)).min(1.0)
    }

    /// Texto con el borde de arriba de las mayúsculas en `y`.
    pub fn text(&mut self, x: f32, y: f32, scale: f32, color: [f32; 4], text: &str) {
        let em = EM * scale;
        let base = y + CAP * em;
        for (pen, g) in font::get().layout(text) {
            if g.size[0] == 0.0 {
                continue;
            }
            let (x0, y0) = (x + (pen + g.min[0]) * em, base + g.min[1] * em);
            let v = |a: f32, b: f32| HudVertex {
                pos: [(x0 + a * g.size[0] * em) / self.w * 2.0 - 1.0, 1.0 - (y0 + b * g.size[1] * em) / self.h * 2.0],
                color,
                uv: [(g.cell[0] + a * g.cell[2]) / font::W as f32, (g.cell[1] + b * g.cell[3]) / font::H as f32],
            };
            let (a, b, c, d) = (v(0., 0.), v(1., 0.), v(1., 1.), v(0., 1.));
            self.verts.extend([a, b, c, a, c, d]);
        }
    }
}
