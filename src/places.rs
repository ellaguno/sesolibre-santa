//! Poblaciones con nombre (del mapa) y la lista de destinos del mundo.

use std::{collections::HashSet, sync::mpsc};

use glam::DVec3;

use crate::{
    geo::{Projection, TileKey, World},
    vector::{self, Kind},
};

/// Destinos para saltar por el mundo: (nombre, latitud, longitud).
pub const WORLD: &[(&str, f64, f64)] = &[
    ("Innsbruck", 47.27, 11.39),
    ("Hallstatt", 47.562, 13.649),
    ("Salzburgo", 47.80, 13.045),
    ("Zermatt", 46.02, 7.75),
    ("Chamonix", 45.923, 6.87),
    ("Zúrich", 47.372, 8.541),
    ("Múnich", 48.137, 11.575),
    ("Viena", 48.208, 16.372),
    ("Praga", 50.087, 14.42),
    ("París", 48.857, 2.352),
    ("Londres", 51.507, -0.127),
    ("Roma", 41.896, 12.482),
    ("Madrid", 40.417, -3.703),
    ("Barcelona", 41.386, 2.17),
    ("Bergen", 60.392, 5.324),
    ("Estocolmo", 59.329, 18.069),
    ("Rovaniemi", 66.503, 25.727),
    ("Reikiavik", 64.147, -21.94),
    ("Quebec", 46.813, -71.208),
    ("Nueva York", 40.758, -73.985),
    ("Ciudad de México", 19.433, -99.133),
    ("Guadalajara", 20.677, -103.347),
    ("Monterrey", 25.672, -100.309),
    ("Tokio", 35.68, 139.767),
    ("Belén", 31.7043, 35.2076),
];

/// A donde los lleva la estrella al salir del desierto.
pub fn bethlehem() -> (&'static str, f64, f64) {
    WORLD[WORLD.len() - 1]
}

/// Nombre de un destino en el idioma actual.
pub fn local(name: &str) -> &str {
    let en = match name {
        "Salzburgo" => "Salzburg",
        "Viena" => "Vienna",
        "Praga" => "Prague",
        "Londres" => "London",
        "Roma" => "Rome",
        "Estocolmo" => "Stockholm",
        "Reikiavik" => "Reykjavik",
        "Nueva York" => "New York",
        "Ciudad de México" => "Mexico City",
        "Tokio" => "Tokyo",
        "Zúrich" => "Zurich",
        "Múnich" => "Munich",
        "París" => "Paris",
        "Belén" => "Bethlehem",
        n => n,
    };
    crate::lang::t(name, en)
}

/// Destino con ese nombre, en español o en inglés.
pub fn find(name: &str) -> Option<(&'static str, f64, f64)> {
    let wanted = plain(name);
    let was = crate::lang::english();
    let hit = [false, true].into_iter().find_map(|en| {
        crate::lang::set_english(en);
        WORLD.iter().find(|(n, ..)| plain(local(n)) == wanted).copied()
    });
    crate::lang::set_english(was);
    hit
}

pub struct Place {
    pub name: String,
    /// 0 ciudad, 1 pueblo grande, 2 aldea.
    pub rank: u8,
    pub pos: DVec3,
}

const ZOOM: u8 = 10;

pub struct Places {
    proj: Projection,
    pub list: Vec<Place>,
    asked: HashSet<TileKey>,
    jobs: mpsc::Sender<TileKey>,
    done: mpsc::Receiver<Vec<Place>>,
}

/// Texto en mayúsculas sin acentos, para comparar nombres.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'Á' | 'À' | 'Â' | 'Ä' | 'Å' => out.push('A'),
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => out.push('E'),
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Î' => out.push('I'),
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'Ó' | 'Ö' | 'Ø' => out.push('O'),
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ü' => out.push('U'),
            'ñ' | 'Ñ' => out.push('N'),
            'ç' | 'Ç' => out.push('C'),
            'ß' => out.push_str("SS"),
            c if c.is_ascii() => out.push(c.to_ascii_uppercase()),
            _ => out.push('?'),
        }
    }
    out
}

impl Places {
    pub fn new(proj: Projection) -> Self {
        let (jobs, job_rx) = mpsc::channel::<TileKey>();
        let (done_tx, done) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(key) = job_rx.recv() {
                let Ok(bytes) = vector::fetch(key) else { continue };
                let (x0, z0, size) = proj.tile_bounds(key);
                let mut found = Vec::new();
                for layer in vector::decode(&bytes, &["place"]) {
                    for f in layer.features.iter().filter(|f| f.kind == Kind::Point) {
                        let rank = match layer.text(f, "class") {
                            "city" => 0,
                            "town" => 1,
                            "village" => 2,
                            _ => continue,
                        };
                        let (Some(p), name) = (f.parts.first().and_then(|p| p.first()), layer.text(f, "name")) else { continue };
                        // Donde se escribe con otro alfabeto, el nombre en letras latinas.
                        let latin = layer.text(f, "name:latin");
                        let name = if latin.is_empty() { name } else { latin };
                        // Solo las del interior: las del margen llegan con la tesela vecina.
                        if name.is_empty() || p[0] < 0.0 || p[0] >= 1.0 || p[1] < 0.0 || p[1] >= 1.0 {
                            continue;
                        }
                        found.push(Place { name: name.to_string(), rank, pos: DVec3::new(x0 + p[0] as f64 * size, 0.0, z0 + p[1] as f64 * size) });
                    }
                }
                if done_tx.send(found).is_err() {
                    break;
                }
            }
        });
        Self { proj, list: Vec::new(), asked: HashSet::new(), jobs, done }
    }

    /// Pide las teselas alrededor de la cámara y recoge las que llegaron.
    pub fn update(&mut self, cam: DVec3) {
        if self.proj.world != World::Earth {
            return;
        }
        let center = self.proj.tile_at(ZOOM, cam.x, cam.z);
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                let (x, y) = (center.x as i64 + dx, center.y as i64 + dy);
                if x < 0 || y < 0 || x >= 1 << ZOOM || y >= 1 << ZOOM {
                    continue;
                }
                let key = TileKey { z: ZOOM, x: x as u32, y: y as u32 };
                if self.asked.insert(key) {
                    let _ = self.jobs.send(key);
                }
            }
        }
        for batch in self.done.try_iter() {
            self.list.extend(batch);
        }
    }

    pub fn nearest(&self, pos: DVec3) -> Option<&Place> {
        let flat = |p: &Place| (p.pos.x - pos.x).hypot(p.pos.z - pos.z);
        self.list.iter().min_by(|a, b| flat(a).total_cmp(&flat(b)))
    }
}
