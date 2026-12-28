//! Proyección: teselas Web Mercator -> plano local en metros alrededor del
//! origen del mundo (+X este, +Z sur). La escala se fija a la latitud del
//! origen, así que la distorsión crece al alejarse cientos de kilómetros.

use std::f64::consts::PI;

pub const EARTH_CIRCUMFERENCE: f64 = 40_075_016.686;
pub const EARTH_RADIUS: f64 = 6_371_000.0;
pub const MOON_RADIUS_M: f64 = 1_737_400.0;

/// Dónde se vuela. Solo la Tierra usa datos del mapa; los otros se inventan.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum World {
    Earth,
    Pole,
    Moon,
    /// El desierto de Oriente, de donde salen los Reyes Magos.
    Desert,
}

/// Latitud y longitud que se le suponen al campamento de los Reyes, para su cielo.
pub const DESERT: (f64, f64) = (31.0, 44.0);

impl World {
    /// Número con que lo distinguen los shaders: por encima de 1.5 no hay aire.
    pub fn code(self) -> f32 {
        match self {
            World::Earth => 0.0,
            World::Desert => 0.5,
            World::Pole => 1.0,
            World::Moon => 2.0,
        }
    }

    /// De qué mundo se salió al espacio, según el lugar guardado.
    pub fn at(lat: f64, lon: f64) -> Self {
        if lat > 85.0 {
            World::Pole
        } else if (lat, lon) == DESERT {
            World::Desert
        } else {
            World::Earth
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TileKey {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileKey {
    pub fn children(self) -> [TileKey; 4] {
        let (z, x, y) = (self.z + 1, self.x * 2, self.y * 2);
        [TileKey { z, x, y }, TileKey { z, x: x + 1, y }, TileKey { z, x, y: y + 1 }, TileKey { z, x: x + 1, y: y + 1 }]
    }
}

#[derive(Clone, Copy)]
pub struct Projection {
    pub world: World,
    u0: f64,
    v0: f64,
    /// Metros de mundo por unidad Mercator normalizada.
    scale: f64,
}

impl Projection {
    pub fn new(lat_deg: f64, lon_deg: f64) -> Self {
        let phi = lat_deg.to_radians();
        Self {
            world: World::Earth,
            u0: (lon_deg + 180.0) / 360.0,
            v0: (1.0 - (phi.tan() + 1.0 / phi.cos()).ln() / PI) * 0.5,
            scale: EARTH_CIRCUMFERENCE * phi.cos(),
        }
    }

    /// Proyección de un mundo. Los inventados comparten una escala fija, con el
    /// origen en el centro de una tesela de nivel 14.
    pub fn of(world: World, lat_deg: f64, lon_deg: f64) -> Self {
        if world == World::Earth {
            return Self::new(lat_deg, lon_deg);
        }
        let mid = (8192.0 + 0.5) / 16384.0;
        Self { world, u0: mid, v0: mid, scale: EARTH_CIRCUMFERENCE * 47.27f64.to_radians().cos() }
    }

    /// Radio del astro, para la curvatura.
    pub fn radius(&self) -> f64 {
        if self.world == World::Moon { MOON_RADIUS_M } else { EARTH_RADIUS }
    }

    /// Esquina noroeste (x, z) y lado en metros de una tesela.
    pub fn tile_bounds(&self, key: TileKey) -> (f64, f64, f64) {
        let n = (1u64 << key.z) as f64;
        ((key.x as f64 / n - self.u0) * self.scale, (key.y as f64 / n - self.v0) * self.scale, self.scale / n)
    }

    /// Latitud y longitud en grados del punto de mundo (x, z).
    pub fn lat_lon(&self, x: f64, z: f64) -> (f64, f64) {
        if self.world == World::Desert {
            return DESERT;
        }
        if self.world != World::Earth {
            return (90.0, 0.0);
        }
        let v = z / self.scale + self.v0;
        ((PI * (1.0 - 2.0 * v)).sinh().atan().to_degrees(), (x / self.scale + self.u0) * 360.0 - 180.0)
    }

    /// Tesela de nivel `z` que contiene el punto de mundo (x, z).
    pub fn tile_at(&self, z: u8, x: f64, zz: f64) -> TileKey {
        let n = (1u64 << z) as f64;
        let clamp = |v: f64| (v * n).floor().clamp(0.0, n - 1.0) as u32;
        TileKey { z, x: clamp((x / self.scale + self.u0).rem_euclid(1.0)), y: clamp(zz / self.scale + self.v0) }
    }
}
