//! Mapa vectorial: teselas de OpenFreeMap (datos de OpenStreetMap en el
//! esquema OpenMapTiles), sin llave. Descarga con caché en disco y un
//! decodificador mínimo del formato Mapbox Vector Tile (protobuf).
//!
//! © Colaboradores de OpenStreetMap (ODbL); teselas de openfreemap.org.

use std::{sync::OnceLock, time::Duration};

use anyhow::{Context, Result};

use crate::{geo::TileKey, terrain::cache_dir};

const TILEJSON: &str = "https://tiles.openfreemap.org/planet";
/// Nivel más detallado que publica el servicio.
pub const MAX_ZOOM: u8 = 14;

fn get(url: &str) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).build().into();
    Ok(agent.get(url).call().with_context(|| url.to_string())?.body_mut().with_config().limit(32 << 20).read_to_vec()?)
}

/// Plantilla de URL de la versión vigente del planeta (se pide una vez).
fn template() -> Option<&'static str> {
    static T: OnceLock<Option<String>> = OnceLock::new();
    T.get_or_init(|| {
        let path = cache_dir().join("mapa/plantilla.txt");
        let fresh = get(TILEJSON).ok().and_then(|b| {
            let s = String::from_utf8(b).ok()?;
            let at = s.find("\"tiles\":[\"")? + 10;
            Some(s[at..at + s[at..].find('"')?].to_string())
        });
        match fresh {
            Some(t) => {
                let _ = std::fs::create_dir_all(path.parent().unwrap());
                let _ = std::fs::write(&path, &t);
                Some(t)
            }
            None => std::fs::read_to_string(&path).ok(),
        }
    })
    .as_deref()
}

/// Bytes de una tesela vectorial: del disco si ya se bajó; si no, de la red.
pub fn fetch(key: TileKey) -> Result<Vec<u8>> {
    let path = cache_dir().join(format!("mapa/{}/{}/{}.pbf", key.z, key.x, key.y));
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(bytes);
    }
    let url = template()
        .context("sin plantilla de teselas vectoriales")?
        .replace("{z}", &key.z.to_string())
        .replace("{x}", &key.x.to_string())
        .replace("{y}", &key.y.to_string());
    let bytes = get(&url)?;
    if let Some(dir) = path.parent() {
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
    Ok(bytes)
}

// ------------------------------------------------------------- protobuf

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed32([u8; 4]),
    Fixed64([u8; 8]),
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, i: 0 }
    }

    fn varint(&mut self) -> Option<u64> {
        let (mut r, mut s) = (0u64, 0);
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            r |= ((c & 127) as u64) << s;
            if c < 128 {
                return Some(r);
            }
            s += 7;
            if s > 63 {
                return None;
            }
        }
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }

    fn next(&mut self) -> Option<(u64, Field<'a>)> {
        if self.i >= self.b.len() {
            return None;
        }
        let key = self.varint()?;
        let f = match key & 7 {
            0 => Field::Varint(self.varint()?),
            1 => Field::Fixed64(self.take(8)?.try_into().ok()?),
            2 => {
                let n = self.varint()? as usize;
                Field::Bytes(self.take(n)?)
            }
            5 => Field::Fixed32(self.take(4)?.try_into().ok()?),
            _ => return None,
        };
        Some((key >> 3, f))
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Str(String),
    Num(f64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Point,
    Line,
    Polygon,
}

pub struct Feature {
    pub kind: Kind,
    tags: Vec<u32>,
    /// Anillos o líneas en unidades de tesela: (0,0) esquina noroeste, (1,1)
    /// sureste. Pueden salirse un poco: las teselas traen un margen.
    pub parts: Vec<Vec<[f32; 2]>>,
}

pub struct Layer {
    pub name: String,
    keys: Vec<String>,
    values: Vec<Value>,
    pub features: Vec<Feature>,
}

impl Layer {
    fn value(&self, f: &Feature, key: &str) -> Option<&Value> {
        f.tags.chunks_exact(2).find(|kv| self.keys.get(kv[0] as usize).is_some_and(|k| k == key)).and_then(|kv| self.values.get(kv[1] as usize))
    }

    pub fn text<'a>(&'a self, f: &Feature, key: &str) -> &'a str {
        match self.value(f, key) {
            Some(Value::Str(s)) => s,
            _ => "",
        }
    }

    pub fn number(&self, f: &Feature, key: &str) -> Option<f64> {
        match self.value(f, key) {
            Some(Value::Num(n)) => Some(*n),
            _ => None,
        }
    }
}

fn packed(b: &[u8]) -> Vec<u32> {
    let mut r = Reader::new(b);
    let mut out = Vec::with_capacity(b.len());
    while r.i < b.len() {
        match r.varint() {
            Some(v) => out.push(v as u32),
            None => break,
        }
    }
    out
}

fn geometry(cmds: &[u32], extent: f32) -> Vec<Vec<[f32; 2]>> {
    let zig = |v: u32| ((v >> 1) as i32) ^ -((v & 1) as i32);
    let (mut x, mut y) = (0i32, 0i32);
    let mut parts: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut i = 0;
    while i < cmds.len() {
        let (cmd, count) = (cmds[i] & 7, (cmds[i] >> 3) as usize);
        i += 1;
        match cmd {
            1 | 2 => {
                for _ in 0..count {
                    if i + 1 >= cmds.len() {
                        return parts;
                    }
                    x += zig(cmds[i]);
                    y += zig(cmds[i + 1]);
                    i += 2;
                    if cmd == 1 {
                        parts.push(Vec::new());
                    }
                    if let Some(p) = parts.last_mut() {
                        p.push([x as f32 / extent, y as f32 / extent]);
                    }
                }
            }
            _ => {} // 7 = cerrar anillo: el cierre queda implícito
        }
    }
    parts
}

