//! Vuelo del trineo: en el aire con inercia, y sobre la nieve cuando se posa.
//! También las vistas de cámara.

use glam::{DVec3, Vec3};

use crate::{
    camera::Camera,
    team::{sleigh, SleighPose},
};

#[derive(Default, Clone, Copy)]
pub struct Controls {
    /// -1 izquierda .. 1 derecha.
    pub turn: f32,
    /// -1 picar .. 1 subir.
    pub climb: f32,
    /// -1 frenar .. 1 acelerar.
    pub throttle: f32,
    pub boost: bool,
    /// Posarse aquí mismo.
    pub land: bool,
}

impl Controls {
    /// Alguien está moviendo los mandos.
    pub fn active(&self) -> bool {
        self.turn != 0.0 || self.climb != 0.0 || self.throttle != 0.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Desde el asiento del trineo.
    Seat,
    /// Detrás y arriba del trineo.
    Chase,
    /// De costado, a la altura del tiro.
    Side,
    /// De frente, viendo venir a los renos.
    Front,
}

impl View {
    pub fn next(self) -> Self {
        match self {
            View::Seat => View::Chase,
            View::Chase => View::Side,
            View::Side => View::Front,
            View::Front => View::Seat,
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "asiento" | "seat" => View::Seat,
            "detras" | "chase" => View::Chase,
            "lado" | "side" => View::Side,
            "frente" | "front" => View::Front,
            _ => return None,
        })
    }
}

pub fn start(pos: DVec3, yaw: f32, pitch: f32) -> SleighPose {
    SleighPose { pos, yaw, pitch, roll: 0.0, yaw_rate: 0.0, pitch_rate: 0.0, speed: 45.0, air: 1.0 }
}

/// Trineo colocado de modo que los ojos del pasajero queden en `eye` mirando a `look`.
pub fn sleigh_at(eye: DVec3, look: DVec3) -> SleighPose {
    let mut c = Camera::new(eye, 0.0, 0.0);
    c.look_at(look);
    let mut s = start(eye, c.yaw, c.pitch);
    s.pos -= (s.rotation() * sleigh::EYE).as_dvec3();
    s
}

/// Golpe contra el suelo o un edificio, para la nieve que salta y el sonido.
pub struct Hit {
    pub pos: DVec3,
    pub vel: Vec3,
    /// 0 apenas un roce, 1 a toda velocidad.
    pub power: f32,
}

/// Lo que hay debajo y alrededor del trineo.
pub struct Terrain<'a> {
    /// Altitud del terreno, si se conoce.
    pub ground: &'a dyn Fn(f64, f64) -> Option<f32>,
    /// Altitud del tejado, si ahí hay un edificio.
    pub roof: &'a dyn Fn(f64, f64) -> Option<f32>,
    /// Velocidad máxima a esta altura (m/s).
    pub limit: f32,
}

impl Terrain<'_> {
    /// Superficie donde se puede posar: el tejado si lo hay, o el suelo.
    fn floor(&self, x: f64, z: f64) -> Option<f32> {
        let g = (self.ground)(x, z)?;
        Some((self.roof)(x, z).map_or(g, |r| r.max(g)))
    }
}

pub struct Flight {
    pub pose: SleighPose,
    /// Posado sobre la nieve o un tejado.
    pub grounded: bool,
    /// Bajando a posarse por sí solo.
    pub landing: bool,
    /// Velocidad de crucero elegida (m/s).
    pub cruise: f32,
    /// Altura sobre el suelo o el tejado en el último paso, si se conoce.
    pub agl: Option<f32>,
    /// Velocidad vertical propia (m/s): el trineo flota, no planea.
    lift: f32,
    /// Sacudida tras un golpe, se apaga sola.
    pub shake: f32,
    pub hit: Option<Hit>,
}

/// Los renos van por delante: hasta aquí se busca con qué chocar (m).
const NOSE: f32 = 9.0;

impl Flight {
    pub fn new(pose: SleighPose) -> Self {
        Self { cruise: pose.speed, pose, grounded: false, landing: false, agl: None, lift: 0.0, shake: 0.0, hit: None }
    }

    /// Posado y quieto en el sitio.
    pub fn parked(mut pose: SleighPose) -> Self {
        (pose.speed, pose.air, pose.pitch, pose.roll) = (0.0, 0.0, 0.0, 0.0);
        Self { grounded: true, ..Self::new(pose) }
    }

    fn strike(&mut self, power: f32) {
        let (sy, cy) = self.pose.yaw.sin_cos();
        let v = self.pose.speed.min(40.0);
        self.hit = Some(Hit { pos: self.pose.pos, vel: Vec3::new(sy * v, 0.0, -cy * v), power: power.clamp(0.0, 1.0) });
        self.shake = self.shake.max(power.clamp(0.0, 1.0));
    }

