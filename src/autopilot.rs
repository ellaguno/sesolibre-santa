//! Piloto automático: encadena rutinas de vuelo (repartir, volar rasante,
//! subir sobre las nubes, aterrizar a mirar, viajar al siguiente pueblo).

use glam::{DVec3, Vec3};

use crate::{
    flight::{Controls, Flight},
    lang::t,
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
    /// Lugar que señala la estrella de los Reyes, si va con ellos.
    pub star: Option<&'a (String, DVec3)>,
    /// Chimenea pendiente más cercana, si hay.
    pub chimney: Option<DVec3>,
    pub cloud_top: f32,
    pub moon_dir: Vec3,
    /// Vector hacia el centro de la Luna (m), si se vuela en la Tierra.
    pub moon: Option<DVec3>,
    /// Vector hacia el centro de la Tierra, cuando se está en el espacio.
    pub home: Option<DVec3>,
    /// Rumbo con el que, al subir de la Luna, la Tierra queda de frente y derecha.
    pub leave: f32,
    /// Distancia a la superficie lunar, en radios de la Luna que se ve.
    pub moon_near: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Routine {
    Deliver,
    Skim,
    AboveClouds,
    Land,
    Travel,
    /// Subir al espacio y llegar a la Luna.
    Moon,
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
    /// Claro elegido para aterrizar.
    site: Option<DVec3>,
    search_t: f32,
    low_t: f32,
    /// A dónde va el viaje (o el vuelo que eligió el usuario).
    pub destination: Option<(String, DVec3)>,
    /// Giro de cabeza que pide (yaw, pitch).
    pub look: (f32, f32),
    /// En la Luna: sin nubes ni pueblos.
    pub airless: bool,
}

fn wrap(a: f32) -> f32 {
    (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn heading_to(from: DVec3, to: DVec3) -> f32 {
    ((to.x - from.x) as f32).atan2(-(to.z - from.z) as f32)
}

impl Autopilot {
    pub fn new(routine: Routine) -> Self {
        Self { routine, t: 0.0, landing: Landing::Approach, stage_t: 0.0, site: None, search_t: 0.0, low_t: 0.0, destination: None, look: (0.0, 0.0), airless: false }
    }

    pub fn parse(s: &str) -> Option<Routine> {
        Some(match s {
            "reparto" => Routine::Deliver,
            "rasante" => Routine::Skim,
            "nubes" => Routine::AboveClouds,
            "aterrizaje" => Routine::Land,
            "viaje" => Routine::Travel,
            "luna" => Routine::Moon,
            _ => return None,
        })
    }

    pub fn label(&self) -> &'static str {
        match (self.routine, self.landing) {
            (Routine::Deliver, _) => t("Reparto", "Deliveries"),
            (Routine::Skim, _) => t("Vuelo rasante", "Low flight"),
            (Routine::AboveClouds, _) => t("Sobre las nubes", "Above the clouds"),
            (Routine::Travel, _) => t("Viaje", "Trip"),
            (Routine::Moon, _) if self.airless => t("Rumbo a la Tierra", "Bound for Earth"),
            (Routine::Moon, _) => t("Rumbo a la Luna", "To the Moon"),
            (Routine::Land, Landing::Rest) => t("Descanso en tierra", "Resting"),
            (Routine::Land, Landing::Takeoff) => t("Despegue", "Take-off"),
            (Routine::Land, _) => t("Aterrizaje", "Landing"),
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
        if self.airless {
            self.go(match self.routine {
                Routine::Skim => Routine::Deliver,
                Routine::Deliver => Routine::Land,
                _ => Routine::Skim,
            });
            return;
        }
        self.go(match self.routine {
            Routine::Deliver => Routine::Skim,
            Routine::Skim => Routine::AboveClouds,
            Routine::AboveClouds => Routine::Land,
            Routine::Land => Routine::Travel,
            Routine::Travel | Routine::Moon => Routine::Deliver,
        });
    }

    pub fn step(&mut self, f: &Flight, w: &World, dt: f32) -> Controls {
        // El reloj de la rutina espera a que termine la bajada desde el espacio.
        if f.agl.is_none_or(|a| a < 4000.0) || matches!(self.routine, Routine::Moon | Routine::AboveClouds) {
            self.t += dt;
        }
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
            // Viniendo de muy alto baja en picada, frenando conforme llega.
            let above = (pos.y - want) as f32;
            let diving = above > 1500.0;
            let speed = if diving { speed.max(above * 0.35) } else { speed };
            let pitch = (((want - pos.y) / 220.0) as f32).clamp(if diving { -0.85 } else { -0.30 }, 0.42);
            Controls {
                turn: (wrap(heading - s.yaw) * 1.6).clamp(-1.0, 1.0),
                climb: ((pitch - s.pitch) * 3.0).clamp(-1.0, 1.0),
                throttle: ((speed - f.cruise) / (12.0 + f.cruise * 0.1)).clamp(-1.0, 1.0),
                ..Default::default()
            }
        };
        let nearest = w.places.iter().min_by(|a, b| a.pos.distance_squared(DVec3::new(pos.x, 0.0, pos.z)).total_cmp(&b.pos.distance_squared(DVec3::new(pos.x, 0.0, pos.z))));
        let flat_dist = |p: DVec3| (p.x - pos.x).hypot(p.z - pos.z);
        let wander = s.yaw + 0.35 * (self.t * 0.21).sin();
        self.look = (self.look.0 * (1.0 - dt), self.look.1 * (1.0 - dt));

        // En el espacio: derecho hacia un astro, a todo lo que dé.
        let aim = |to: DVec3| {
            let d = to.normalize();
            // Bajo, primero gana altura; luego apunta derecho.
            let pitch = if f.agl.is_some_and(|a| a < 120.0) { 0.35 } else { (d.y as f32).asin() };
            Controls {
                turn: (wrap(d.x.atan2(-d.z) as f32 - s.yaw) * 1.6).clamp(-1.0, 1.0),
                climb: ((pitch - s.pitch) * 3.0).clamp(-1.0, 1.0),
                throttle: 1.0,
                boost: f.agl.is_none_or(|a| a > 3000.0),
                ..Default::default()
            }
        };

        match self.routine {
            r if r != Routine::Moon && w.home.is_some() => aim(w.home.unwrap_or(DVec3::NEG_Y)),
            Routine::Deliver => {
                // Sobre los tejados, hacia la chimenea pendiente más cercana.
                let heading = match (w.chimney, nearest) {
                    (Some(c), _) if flat_dist(c) > 60.0 => heading_to(pos, c),
                    (None, _) if w.star.is_some_and(|s| flat_dist(s.1) > 700.0) => heading_to(pos, w.star.unwrap().1),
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
                    self.destination = w.star.cloned().or_else(|| pick.map(|p| (p.name.clone(), p.pos)));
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
            Routine::Moon => {
                if self.airless {
                    // De regreso: arriba y a todo lo que dé.
                    return Controls { climb: if f.grounded { 1.0 } else { ((1.25 - s.pitch) * 3.0).clamp(-1.0, 1.0) }, turn: (wrap(w.leave - s.yaw) * 1.6).clamp(-1.0, 1.0), throttle: 1.0, boost: f.agl.is_none_or(|a| a > 1500.0), ..Default::default() };
                }
                let Some(to) = w.moon else {
                    self.next();
                    return Controls::default();
                };
                if f.grounded {
                    return Controls { climb: 1.0, ..Default::default() };
                }
                // Al final levanta la nariz hacia el borde: se llega planeando y
                // no en picada.
                let mut c = aim(to);
                let k = ((1.3 - w.moon_near) / 1.2).clamp(0.0, 1.0);
                if k > 0.0 {
                    let want = ((to.normalize().y as f32).asin() + 0.62 * k * k * (3.0 - 2.0 * k)).min(1.3);
                    c.climb = ((want - s.pitch) * 3.0).clamp(-1.0, 1.0);
                }
                c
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
                // Buscar un claro sin casas, árboles ni agua: con que quepan
                // el trineo y los renos basta.
                if self.site.is_none() && self.stage_t >= self.search_t {
                    self.search_t = self.stage_t + 0.7;
                    let open = |p: DVec3| {
                        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                        for k in 0..9 {
                            let a = k as f32 * std::f32::consts::FRAC_PI_4;
                            let r = if k == 8 { 0.0 } else { 32.0 };
                            let (x, z) = (p.x + (a.sin() * r) as f64, p.z - (a.cos() * r) as f64);
                            if !(w.clear)(x, z) {
                                return false;
                            }
                            let Some(h) = (w.ground)(x, z) else { return false };
                            (lo, hi) = (lo.min(h), hi.max(h));
                        }
                        hi - lo < 7.0
                    };
                    'rings: for r in (250..=3000).step_by(90) {
                        // Primero lo que queda de frente.
                        for k in 0..24 {
                            let off = (k + 1) / 2 * if k % 2 == 0 { 1 } else { -1 };
                            let b = s.yaw + off as f32 * std::f32::consts::TAU / 24.0;
                            let p = s.pos + DVec3::new((b.sin() * r as f32) as f64, 0.0, (-b.cos() * r as f32) as f64);
                            if open(p) {
                                self.site = Some(p);
                                break 'rings;
                            }
                        }
                    }
                }
                let Some(p) = self.site else {
                    self.low_t += dt;
                    if self.low_t > 60.0 {
                        self.next();
                    }
                    let heading = town.filter(|p| (p.x - s.pos.x).hypot(p.z - s.pos.z) > 2500.0).map_or(s.yaw, |p| heading_to(s.pos, p));
                    return fly(heading, 0.0, 120.0, 80.0);
                };
                let left = (p.x - s.pos.x).hypot(p.z - s.pos.z) as f32;
                // Llega bajando en línea al claro y frena encima.
                if left < 25.0 + s.speed * 0.8 {
                    stage(self, Landing::Final);
                }
                let ground = (w.ground)(p.x, p.z).unwrap_or(0.0);
                fly(heading_to(s.pos, p), (ground + 25.0 + left * 0.18) as f64, 28.0, (left * 0.4).clamp(16.0, 85.0))
            }
            Landing::Final => {
                if f.grounded {
                    stage(self, Landing::Stop);
                }
                Controls { land: true, ..Default::default() }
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
