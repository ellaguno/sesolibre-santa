//! Pantalla de créditos: quién lo hizo y de quién son las cosas que usa.

use crate::{
    hud::{self, Hud},
    lang::t,
    pixel,
};

/// Retrato y logotipos, uno al lado del otro en cuadros iguales.
pub const PICTURES: &[u8] = include_bytes!("../assets/creditos.png");

/// Las tarjetas de arriba: (nombre, dirección que se muestra, enlace).
const CARDS: [(&str, &str, &str); 3] = [
    ("Eduardo Llaguno", "linkedin.com/in/eduardollaguno", "https://www.linkedin.com/in/eduardollaguno/"),
    ("SesoLibre", "SesoLibre.com", "https://SesoLibre.com"),
    ("Iurefficient", "Iurefficient.com", "https://Iurefficient.com"),
];

/// Invitación a donar, bajo la tarjeta del autor: (dirección que se muestra, enlace).
const COFFEE: (&str, &str) = ("buymeacoffee.com/ellaguno", "https://buymeacoffee.com/ellaguno");

/// La Mac App Store no admite enlaces para donar: ahí no sale la invitación.
const DONATE: bool = !cfg!(feature = "mac-app-store");

/// Tarjetas, la invitación y, al final, «Volver».
pub const ITEMS: usize = CARDS.len() + DONATE as usize + 1;

/// Enlace de una opción; `None` es volver.
pub fn link(i: usize) -> Option<&'static str> {
    if DONATE && i == CARDS.len() { Some(COFFEE.1) } else { CARDS.get(i).map(|c| c.2) }
}

fn invite() -> &'static str {
    t("¿Te gustó? Invítame un café", "Enjoyed it? Buy me a coffee")
}

/// Medidas en unidades de la pantalla de créditos.
const SIZE: (f32, f32) = (456.0, 276.0 + COFFEE_ROOM);
/// Alto de la invitación a donar, el lugar que ocupa y donde empiezan los renglones.
const COFFEE_H: f32 = 17.0;
const COFFEE_ROOM: f32 = if DONATE { COFFEE_H + 2.0 } else { 0.0 };
const THANKS: f32 = 126.0 + COFFEE_ROOM;
const CARD: (f32, f32) = (142.0, 98.0);
/// Lado de los puntos de la letra en nombres, renglones y pies de tarjeta.
const NAME: f32 = 1.1;
const LINE: f32 = 0.75;
const SMALL: f32 = 0.65;

fn thanks() -> [(&'static str, &'static str); 13] {
    [
        (t("Programación", "Programming"), t("Claude, de Anthropic", "Claude, by Anthropic")),
        (t("Calles y edificios", "Streets and buildings"), t("(C) colaboradores de OpenStreetMap", "(C) OpenStreetMap contributors")),
        (t("Servicio de mapas", "Map tiles"), "OpenFreeMap · (C) OpenMapTiles"),
        (t("Relieve", "Terrain"), "Terrain Tiles: Mapzen, Tilezen, AWS"),
        (t("Clima", "Climate"), "NCEP/NCAR Reanalysis 1, NOAA PSL"),
        (t("Estrellas", "Stars"), "Yale Bright Star Catalog"),
        (t("Luna", "Moon"), "CGI Moon Kit, NASA SVS"),
        (t("Instrumentos", "Instruments"), "VSCO 2 CE, Sam Gossner, Versilian Studios"),
        (t("Villancicos", "Carols"), t("de dominio público, con arreglos propios", "public domain, arranged for this game")),
        (t("Letra", "Typeface"), "Fontdiner Swanky, Font Diner"),
        (t("Santa, elfos, alien y animales", "Santa, elves, alien and animals"), t("imágenes hechas con Gemini, de Google", "images made with Google Gemini")),
        (t("Hecho en Rust con", "Made in Rust with"), "wgpu · winit · glam · cpal · gilrs · ureq"),
        (t("y también", "and also"), "lewton · png · ab_glyph · bytemuck · sys-locale"),
    ]
}

/// Escala y esquina del marco.
fn grid(w: f32, h: f32) -> (f32, f32, f32) {
    let s = (h / (SIZE.1 + 16.0)).min(w / (SIZE.0 + 16.0));
    (s, (w - SIZE.0 * s) * 0.5, (h - SIZE.1 * s) * 0.5)
}

/// x, y, ancho y alto de una opción, en unidades del marco.
fn cell(i: usize) -> [f32; 4] {
    if i < CARDS.len() {
        [10.0 + i as f32 * (CARD.0 + 5.0), 22.0, CARD.0, CARD.1]
    } else if DONATE && i == CARDS.len() {
        [10.0, 22.0 + CARD.1 + 2.0, CARD.0, COFFEE_H]
    } else {
        [SIZE.0 - 70.0, SIZE.1 - 19.0, 60.0, 14.0]
    }
}

/// Opción bajo el cursor.
pub fn at(x: f32, y: f32, w: f32, h: f32) -> Option<usize> {
    let (s, x0, y0) = grid(w, h);
    let (x, y) = ((x - x0) / s, (y - y0) / s);
    (0..ITEMS).find(|&i| {
        let [cx, cy, cw, ch] = cell(i);
        x >= cx && x < cx + cw && y >= cy && y < cy + ch
    })
}