    /// Avanza un paso.
    pub fn update(&mut self, c: &Controls, dt: f32, w: &Terrain) {
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        self.shake *= (-2.6 * dt).exp();
        if self.grounded {
            self.slide(c, dt, w);
            return;
        }
        if c.land {
            self.landing = true;
        } else if c.climb > 0.2 || c.throttle > 0.2 || c.boost {
            self.landing = false;
        }
        let here = w.floor(self.pose.pos.x, self.pose.pos.z);
        let height = here.map(|g| (self.pose.pos.y - g as f64) as f32);
        let s = &mut self.pose;

        // Acelera en proporción a lo que ya lleva: de un trote a miles de km/h
        // en unos segundos.
        let was = self.cruise;
        self.cruise = (self.cruise + c.throttle * (16.0 + was) * dt).clamp(0.0, w.limit);
        let mut target = (self.cruise * if c.boost { 4.0 } else { 1.0 }).min(w.limit);
        // Despacio es un globo: sube y baja sin avanzar.
        let hover = 1.0 - ((s.speed - 12.0) / 25.0).clamp(0.0, 1.0);
        let mut rise = c.climb * 14.0 * hover;
        let mut nod = c.climb * 0.55 * (1.0 - 0.8 * hover);
        if self.landing {
            let a = height.unwrap_or(400.0).max(0.0);
            // Frena y cae cada vez más suave conforme se acerca.
            target = target.min((a * 0.3).clamp(0.0, 90.0));
            self.cruise = self.cruise.min(target.max(12.0));
            rise = -(a * 0.9).clamp(2.2, 160.0);
            nod = (-(a / 260.0).min(0.35) - s.pitch) * 2.0;
        } else if hover > 0.0 && c.climb == 0.0 {
            nod = -s.pitch * hover;
        }
        let brake = if target < s.speed { 2.2 } else { 1.3 };
        s.speed += (target - s.speed) * ease(brake);
        self.lift += (rise - self.lift) * ease(3.5);
        s.yaw_rate += (c.turn * 0.8 - s.yaw_rate) * ease(3.2);
        s.pitch_rate += (nod - s.pitch_rate) * ease(3.5);
        s.yaw += s.yaw_rate * dt;
        s.pitch = (s.pitch + s.pitch_rate * dt).clamp(-1.35, 1.35);
        // Se inclina hacia el giro, más cuanto más corre.
        let lean = 0.35 + 0.6 * (s.speed / 45.0).min(1.0);
        // Muy ladeado (al cruzar entre la Tierra y la Luna) se endereza sin prisa.
        s.roll += (s.yaw_rate * lean - s.roll) * ease(if s.roll.abs() > 1.0 { 0.7 } else { 3.5 });
        s.air += (1.0 - s.air) * ease(2.5);

        let (sy, cy) = s.yaw.sin_cos();
        let (sp, cp) = s.pitch.sin_cos();
        let vel = Vec3::new(sy * cp, sp, -cy * cp) * s.speed + Vec3::Y * self.lift;
        let step = vel.length() * dt;
        let from = s.pos;

        // Contra qué choca por el camino: se mira cada pocos metros para que
        // ni a gran velocidad se atraviese una pared.
        let low = height.is_none_or(|h| h < 260.0 + step * 2.0);
        if low && s.speed > 0.5 {
            let reach = step.min(1500.0) + NOSE;
            let n = (reach / 6.0).ceil().clamp(1.0, 160.0) as usize;
            let dir = (vel / vel.length().max(1e-3)).as_dvec3();
            for i in 1..=n {
                let p = from + dir * (reach * i as f32 / n as f32) as f64;
                let Some(top) = (w.roof)(p.x, p.z) else { continue };
                let over = top as f64 - p.y;
                let base = (w.ground)(p.x, p.z).unwrap_or(top);
                if over <= 3.5 || p.y < base as f64 - 2.0 {
                    continue;
                }
                // De frente contra la pared: se frena en seco, rebota un poco
                // y baja pegado a la fachada hasta la calle.
                let power = s.speed / 70.0;
                s.pos = p - dir * (NOSE + 2.5) as f64;
                if (s.pos - from).dot(dir) < 0.0 && (s.pos - from).length() > 4.0 {
                    s.pos = from;
                }
                self.strike(0.35 + power);
                let s = &mut self.pose;
                s.speed = 0.0;
                s.pitch = 0.22;
                s.pitch_rate = -0.2;
                self.cruise = 0.0;
                self.lift = 2.0;
                self.landing = true;
                return;
            }
        }

        s.pos += (vel * dt).as_dvec3();
        let floor = w.floor(s.pos.x, s.pos.z);
        self.agl = floor.map(|g| (s.pos.y - g as f64) as f32);
        let Some(g) = floor else { return };
        let agl = (s.pos.y - g as f64) as f32;
        if agl < 10.0 && s.pitch < -0.1 && s.speed < 70.0 {
            // Al final levanta la nariz.
            s.pitch += (-0.06 - s.pitch) * ease(5.0);
        }
        if agl <= 0.05 {
            // Toca: se posa ahí mismo, a la velocidad que venga.
            let down = (-vel.y).max(0.0);
            s.pos.y = g as f64 + 0.03;
            let power = down / 45.0 + s.speed / 260.0;
            s.speed = (s.speed * cp).min(58.0);
            self.lift = 0.0;
            self.cruise = 14.0;
            self.landing = false;
            self.grounded = true;
            self.agl = Some(0.0);
            self.strike(power);
        }
    }