/// Decodifica las capas pedidas de una tesela.
pub fn decode(bytes: &[u8], wanted: &[&str]) -> Vec<Layer> {
    let mut layers = Vec::new();
    let mut tile = Reader::new(bytes);
    while let Some((id, field)) = tile.next() {
        let (3, Field::Bytes(body)) = (id, field) else { continue };
        let mut layer = Layer { name: String::new(), keys: Vec::new(), values: Vec::new(), features: Vec::new() };
        let mut raw = Vec::new();
        let mut extent = 4096.0;
        let mut r = Reader::new(body);
        while let Some((id, field)) = r.next() {
            match (id, field) {
                (1, Field::Bytes(b)) => layer.name = String::from_utf8_lossy(b).into_owned(),
                (2, Field::Bytes(b)) => raw.push(b),
                (3, Field::Bytes(b)) => layer.keys.push(String::from_utf8_lossy(b).into_owned()),
                (4, Field::Bytes(b)) => {
                    let mut v = Reader::new(b);
                    layer.values.push(match v.next() {
                        Some((1, Field::Bytes(s))) => Value::Str(String::from_utf8_lossy(s).into_owned()),
                        Some((2, Field::Fixed32(f))) => Value::Num(f32::from_le_bytes(f) as f64),
                        Some((3, Field::Fixed64(f))) => Value::Num(f64::from_le_bytes(f)),
                        Some((4 | 5, Field::Varint(n))) => Value::Num(n as i64 as f64),
                        Some((6, Field::Varint(n))) => Value::Num(((n >> 1) as i64 ^ -((n & 1) as i64)) as f64),
                        Some((7, Field::Varint(n))) => Value::Num(n as f64),
                        _ => Value::Num(0.0),
                    });
                }
                (5, Field::Varint(e)) => extent = e as f32,
                _ => {}
            }
        }
        if !wanted.contains(&layer.name.as_str()) {
            continue;
        }
        for b in raw {
            let mut f = Feature { kind: Kind::Point, tags: Vec::new(), parts: Vec::new() };
            let mut r = Reader::new(b);
            while let Some((id, field)) = r.next() {
                match (id, field) {
                    (2, Field::Bytes(t)) => f.tags = packed(t),
                    (3, Field::Varint(k)) => {
                        f.kind = match k {
                            2 => Kind::Line,
                            3 => Kind::Polygon,
                            _ => Kind::Point,
                        }
                    }
                    (4, Field::Bytes(g)) => f.parts = geometry(&packed(g), extent),
                    _ => {}
                }
            }
            layer.features.push(f);
        }
        layers.push(layer);
    }
    layers
}

/// Área con signo de un anillo (positiva para los exteriores en coordenadas de tesela).
pub fn signed_area(ring: &[[f32; 2]]) -> f32 {
    let n = ring.len();
    (0..n).map(|i| (ring[i], ring[(i + 1) % n])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>() * 0.5
}

/// Máscara raster `n` x `n` de la tesela (fila norte primero).
pub struct Mask {
    pub n: usize,
    pub data: Vec<f32>,
}

impl Mask {
    pub fn new(n: usize) -> Self {
        Self { n, data: vec![0.0; n * n] }
    }

    /// Rellena polígonos con la regla par-impar (los huecos quedan vacíos).
    pub fn fill(&mut self, rings: &[Vec<[f32; 2]>], value: f32) {
        let n = self.n as f32;
        let mut xs: Vec<f32> = Vec::new();
        for row in 0..self.n {
            let y = (row as f32 + 0.5) / n;
            xs.clear();
            for ring in rings {
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if (a[1] <= y) != (b[1] <= y) {
                        xs.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
                    }
                }
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.chunks_exact(2) {
                let (x0, x1) = ((pair[0] * n - 0.5).ceil().max(0.0) as usize, ((pair[1] * n - 0.5).floor() + 1.0).clamp(0.0, n) as usize);
                for v in &mut self.data[row * self.n..][x0.min(self.n)..x1.max(x0).min(self.n)] {
                    *v = value;
                }
            }
        }
    }

    /// Pinta una línea con un ancho dado en unidades de tesela.
    pub fn stroke(&mut self, line: &[[f32; 2]], half_width: f32, value: f32) {
        let n = self.n as f32;
        for w in line.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = ((b[0] - a[0]).hypot(b[1] - a[1]) * n).ceil().max(1.0) as usize;
            let r = (half_width * n).ceil() as i32;
            for s in 0..=len {
                let t = s as f32 / len as f32;
                let (cx, cy) = (((a[0] + (b[0] - a[0]) * t) * n) as i32, ((a[1] + (b[1] - a[1]) * t) * n) as i32);
                for y in cy - r..=cy + r {
                    for x in cx - r..=cx + r {
                        if x >= 0 && y >= 0 && (x as usize) < self.n && (y as usize) < self.n {
                            self.data[y as usize * self.n + x as usize] = value;
                        }
                    }
                }
            }
        }
    }
}
