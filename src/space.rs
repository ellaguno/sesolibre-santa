//! Los mundos (Tierra, Polo Norte mágico, Oriente y Luna) y lo que hay entre
//! ellos: posiciones aparentes de la Tierra y la Luna desde el trineo.

use glam::{DVec3, Mat3, Quat, Vec3, Vec4};

use crate::{team::{orientation, SleighPose}, astro::Sky, geo::{World, EARTH_RADIUS, MOON_RADIUS_M}};

/// Altura (m) a la que el terreno por teselas cede el paso a la esfera.
pub const SPACE: f64 = 130_000.0;
const MOON_DISTANCE: f64 = 384_400_000.0;
/// Distancia a la superficie lunar (en el cielo, agrandada) a la que se cambia de mundo.
pub const MOON_ARRIVAL: f64 = 300_000.0;
/// Altura sobre la Luna a la que se vuelve al espacio; algo más que la de llegada.
pub const MOON_EXIT: f64 = 165_000.0;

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
    /// Dirección a la estrella de los Reyes y su brillo (0 si no la hay).
    pub guide: Vec4,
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

/// Vector (m) hacia el centro de la Luna y su radio aparente.
pub fn moon(pos: DVec3, anchor: (f64, f64), sky: &Sky, scale: f32) -> (DVec3, f64) {
    let to = sky.moon_dir.as_dvec3().normalize() * MOON_DISTANCE - (from_center(pos, anchor) - DVec3::Y * EARTH_RADIUS);
    (to, MOON_RADIUS_M * scale as f64)
}

/// Vector (m) hacia lo alto del punto de donde se salió, rodeando la Tierra si
/// hace falta.
pub fn homeward(pos: DVec3, anchor: (f64, f64)) -> DVec3 {
    let mut to = DVec3::new(anchor.0, 105_000.0, anchor.1);
    let gap = pos - to;
    to.y += (0.25 * gap.length() - gap.y).max(0.0);
    to - pos
}

/// Giro que pone la Luna bajo los pies, con la Tierra en lo alto.
pub fn frame(sky: &Sky) -> Quat {
    Quat::from_rotation_arc(sky.moon_dir.normalize(), Vec3::NEG_Y)
}

/// Rumbo en la Luna para salir hacia la Tierra sin quedar ladeado al llegar a su cielo.
pub fn leave(frame: Quat) -> f32 {
    let f = frame.inverse() * Vec3::Y;
    let h = -(frame * (Vec3::Y - f * f.y));
    h.x.atan2(-h.z)
}

/// La misma postura vista desde un mundo girado.
pub fn turned(p: &SleighPose, by: Quat) -> SleighPose {
    let q = by * p.rotation();
    let (f, u) = (q * Vec3::NEG_Z, q * Vec3::Y);
    let (yaw, pitch) = (f.x.atan2(-f.z), f.y.clamp(-1.0, 1.0).asin());
    let flat = orientation(yaw, pitch, 0.0);
    SleighPose { yaw, pitch: pitch.clamp(-1.34, 1.34), roll: u.dot(flat * Vec3::X).atan2(u.dot(flat * Vec3::Y)), yaw_rate: 0.0, pitch_rate: 0.0, ..*p }
}

fn ease(a: f64, b: f64, x: f64) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0) as f32;
    t * t * (3.0 - 2.0 * t)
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
pub fn heavens(world: World, pos: DVec3, anchor: (f64, f64), sky: &Sky, moon_scale: f32, lat: f64, lon: f64, fade: f32, frame: Quat) -> Heavens {
    let mut h = Heavens { world, space: 0.0, fade, orb: sky.moon_dir, orb_dist: 1.0, planet: Vec3::NEG_Y, lat: lat.to_radians() as f32, lon: lon.to_radians() as f32, aurora: 0.0, guide: Vec4::ZERO };
    if world == World::Moon {
        // La Tierra, quieta sobre el horizonte, también agrandada.
        // Al alejarse toma el lugar y el tamaño que tiene desde el espacio.
        let k = ease(20_000.0, 110_000.0, pos.y);
        h.orb = Vec3::new(-0.35, 0.42, -0.84).normalize().lerp(frame * -sky.moon_dir.normalize(), k).normalize_or(Vec3::Y);
        h.orb_dist = (MOON_DISTANCE / EARTH_RADIUS) as f32 / (2.6 * (1.0 - k) + k);
        // El suelo se deshace en la esfera.
        h.space = ease(28_000.0, 95_000.0, pos.y);
        h.planet = Vec3::NEG_Y * (1.0 + (pos.y.max(0.0) / MOON_RADIUS_M) as f32);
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
/// Desde lo alto viene de donde se veía en el viaje.
pub fn moon_sky(sky: &Sky, frame: Quat, height: f64) -> Sky {
    let low = Vec3::new(0.80, 0.34, -0.10).normalize();
    let sun = low.lerp(frame * sky.sun_dir.normalize(), ease(20_000.0, 110_000.0, height)).normalize_or(low);
    Sky { equ_to_world: Mat3::from_quat(frame) * sky.equ_to_world, sun_dir: sun, moon_dir: sun, moon_phase: 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn girar_y_volver() {
        let p = SleighPose { roll: 0.2, ..crate::flight::start(DVec3::ZERO, 0.7, 0.5) };
        let by = Quat::from_rotation_arc(Vec3::new(0.3, 0.5, -0.7).normalize(), Vec3::NEG_Y);
        let q = turned(&turned(&p, by), by.inverse());
        assert!((q.yaw - p.yaw).abs() + (q.pitch - p.pitch).abs() + (q.roll - p.roll).abs() < 1e-3);
    }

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
