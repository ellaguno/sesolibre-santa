//! Los tres mundos (Tierra, Polo Norte mágico y Luna) y lo que hay entre
//! ellos: posiciones aparentes de la Tierra y la Luna desde el trineo.

use glam::{DVec3, Vec3};

use crate::{astro::Sky, geo::{World, EARTH_RADIUS, MOON_RADIUS_M}};

/// Altura (m) a la que el terreno por teselas cede el paso a la esfera.
pub const SPACE: f64 = 130_000.0;
const MOON_DISTANCE: f64 = 384_400_000.0;
/// Distancia a la superficie lunar (en el cielo, agrandada) a la que se cambia de mundo.
pub const MOON_ARRIVAL: f64 = 900_000.0;

/// Datos de los astros para el cuadro.
#[derive(Clone, Copy)]
pub struct Heavens {
    pub world: World,
    /// 0 dentro de la atmósfera, 1 en el espacio.
    pub space: f32,
    /// Cortinilla: 1 se ve, 0 negro.
    pub fade: f32,
    /// Dirección al astro del cielo (la Luna, o la Tierra vista desde ella).
    pub orb: Vec3,
    /// Distancia a su centro, en radios suyos.
    pub orb_dist: f32,
    /// Centro de la Tierra respecto a la cámara, en radios terrestres.
    pub planet: Vec3,
    /// Latitud y longitud (rad) del punto de referencia.
    pub lat: f32,
    pub lon: f32,
    pub aurora: f32,
}

/// Posición de la cámara respecto al centro de la Tierra. `anchor` es el punto
/// (x, z) sobre el que empezó la subida.
fn from_center(pos: DVec3, anchor: (f64, f64)) -> DVec3 {
    DVec3::new(pos.x - anchor.0, pos.y + EARTH_RADIUS, pos.z - anchor.1)
}

/// Altura sobre el nivel del mar contando la redondez.
pub fn altitude(pos: DVec3, anchor: (f64, f64)) -> f64 {
    if pos.y < SPACE * 0.5 && (pos.x - anchor.0).hypot(pos.z - anchor.1) < 900_000.0 { pos.y } else { from_center(pos, anchor).length() - EARTH_RADIUS }
}

/// Vector (m) hacia el centro de la Tierra.
pub fn earth(pos: DVec3, anchor: (f64, f64)) -> DVec3 {
    -from_center(pos, anchor)
}

/// Vector (m) hacia el centro de la Luna y su radio aparente.
pub fn moon(pos: DVec3, anchor: (f64, f64), sky: &Sky, scale: f32) -> (DVec3, f64) {
    let to = sky.moon_dir.as_dvec3().normalize() * MOON_DISTANCE - (from_center(pos, anchor) - DVec3::Y * EARTH_RADIUS);
    (to, MOON_RADIUS_M * scale as f64)
}

/// Latitud y longitud (grados) que quedan debajo de un punto del espacio.
pub fn below(pos: DVec3, anchor: (f64, f64), lat: f64, lon: f64) -> (f64, f64) {
    let p = from_center(pos, anchor).normalize();
    let (s, c) = lat.to_radians().sin_cos();
    let (east, up, north) = (p.x, p.y, -p.z);
    let (z, x) = (s * up + c * north, c * up - s * north);
    (z.clamp(-1.0, 1.0).asin().to_degrees(), (lon + east.atan2(x).to_degrees() + 180.0).rem_euclid(360.0) - 180.0)
}

#[allow(clippy::too_many_arguments)]
pub fn heavens(world: World, pos: DVec3, anchor: (f64, f64), sky: &Sky, moon_scale: f32, lat: f64, lon: f64, fade: f32) -> Heavens {
    let mut h = Heavens { world, space: 0.0, fade, orb: sky.moon_dir, orb_dist: 1.0, planet: Vec3::NEG_Y, lat: lat.to_radians() as f32, lon: lon.to_radians() as f32, aurora: 0.0 };
    if world == World::Moon {
        // La Tierra, quieta sobre el horizonte, también agrandada.
        h.orb = Vec3::new(-0.35, 0.42, -0.84).normalize();
        h.orb_dist = (MOON_DISTANCE / (EARTH_RADIUS * 2.6)) as f32;
        return h;
    }
    let alt = altitude(pos, anchor);
    let k = (((alt - 45_000.0) / 70_000.0) as f32).clamp(0.0, 1.0);
    h.space = k * k * (3.0 - 2.0 * k);
    let (to, radius) = moon(pos, anchor, sky, moon_scale);
    h.orb = to.normalize().as_vec3();
    h.orb_dist = (to.length() / radius) as f32;
    h.planet = if alt < SPACE * 0.5 { Vec3::NEG_Y * (1.0 + (pos.y.max(0.0) / EARTH_RADIUS) as f32) } else { (-from_center(pos, anchor) / EARTH_RADIUS).as_vec3() };
    // Auroras en el Polo y, más tenues, en latitudes altas.
    h.aurora = if world == World::Pole { 1.0 } else { ((lat.abs() - 58.0) / 8.0).clamp(0.0, 0.8) as f32 };
    h
}

/// Luz en la Luna: el Sol bajo, para que los cráteres echen sombra.
pub fn moon_sky(sky: &Sky) -> Sky {
    let sun = Vec3::new(0.80, 0.34, -0.10).normalize();
    Sky { equ_to_world: sky.equ_to_world, sun_dir: sun, moon_dir: sun, moon_phase: 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_que_queda_debajo() {
        let (lat, lon) = below(DVec3::new(0.0, 2e6, 0.0), (0.0, 0.0), 47.0, 11.0);
        assert!((lat - 47.0).abs() < 1e-6 && (lon - 11.0).abs() < 1e-6);
        // Media vuelta hacia el sur, desde el ecuador: el polo.
        let (lat, _) = below(DVec3::new(0.0, -EARTH_RADIUS, 2.0 * EARTH_RADIUS), (0.0, 0.0), 0.0, 11.0);
        assert!((lat + 90.0).abs() < 1e-3, "{lat}");
        assert!((altitude(DVec3::new(0.0, 2e6, 0.0), (0.0, 0.0)) - 2e6).abs() < 1.0);
    }
}