    /// Sobre la nieve: los renos tiran, los patines frenan.
    fn slide(&mut self, c: &Controls, dt: f32, w: &Terrain) {
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let s = &mut self.pose;
        let Some(g0) = w.floor(s.pos.x, s.pos.z) else { return };
        let accel = if c.throttle > 0.0 { 9.0 * c.throttle * (1.0 - s.speed / 34.0) } else { -(if c.throttle < 0.0 { 12.0 } else { 3.5 }) - 1.5 * s.speed };
        s.speed = (s.speed + accel * dt).max(0.0);
        // Casi parado puede girar sobre sí mismo.
        let steer = c.turn * (0.5 + 0.3 * (s.speed / 8.0).min(1.0));
        s.yaw_rate += (steer - s.yaw_rate) * ease(5.0);
        s.yaw += s.yaw_rate * dt;
        let (sy, cy) = s.yaw.sin_cos();
        let to = s.pos + DVec3::new((sy * s.speed * dt) as f64, 0.0, (-cy * s.speed * dt) as f64);
        let g = w.floor(to.x, to.z).unwrap_or(g0);
        self.agl = Some(0.0);
        // Una pared por delante lo detiene.
        let nose = s.speed > 0.3 && (w.roof)(to.x + (sy * NOSE) as f64, to.z - (cy * NOSE) as f64).is_some_and(|r| r > g + 2.5);
        if nose || g - g0 > 2.0 {
            let power = s.speed / 40.0;
            s.speed = 0.0;
            if power > 0.1 {
                self.strike(power);
            }
            return;
        }
        s.pos = to;
        if g0 - g > 1.5 {
            // Se acabó el tejado: baja flotando.
            self.grounded = false;
            self.landing = true;
            self.cruise = s.speed;
            return;
        }
        s.pos.y = g as f64 + 0.03;
        // Se acomoda a la pendiente; los escalones no cuentan.
        let probe = |x: f64, z: f64| w.floor(x, z).filter(|h| (h - g).abs() < 2.0).unwrap_or(g);
        let ahead = probe(s.pos.x + (sy * 2.5) as f64, s.pos.z - (cy * 2.5) as f64);
        let right = probe(s.pos.x + (cy * 1.2) as f64, s.pos.z + (sy * 1.2) as f64);
        s.pitch += (((ahead - g) / 2.5).atan() - s.pitch) * ease(7.0);
        s.roll += (((g - right) / 1.2).atan() - s.roll) * ease(7.0);
        s.pitch_rate = 0.0;
        s.air += (0.0 - s.air) * ease(4.0);
        if c.climb > 0.2 {
            self.hop();
        }
    }

    /// Despega de un salto, sin carrera.
    pub fn hop(&mut self) {
        let s = &mut self.pose;
        self.grounded = false;
        self.landing = false;
        self.cruise = s.speed.max(16.0);
        self.lift = 7.0;
        s.pitch = s.pitch.max(0.08);
        s.pitch_rate = 0.25;
    }
}

