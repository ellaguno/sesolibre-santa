//! La tipografía de rótulos y menús: Fontdiner Swanky (Apache 2.0). Se
//! dibuja una vez en un atlas que comparten los letreros y el tablero.

use std::{collections::HashMap, sync::OnceLock};

use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont};

/// Atlas de cobertura, en píxeles.
pub const W: usize = 2048;
pub const H: usize = 408;
/// Alto de las mayúsculas, en emes.
pub const CAP: f32 = 0.70;
const EM: f32 = 60.0;
const GAP: usize = 6;

/// Todas las medidas en emes; `y` baja desde la línea base.
#[derive(Clone, Copy)]
pub struct Glyph {
    /// x, y, ancho y alto en el atlas, en píxeles.
    pub cell: [f32; 4],
    pub min: [f32; 2],
    pub size: [f32; 2],
    pub advance: f32,
}

pub struct Font {
    face: FontRef<'static>,
    glyphs: HashMap<char, Glyph>,
    pub cover: Vec<u8>,
}

/// Letra base de las que la tipografía no trae.
fn fold(c: char) -> char {
    const TABLE: [(&str, char); 38] = [
        ("āăąǎ", 'a'), ("ćĉċč", 'c'), ("ďđ", 'd'), ("ēĕėęěế", 'e'), ("ĝğġģ", 'g'), ("ĥħ", 'h'), ("ĩīĭį", 'i'), ("ĵ", 'j'), ("ķ", 'k'), ("ĺļľ", 'l'),
        ("ńņňŉ", 'n'), ("ōŏőơ", 'o'), ("ŕŗř", 'r'), ("śŝşș", 's'), ("ţťŧț", 't'), ("ũūŭůűųư", 'u'), ("ŵ", 'w'), ("ŷ", 'y'), ("źż", 'z'),
        ("ĀĂĄ", 'A'), ("ĆĈĊČ", 'C'), ("ĎĐ", 'D'), ("ĒĔĖĘĚ", 'E'), ("ĜĞĠĢ", 'G'), ("ĤĦ", 'H'), ("ĨĪĬĮİ", 'I'), ("Ĵ", 'J'), ("Ķ", 'K'), ("ĹĻĽ", 'L'),
        ("ŃŅŇ", 'N'), ("ŌŎŐ", 'O'), ("ŔŖŘ", 'R'), ("ŚŜŞȘ", 'S'), ("ŢŤŦȚ", 'T'), ("ŨŪŬŮŰŲ", 'U'), ("Ŵ", 'W'), ("Ŷ", 'Y'), ("ŹŻ", 'Z'),
    ];
    TABLE.iter().find(|(from, _)| from.contains(c)).map_or('?', |t| t.1)
}

pub fn get() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(Font::bake)
}

impl Font {
    fn scale(face: &FontRef, em: f32) -> PxScale {
        PxScale::from(em * face.height_unscaled() / face.units_per_em().unwrap_or(1024.0))
    }

    fn bake() -> Self {
        let face = FontRef::try_from_slice(include_bytes!("../assets/FontdinerSwanky-Regular.ttf")).expect("la tipografía va incluida en el programa");
        let scale = Self::scale(&face, EM);
        let mut found: Vec<(char, Option<ab_glyph::OutlinedGlyph>, f32)> = face
            .codepoint_ids()
            .filter(|(_, c)| !c.is_control())
            .map(|(id, c)| (c, face.outline_glyph(id.with_scale(scale)), face.as_scaled(scale).h_advance(id) / EM))
            .collect();
        // De altas a bajas: los renglones del atlas quedan apretados.
        let tall = |g: &Option<ab_glyph::OutlinedGlyph>| g.as_ref().map_or(0, |g| g.px_bounds().height() as usize);
        found.sort_by_key(|(c, g, _)| (std::cmp::Reverse(tall(g)), *c));
        let mut cover = vec![0u8; W * H];
        let mut glyphs = HashMap::new();
        let (mut x, mut y, mut row) = (GAP, GAP, 0);
        for (c, outline, advance) in found {
            let mut g = Glyph { cell: [0.0; 4], min: [0.0; 2], size: [0.0; 2], advance };
            if let Some(o) = outline {
                let b = o.px_bounds();
                let (w, h) = (b.width() as usize, b.height() as usize);
                if x + w + GAP > W {
                    (x, y, row) = (GAP, y + row + GAP, 0);
                }
                assert!(y + h + GAP <= H, "el atlas de letras se quedó corto");
                o.draw(|px, py, v| {
                    let at = (y + py as usize) * W + x + px as usize;
                    cover[at] = cover[at].max((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                });
                // Un píxel de margen: el filtrado necesita el borde transparente.
                g.cell = [x as f32 - 1.0, y as f32 - 1.0, w as f32 + 2.0, h as f32 + 2.0];
                g.min = [(b.min.x - 1.0) / EM, (b.min.y - 1.0) / EM];
                g.size = [(w as f32 + 2.0) / EM, (h as f32 + 2.0) / EM];
                x += w + GAP;
                row = row.max(h);
            }
            glyphs.insert(c, g);
        }
        Self { face, glyphs, cover }
    }

    fn known(&self, c: char) -> char {
        if self.glyphs.contains_key(&c) { c } else { fold(c) }
    }

    /// Letras de un texto con su avance (emes) desde el principio.
    pub fn layout<'a>(&'a self, text: &'a str) -> impl Iterator<Item = (f32, &'a Glyph)> {
        let mut pen = 0.0;
        let mut last = None;
        let per_em = self.face.units_per_em().unwrap_or(1024.0);
        text.chars().map(move |c| {
            let c = self.known(c);
            if let Some(l) = last.replace(c) {
                pen += self.face.kern_unscaled(self.face.glyph_id(l), self.face.glyph_id(c)) / per_em;
            }
            let g = &self.glyphs[&c];
            let at = pen;
            pen += g.advance;
            (at, g)
        })
    }

    /// Ancho en emes.
    pub fn width(&self, text: &str) -> f32 {
        self.layout(text).last().map_or(0.0, |(x, g)| x + g.advance)
    }

    /// Mancha de un texto a cierto tamaño: ancho, alto y cobertura, centrada
    /// a media altura de las mayúsculas.
    pub fn stamp(&self, text: &str, em: f32) -> (usize, usize, Vec<f32>) {
        let scale = Self::scale(&self.face, em);
        let w = ((self.width(text) + 0.6) * em).ceil() as usize;
        let h = (em * 2.2).ceil() as usize;
        let mut out = vec![0f32; w * h];
        let base = h as f32 * 0.5 + CAP * em * 0.5;
        let left = 0.3 * em;
        for ((x, _), c) in self.layout(text).zip(text.chars()) {
            let glyph = self.face.glyph_id(self.known(c)).with_scale_and_position(scale, ab_glyph::point(left + x * em, base));
            let Some(o) = self.face.outline_glyph(glyph) else { continue };
            let b = o.px_bounds();
            o.draw(|px, py, v| {
                let (ix, iy) = (b.min.x as isize + px as isize, b.min.y as isize + py as isize);
                if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                    let p = &mut out[iy as usize * w + ix as usize];
                    *p = p.max(v.clamp(0.0, 1.0));
                }
            });
        }
        (w, h, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acentos_y_letras_ajenas() {
        let f = get();
        assert!("áéíóúñüÁÉÍÓÚÑ¿¡·—0123456789".chars().all(|c| f.glyphs.contains_key(&c)));
        assert!((f.width("Plzeň") - f.width("Plzen")).abs() < 1e-5);
        assert_eq!(f.width("東"), f.width("?"));
    }
}
