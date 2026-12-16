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

pub struct Flight {
    pub pose: SleighPose,
    /// Posado sobre la nieve.
    pub grounded: bool,
    /// Velocidad de crucero elegida (m/s).
    pub cruise: f32,
    /// Altura sobre el terreno en el último paso, si se conoce.
    pub agl: Option<f32>,
}

/// Por debajo de esta velocidad el trineo se posa en vez de rebotar.
const LANDING_SPEED: f32 = 62.0;
const TAKEOFF_SPEED: f32 = 13.0;

impl Flight {
    pub fn new(pose: SleighPose) -> Self {
        Self { cruise: pose.speed, pose, grounded: false, agl: None }
    }

    /// Avanza un paso. `ground` da la altura del terreno en (x, z), si se conoce.
    pub fn update(&mut self, c: &Controls, dt: f32, ground: &dyn Fn(f64, f64) -> Option<f32>) {
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let s = &mut self.pose;
        let here = ground(s.pos.x, s.pos.z);
        let (sy, cy) = s.yaw.sin_cos();

        if self.grounded {
            let Some(g0) = here else { return };
            // Sobre la nieve: los renos tiran, los patines frenan.
            let accel = if c.throttle > 0.0 { 6.0 * c.throttle } else if c.throttle < 0.0 { -9.0 } else { -2.5 };
            s.speed = (s.speed + accel * dt).clamp(0.0, 32.0);
            let steer = c.turn * (0.2 + 0.5 * (s.speed / 8.0).min(1.0));
            s.yaw_rate += (steer - s.yaw_rate) * ease(4.0);
            s.yaw += s.yaw_rate * dt;
            s.pos.x += (sy * s.speed * dt) as f64;
            s.pos.z -= (cy * s.speed * dt) as f64;
            let g = ground(s.pos.x, s.pos.z).unwrap_or(g0);
            s.pos.y = g as f64 + 0.03;
            // El trineo se acomoda a la pendiente.
            let ahead = ground(s.pos.x + (sy * 3.0) as f64, s.pos.z - (cy * 3.0) as f64).unwrap_or(g);
            let right = ground(s.pos.x + (cy * 1.5) as f64, s.pos.z + (sy * 1.5) as f64).unwrap_or(g);
            s.pitch += (((ahead - g) / 3.0).atan() - s.pitch) * ease(6.0);
            s.roll += (((g - right) / 1.5).atan() - s.roll) * ease(6.0);
            s.pitch_rate = 0.0;
            s.air += (0.0 - s.air) * ease(3.0);
            self.agl = Some(0.0);
            if c.climb > 0.2 && s.speed > TAKEOFF_SPEED {
                self.grounded = false;
                self.cruise = s.speed.max(32.0);
                s.pitch = s.pitch.max(0.10);
                s.pitch_rate = 0.3;
            }
            return;
        }

        self.cruise = (self.cruise + c.throttle * 30.0 * dt).clamp(10.0, 170.0);
        s.speed += (self.cruise * if c.boost { 4.0 } else { 1.0 } - s.speed) * ease(0.9);
        s.yaw_rate += (c.turn * 0.55 - s.yaw_rate) * ease(2.2);
        s.pitch_rate += (c.climb * 0.40 - s.pitch_rate) * ease(2.5);
        s.yaw += s.yaw_rate * dt;
        s.pitch = (s.pitch + s.pitch_rate * dt).clamp(-0.75, 0.75);
        // El trineo se inclina hacia el giro, como un avión.
        s.roll += (s.yaw_rate * 0.95 - s.roll) * ease(3.0);
        s.air += (1.0 - s.air) * ease(1.5);
        let (sp, cp) = s.pitch.sin_cos();
        s.pos += (Vec3::new(sy * cp, sp, -cy * cp) * s.speed * dt).as_dvec3();
        self.agl = here.map(|g| (s.pos.y - g as f64) as f32);
        if let Some(g) = here {
            let agl = (s.pos.y - g as f64) as f32;
            if agl < 14.0 && s.pitch < 0.0 {
                // Cerca del suelo la bajada se suaviza sola.
                s.pitch = s.pitch.max(-agl.max(0.0) / 45.0 - 0.03);
            }
            if agl <= 0.05 {
                s.pos.y = g as f64 + 0.05;
                if s.speed < LANDING_SPEED {
                    self.grounded = true;
                    s.speed = s.speed.min(32.0);
                } else {
                    // Demasiado rápido para posarse: rebota en la nieve.
                    s.pitch = s.pitch.max(0.06);
                    s.pitch_rate = s.pitch_rate.max(0.12);
                }
            }
        }
    }
}

/// Cámara para una vista. `look` es el giro libre de la cabeza (yaw, pitch) en el asiento.
pub fn camera(s: &SleighPose, view: View, look: (f32, f32), fov_y: f32) -> Camera {
    let mut cam = Camera::new(s.to_world(sleigh::EYE), s.yaw + look.0, s.pitch - 0.07 + look.1);
    cam.fov_y = fov_y;
    cam.roll = s.roll * (1.0 - (look.0.abs() / 1.2).min(1.0));
    let (eye, target) = match view {
        View::Seat => return cam,
        View::Chase => (Vec3::new(0.0, 4.2, 10.5), Vec3::new(0.0, 1.3, -7.0)),
        View::Side => (Vec3::new(8.5, 2.3, -6.5), Vec3::new(0.0, 1.35, -6.5)),
        View::Front => (Vec3::new(3.2, 2.2, -19.0), Vec3::new(0.0, 1.4, -6.0)),
    };
    cam.pos = s.to_world(eye);
    cam.roll = 0.0;
    cam.look_at(s.to_world(target));
    cam
}