/// Cámara para una vista. `look` es el giro libre de la cabeza (yaw, pitch) en el asiento.
pub fn camera(s: &SleighPose, view: View, look: (f32, f32), fov_y: f32, rider: Option<crate::team::King>) -> Camera {
    let mounted = rider.is_some();
    let mut cam = Camera::new(s.to_world(rider.map_or(sleigh::EYE, |k| k.eye())), s.yaw + look.0, s.pitch - 0.07 + look.1);
    if mounted {
        // La mirada más baja, para ver el cuello del animal.
        cam.pitch -= 0.06;
    }
    cam.fov_y = fov_y;
    cam.roll = s.roll * (1.0 - (look.0.abs() / 1.2).min(1.0));
    let (eye, target) = match view {
        View::Seat => return cam,
        // Más lejos, para que quepan los tres.
        View::Chase if mounted => (Vec3::new(0.0, 5.2, 9.5), Vec3::new(0.2, 1.9, -6.0)),
        View::Side if mounted => (Vec3::new(-8.6, 2.9, 1.4), Vec3::new(0.0, 1.7, -2.2)),
        View::Front if mounted => (Vec3::new(0.6, 3.0, -14.0), Vec3::new(0.4, 1.8, -3.0)),
        View::Chase => (Vec3::new(0.0, 3.9, 8.2), Vec3::new(0.0, 1.3, -7.0)),
        View::Side => (Vec3::new(8.5, 2.3, -6.5), Vec3::new(0.0, 1.35, -6.5)),
        View::Front => (Vec3::new(3.5, 2.9, -8.5), Vec3::new(-0.2, 1.3, -1.6)),
    };
    cam.pos = s.to_world(eye);
    cam.roll = 0.0;
    cam.look_at(s.to_world(target));
    cam
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn fly(f: &mut Flight, c: &Controls, seconds: f32, roof: &dyn Fn(f64, f64) -> Option<f32>) -> f32 {
        let mut t = 0.0;
        while t < seconds && !f.grounded {
            f.update(c, DT, &Terrain { ground: &|_, _| Some(0.0), roof, limit: 5000.0 });
            t += DT;
        }
        t
    }

    fn at(y: f64, speed: f32, pitch: f32) -> Flight {
        let mut p = start(DVec3::new(0.0, y, 0.0), 0.0, pitch);
        p.speed = speed;
        Flight::new(p)
    }

    #[test]
    fn aterriza_pronto() {
        let mut f = at(400.0, 60.0, 0.0);
        let t = fly(&mut f, &Controls { land: true, ..Default::default() }, 30.0, &|_, _| None);
        assert!(f.grounded && t < 13.0, "{t} s");
        assert!(f.pose.pos.z.abs() < 450.0, "recorrió {} m", -f.pose.pos.z);
    }

    #[test]
    fn golpe_contra_el_suelo() {
        let mut f = at(300.0, 900.0, -0.9);
        fly(&mut f, &Controls::default(), 5.0, &|_, _| None);
        assert!(f.grounded && f.pose.pos.y < 0.1);
        assert!(f.hit.as_ref().is_some_and(|h| h.power > 0.9));
        // En tierra se detiene en pocos segundos.
        for _ in 0..240 {
            f.update(&Controls::default(), DT, &Terrain { ground: &|_, _| Some(0.0), roof: &|_, _| None, limit: 5000.0 });
        }
        assert!(f.pose.speed < 0.5, "{}", f.pose.speed);
    }

    #[test]
    fn no_atraviesa_edificios() {
        // Una torre de 60 m, 20 m de fondo, a 500 m de distancia.
        let tower = |x: f64, z: f64| (x.abs() < 15.0 && (-520.0..-500.0).contains(&z)).then_some(60.0);
        for speed in [30.0, 300.0, 3000.0] {
            let mut f = at(30.0, speed, 0.0);
            let t = fly(&mut f, &Controls::default(), 60.0, &tower);
            assert!(f.grounded, "a {speed} m/s sigue volando tras {t} s");
            assert!(f.pose.pos.z > -500.0, "atravesó la torre a {speed} m/s: z = {}", f.pose.pos.z);
            assert!(f.pose.pos.y < 0.1);
        }
    }

    #[test]
    fn se_posa_en_un_tejado_y_despega() {
        let roof = |_: f64, _: f64| Some(20.0);
        let mut f = at(80.0, 20.0, 0.0);
        fly(&mut f, &Controls { land: true, ..Default::default() }, 30.0, &roof);
        assert!(f.grounded && (f.pose.pos.y - 20.0).abs() < 0.1);
        f.hop();
        for _ in 0..180 {
            f.update(&Controls { climb: 1.0, ..Default::default() }, DT, &Terrain { ground: &|_, _| Some(0.0), roof: &roof, limit: 5000.0 });
        }
        assert!(f.pose.pos.y > 40.0);
    }

    #[test]
    fn acelera_sin_tope() {
        let mut f = at(5000.0, 45.0, 0.0);
        fly(&mut f, &Controls { throttle: 1.0, ..Default::default() }, 8.0, &|_, _| None);
        assert!(f.pose.speed > 3000.0, "{} m/s", f.pose.speed);
    }
}
