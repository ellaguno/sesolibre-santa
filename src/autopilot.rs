//! Piloto automático: encadena rutinas de vuelo (repartir, volar rasante,
//! subir sobre las nubes, aterrizar a mirar, viajar al siguiente pueblo).

use glam::{DVec3, Vec3};

use crate::{
    flight::{Controls, Flight},
    places::Place,
};

/// Lo que el piloto sabe del mundo en este instante.
pub struct World<'a> {
    pub ground: &'a dyn Fn(f64, f64) -> Option<f32>,
    /// Altura de los edificios sobre el suelo en un punto (0 si no hay).
    pub roof: &'a dyn Fn(f64, f64) -> f32,
    /// Cierto donde se sabe que no hay edificios, bosque ni agua.
    pub clear: &'a dyn Fn(f64, f64) -> bool,
    pub places: &'a [Place],
    /// Chimenea pendiente más cercana, si hay.
    pub chimney: Option<DVec3>,
    pub cloud_top: f32,
    pub moon_dir: Vec3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Routine {
    Deliver,
    Skim,
    AboveClouds,
    Land,
    Travel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Landing {
    Approach,
    Final,
    Stop,
    Rest,
    Takeoff,
}

pub struct Autopilot {
    pub routine: Routine,
    /// Segundos dentro de la rutina.
    t: f32,
    landing: Landing,
    stage_t: f32,
    /// Franja elegida para aterrizar: inicio y rumbo.
    site: Option<(DVec3, f32)>,
    search_t: f32,
    low_t: f32,
    /// A dónde va el viaje (o el vuelo que eligió el usuario).
    pub destination: Option<(String, DVec3)>,
    /// Giro de cabeza que pide (yaw, pitch).
    pub look: (f32, f32),
}

fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn heading_to(from: DVec3, to: DVec3) -> f32 {
    ((to.x - from.x) as f32).atan2(-(to.z - from.z) as f32)
}

impl Autopilot {
    pub fn new(routine: Routine) -> Self {
        Self { routine, t: 0.0, landing: Landing::Approach, stage_t: 0.0, site: None, search_t: 0.0, low_t: 0.0, destination: None, look: (0.0, 0.0) }
    }

    pub fn parse(s: &str) -> Option<Routine> {
        Some(match s {
            "reparto" => Routine::Deliver,
            "rasante" => Routine::Skim,
            "nubes" => Routine::AboveClouds,
            "aterrizaje" => Routine::Land,
            "viaje" => Routine::Travel,
            _ => return None,
        })
    }

    pub fn label(&self) -> &'static str {
        match (self.routine, self.landing) {
            (Routine::Deliver, _) => "REPARTO",
            (Routine::Skim, _) => "VUELO RASANTE",
            (Routine::AboveClouds, _) => "SOBRE LAS NUBES",
            (Routine::Travel, _) => "VIAJE",
            (Routine::Land, Landing::Rest) => "DESCANSO EN TIERRA",
            (Routine::Land, Landing::Takeoff) => "DESPEGUE",
            (Routine::Land, _) => "ATERRIZAJE",
        }
    }

    /// Manda volar hacia un punto concreto.
    pub fn travel_to(&mut self, name: String, pos: DVec3) {
        self.destination = Some((name, pos));
        self.go(Routine::Travel);
    }

    fn go(&mut self, routine: Routine) {
        self.routine = routine;
        self.t = 0.0;
        self.landing = Landing::Approach;
        self.stage_t = 0.0;
        self.site = None;
        self.search_t = 0.0;
        self.low_t = 0.0;
    }

    fn next(&mut self) {
        self.destination = None;
        self.go(match self.routine {
            Routine::Deliver => Routine::Skim,
            Routine::Skim => Routine::AboveClouds,
            Routine::AboveClouds => Routine::Land,
            Routine::Land => Routine::Travel,
            Routine::Travel => Routine::Deliver,
        });
    }

    pub fn step(&mut self, f: &Flight, w: &World, dt: f32) -> Controls {
        self.t += dt;
        self.stage_t += dt;
        let s = &f.pose;
        let pos = s.pos;
        let dir = |yaw: f32, d: f32| (pos.x + (yaw.sin() * d) as f64, pos.z - (yaw.cos() * d) as f64);
        let ground_at = |yaw: f32, d: f32| {
            let (x, z) = dir(yaw, d);
            (w.ground)(x, z)
        };
        // Vuelo hacia un rumbo manteniendo al menos `clearance` sobre el
        // terreno que viene, o una altitud fija si es mayor.
        let fly = |heading: f32, altitude: f64, clearance: f32, speed: f32| {
            let reach = 400.0 + s.speed * 14.0;
            let mut floor = [0.0, 0.1, 0.25, 0.5, 1.0].into_iter().filter_map(|k| ground_at(s.yaw, reach * k)).fold(f32::MIN, f32::max);
            // Las torres cuentan como relieve: se pasa por encima.
            let (sy, cy) = s.yaw.sin_cos();
            for i in 0..18 {
                let d = i as f32 * 40.0;
                for side in [-25.0f32, 0.0, 25.0] {
                    let (x, z) = (pos.x + (sy * d + cy * side) as f64, pos.z + (-cy * d + sy * side) as f64);
                    let roof = (w.roof)(x, z);
                    if roof > 0.0 {
                        floor = floor.max((w.ground)(x, z).unwrap_or(floor) + roof);
                    }
                }
            }
            let want = altitude.max((floor + clearance) as f64);
            let pitch = (((want - pos.y) / 220.0) as f32).clamp(-0.30, 0.42);
            Controls {
                turn: (wrap(heading - s.yaw) * 1.6).clamp(-1.0, 1.0),
                climb: ((pitch - s.pitch) * 3.0).clamp(-1.0, 1.0),
                throttle: ((speed - f.cruise) / 12.0).clamp(-1.0, 1.0),
                boost: false,
            }
        };
        let nearest = w.places.iter().min_by(|a, b| a.pos.distance_squared(DVec3::new(pos.x, 0.0, pos.z)).total_cmp(&b.pos.distance_squared(DVec3::new(pos.x, 0.0, pos.z))));
        let flat_dist = |p: DVec3| (p.x - pos.x).hypot(p.z - pos.z);
        let wander = s.yaw + 0.35 * (self.t * 0.21).sin();
        self.look = (self.look.0 * (1.0 - dt), self.look.1 * (1.0 - dt));

        match self.routine {
            Routine::Deliver => {
                // Sobre los tejados, hacia la chimenea pendiente más cercana.
                let heading = match (w.chimney, nearest) {
                    (Some(c), _) if flat_dist(c) > 60.0 => heading_to(pos, c),
                    (None, Some(p)) if flat_dist(p.pos) > 700.0 => heading_to(pos, p.pos),
                    _ => wander,
                };
                self.look.1 += (-0.12 - self.look.1) * dt;
                if self.t > 55.0 {
                    self.next();
                }
                fly(heading, 0.0, 105.0, 42.0)
            }
            Routine::Skim => {
                // Pegado al relieve: de varios rumbos elige el más despejado.
                let mut best = (f32::MAX, s.yaw);
                for off in [-0.7f32, -0.35, 0.0, 0.35, 0.7] {
                    let high = [400.0, 1000.0, 1800.0, 2800.0].into_iter().filter_map(|d| ground_at(s.yaw + off, d)).fold(f32::MIN, f32::max);
                    let cost = high + off.abs() * 40.0;
                    if cost < best.0 {
                        best = (cost, s.yaw + off);
                    }
                }
                if self.t > 32.0 {
                    self.next();
                }
                fly(best.1, 0.0, 55.0, 68.0)
            }
            Routine::AboveClouds => {
                // Arriba, con la luna de frente.
                let heading = w.moon_dir.x.atan2(-w.moon_dir.z);
                let top = w.cloud_top as f64 + 420.0;
                if pos.y > top - 150.0 {
                    self.look.1 += (0.16 - self.look.1) * dt;
                    self.stage_t += 0.0;
                } else {
                    // El reloj de la rutina solo corre ya arriba.
                    self.stage_t = 0.0;
                }
                if self.stage_t > 30.0 || self.t > 240.0 {
                    self.next();
                }
                let mut c = fly(heading, top, 300.0, 105.0);
                if pos.y < top - 300.0 {
                    c.climb = ((0.5 - s.pitch) * 3.0).clamp(-1.0, 1.0);
                }
                c
            }
            Routine::Travel => {
                if self.destination.is_none() {
                    // El pueblo o ciudad más cercano que quede por delante y no encima.
                    let ahead = |p: &&Place| flat_dist(p.pos) > 9000.0 && wrap(heading_to(pos, p.pos) - s.yaw).abs() < 1.9;
                    let pick = w.places.iter().filter(ahead).min_by(|a, b| (flat_dist(a.pos) * (1.0 + a.rank as f64)).total_cmp(&(flat_dist(b.pos) * (1.0 + b.rank as f64))));
                    self.destination = pick.map(|p| (p.name.clone(), p.pos));
                }
                let (heading, left) = match &self.destination {
                    Some((_, p)) => (heading_to(pos, *p), flat_dist(*p)),
                    None => (wander, f64::MAX),
                };
                if left < 1500.0 || self.t > 150.0 || (self.destination.is_none() && self.t > 30.0) {
                    self.next();
                }
                fly(heading, 0.0, 330.0, 130.0)
            }
            Routine::Land => self.land(f, w, dt, &fly, &ground_at, nearest.map(|p| p.pos)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn land(&mut self, f: &Flight, w: &World, dt: f32, fly: &dyn Fn(f32, f64, f32, f32) -> Controls, _ground_at: &dyn Fn(f32, f32) -> Option<f32>, town: Option<DVec3>) -> Controls {
        let s = &f.pose;
        let stage = |me: &mut Self, l: Landing| {
            me.landing = l;
            me.stage_t = 0.0;
        };
        match self.landing {
            Landing::Approach => {
                // Buscar alrededor una franja llana sin casas, árboles ni agua
                // donde posarse y volver a salir, y alinearse con ella.
                let agl = f.agl.unwrap_or(500.0);
                let strip = |from: DVec3, yaw: f32, d0: f32, d1: f32| {
                    let (sy, cy) = yaw.sin_cos();
                    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                    let mut d = d0;
                    while d <= d1 {
                        for side in [-14.0f32, 0.0, 14.0] {
                            if !(w.clear)(from.x + (sy * d + cy * side) as f64, from.z + (-cy * d + sy * side) as f64) {
                                return false;
                            }
                        }
                        match (w.ground)(from.x + (sy * d) as f64, from.z - (cy * d) as f64) {
                            Some(h) => (lo, hi) = (lo.min(h), hi.max(h)),
                            None => return false,
                        }
                        d += 22.0;
                    }
                    hi - lo < 9.0
                };
                if self.site.is_none() && self.stage_t >= self.search_t {
                    self.search_t = self.stage_t + 1.5;
                    'rings: for r in (500..=2600).step_by(150) {
                        let mut best: Option<(f32, f32)> = None;
                        for k in 0..24 {
                            let b = k as f32 * std::f32::consts::TAU / 24.0;
                            let p = s.pos + DVec3::new((b.sin() * r as f32) as f64, 0.0, (-b.cos() * r as f32) as f64);
                            let turn = wrap(b - s.yaw).abs();
                            if best.is_none_or(|x| turn < x.0) && strip(p, b, 0.0, 720.0) {
                                best = Some((turn, b));
                            }
                        }
                        if let Some((_, b)) = best {
                            self.site = Some((s.pos + DVec3::new((b.sin() * r as f32) as f64, 0.0, (-b.cos() * r as f32) as f64), b));
                            break 'rings;
                        }
                    }
                }
                let heading = match (self.site, town) {
                    (Some((p, b)), _) => {
                        let (dx, dz) = ((s.pos.x - p.x) as f32, (s.pos.z - p.z) as f32);
                        let along = dx * b.sin() - dz * b.cos();
                        let across = dx * b.cos() + dz * b.sin();
                        if along > -120.0 {
                            // Se pasó sin poder bajar: buscar otra.
                            self.site = None;
                        }
                        b - (across / 140.0).clamp(-0.9, 0.9)
                    }
                    (None, Some(p)) if (p.x - s.pos.x).hypot(p.z - s.pos.z) > 2500.0 => heading_to(s.pos, p),
                    _ => s.yaw,
                };
                let touch = agl / 0.17;
                let free = strip(s.pos, s.yaw, touch - 90.0, touch + 330.0);
                if agl < 150.0 && s.speed < 45.0 && s.yaw_rate.abs() < 0.06 && free {
                    stage(self, Landing::Final);
                } else if self.low_t > 150.0 {
                    // No hay dónde: se deja para otra vez.
                    self.next();
                }
                if agl < 200.0 {
                    self.low_t += dt;
                }
                // Desde muy arriba, bajar primero con ganas.
                let mut c = fly(heading, 0.0, if self.site.is_some() { 40.0 } else { 60.0 }, if agl > 350.0 { 85.0 } else { 34.0 });
                if agl > 350.0 {
                    c.climb = ((-0.36 - s.pitch) * 3.0).clamp(-1.0, 1.0);
                }
                c
            }
            Landing::Final => {
                if f.grounded {
                    stage(self, Landing::Stop);
                }
                Controls { turn: 0.0, climb: ((-0.17 - s.pitch) * 3.0).clamp(-1.0, 1.0), throttle: ((24.0 - f.cruise) / 10.0).clamp(-1.0, 1.0), boost: false }
            }
            Landing::Stop => {
                if s.speed < 0.2 {
                    stage(self, Landing::Rest);
                }
                Controls { throttle: -1.0, ..Default::default() }
            }
            Landing::Rest => {
                // Quieto, mirando alrededor.
                let pan = 1.25 * (self.stage_t * 0.42).sin();
                self.look.0 += (pan - self.look.0) * (3.0 * dt).min(1.0);
                self.look.1 += (0.08 - self.look.1) * dt;
                if self.stage_t > 15.0 {
                    stage(self, Landing::Takeoff);
                }
                Controls::default()
            }
            Landing::Takeoff => {
                if !f.grounded && f.agl.is_some_and(|a| a > 45.0) {
                    self.next();
                }
                Controls {
                    throttle: if f.grounded { 1.0 } else { ((48.0 - f.cruise) / 12.0).clamp(-1.0, 1.0) },
                    climb: if f.grounded { 1.0 } else { ((0.22 - s.pitch) * 3.0).clamp(-1.0, 1.0) },
                    ..Default::default()
                }
            }
        }
    }
}