pub fn draw(hud: &mut Hud, w: f32, h: f32, sel: usize, keys: &str) {
    let (s, x0, y0) = grid(w, h);
    hud.rect(0.0, 0.0, w, h, [0.0, 0.005, 0.02, 0.55]);
    hud.plaque(s, [x0, y0, SIZE.0 * s, SIZE.1 * s]);
    let middle = |hud: &mut Hud, cx: f32, y: f32, k: f32, color, text: &str| hud.text(x0 + cx * s - Hud::width(text, k * s) * 0.5, y0 + y * s, k * s, color, text);
    middle(hud, SIZE.0 * 0.5, 5.0, 1.4, hud::GOLD, t("Créditos", "Credits"));
    for (i, (name, shown, _)) in CARDS.iter().enumerate() {
        let [x, y, cw, ch] = cell(i);
        let on = i == sel;
        hud.rect(x0 + x * s, y0 + y * s, cw * s, ch * s, if on { [1.0, 0.72, 0.22, 0.15] } else { [1.0, 0.72, 0.22, 0.035] });
        let cx = x + cw * 0.5;
        let side = 62.0;
        hud.picture(i, CARDS.len(), x0 + (cx - side * 0.5) * s, y0 + (y + 3.0) * s, side * s);
        let dots = |hud: &mut Hud, y: f32, k: f32, color, text: &str| pixel::text(hud, x0 + cx * s - pixel::width(text, k * s) * 0.5, y0 + y * s, k * s, color, text);
        dots(hud, y + 69.0, NAME, if on { hud::GOLD } else { hud::WHITE }, name);
        let under = [t("idea, dirección y pruebas", "concept, direction and testing"), t("el proyecto", "the project"), t("publicación", "publisher")][i];
        dots(hud, y + 81.0, SMALL, hud::DIM, under);
        dots(hud, y + 90.0, SMALL, hud::GOLD, shown);
    }
    if DONATE {
        let [x, y, cw, ch] = cell(CARDS.len());
        let on = sel == CARDS.len();
        hud.rect(x0 + x * s, y0 + y * s, cw * s, ch * s, if on { [1.0, 0.72, 0.22, 0.30] } else { [1.0, 0.72, 0.22, 0.08] });
        let cx = x + cw * 0.5;
        let dots = |hud: &mut Hud, y: f32, color, text: &str| pixel::text(hud, x0 + cx * s - pixel::width(text, SMALL * s) * 0.5, y0 + y * s, SMALL * s, color, text);
        dots(hud, y + 2.5, if on { hud::GOLD } else { hud::WHITE }, invite());
        dots(hud, y + 10.0, hud::GOLD, COFFEE.0);
    }
    for (i, (what, who)) in thanks().iter().enumerate() {
        let y = y0 + (THANKS + i as f32 * 9.6) * s;
        let k = LINE * s;
        pixel::text(hud, x0 + 168.0 * s - pixel::width(what, k), y, k, hud::DIM, what);
        pixel::text(hud, x0 + 178.0 * s, y, k, hud::WHITE, who);
    }
    middle(hud, SIZE.0 * 0.5, SIZE.1 - 17.0, 1.25, hud::GOLD, t("¡Felices fiestas!", "Happy holidays!"));
    hud.text(x0 + 10.0 * s, y0 + (SIZE.1 - 14.0) * s, Hud::fit(keys, 0.68 * s, 150.0 * s), hud::DIM, keys);
    let [x, y, cw, ch] = cell(ITEMS - 1);
    let on = sel == ITEMS - 1;
    hud.rect(x0 + x * s, y0 + y * s, cw * s, ch * s, if on { [1.0, 0.72, 0.22, 0.30] } else { [1.0, 0.72, 0.22, 0.08] });
    middle(hud, x + cw * 0.5, y + 3.5, 1.0, if on { hud::GOLD } else { hud::WHITE }, t("Volver", "Back"));
}

/// Abre una página en el navegador del sistema.
#[cfg(target_os = "macos")]
pub fn open(url: &str) {
    if !crate::mac::open(url) {
        log::warn!("no se pudo abrir {url}");
    }
}

/// Abre una página en el navegador del sistema.
#[cfg(not(target_os = "macos"))]
pub fn open(url: &str) {
    let (program, args): (&str, &[&str]) =
        if cfg!(target_os = "windows") { ("rundll32", &["url.dll,FileProtocolHandler"]) } else { ("xdg-open", &[]) };
    match std::process::Command::new(program).args(args).arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
        // Se espera aparte para no dejar un proceso zombi.
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => log::warn!("no se pudo abrir {url}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todo_cabe_en_el_marco() {
        for en in [false, true] {
            crate::lang::set_english(en);
            for (w, h) in [(1280.0, 720.0), (1600.0, 900.0), (1920.0, 1080.0), (2560.0, 1440.0), (3840.0, 2160.0), (800.0, 600.0)] {
                let s = grid(w, h).0;
                let fits = |text: &str, k: f32, room: f32| assert!(pixel::complete(text) && pixel::width(text, k * s) < room * s, "{text} en {w}x{h}");
                for (what, who) in thanks() {
                    fits(what, LINE, 160.0);
                    fits(who, LINE, SIZE.0 - 182.0);
                }
                fits(invite(), SMALL, CARD.0);
                fits(COFFEE.0, SMALL, CARD.0);
                for (name, shown, _) in CARDS {
                    fits(name, NAME, CARD.0);
                    fits(shown, SMALL, CARD.0);
                }
            }
        }
        crate::lang::set_english(false);
        // El centro de cada opción da en ella.
        for (w, h) in [(1600.0, 900.0), (800.0, 900.0)] {
            let (s, x0, y0) = grid(w, h);
            for i in 0..ITEMS {
                let [x, y, cw, ch] = cell(i);
                assert_eq!(at(x0 + (x + cw * 0.5) * s, y0 + (y + ch * 0.5) * s, w, h), Some(i));
            }
            assert!(link(ITEMS - 1).is_none());
        }
    }
}
