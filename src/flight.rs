//! Vuelo del trineo y vistas de cámara. Modelo provisional: la fase de juego
//! lo sustituye por uno con inercia, aterrizaje y piloto automático.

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
    SleighPose { pos, yaw, pitch, roll: 0.0, yaw_rate: 0.0, pitch_rate: 0.0, speed: 45.0 }
}

/// Trineo colocado de modo que los ojos del pasajero queden en `eye` mirando a `look`.
pub fn sleigh_at(eye: DVec3, look: DVec3) -> SleighPose {
    let mut c = Camera::new(eye, 0.0, 0.0);
    c.look_at(look);
    let mut s = start(eye, c.yaw, c.pitch);
    s.pos -= (s.rotation() * sleigh::EYE).as_dvec3();
    s
}

/// Avanza el trineo un paso. `ground` es la altura del terreno bajo él, si se conoce.
pub fn update(s: &mut SleighPose, c: &Controls, dt: f32, ground: Option<f32>) {
    let ease = |rate: f32| 1.0 - (-rate * dt).exp();
    s.yaw_rate += (c.turn * 0.55 - s.yaw_rate) * ease(2.2);
    s.pitch_rate += (c.climb * 0.40 - s.pitch_rate) * ease(2.5);
    s.yaw += s.yaw_rate * dt;
    s.pitch = (s.pitch + s.pitch_rate * dt).clamp(-0.75, 0.75);
    // El trineo se inclina hacia el giro, como un avión.
    s.roll += (s.yaw_rate * 0.95 - s.roll) * ease(3.0);
    let cruise = (s.speed + c.throttle * 25.0 * dt).clamp(12.0, 160.0);
    s.speed = cruise;
    let step = s.speed * if c.boost { 4.0 } else { 1.0 } * dt;
    let (sy, cy) = s.yaw.sin_cos();
    let (sp, cp) = s.pitch.sin_cos();
    s.pos += (Vec3::new(sy * cp, sp, -cy * cp) * step).as_dvec3();
    if let Some(g) = ground {
        let floor = g as f64 + 1.0;
        if s.pos.y < floor {
            s.pos.y = floor;
            s.pitch = s.pitch.max(0.0);
            s.pitch_rate = s.pitch_rate.max(0.0);
        }
    }
}

/// Cámara para una vista. `look` es el giro libre de la cabeza (yaw, pitch) en el asiento.
pub fn camera(s: &SleighPose, view: View, look: (f32, f32), fov_y: f32) -> Camera {
    let mut cam = Camera::new(s.to_world(sleigh::EYE), s.yaw + look.0, s.pitch - 0.07 + look.1);
    cam.fov_y = fov_y;
    cam.roll = s.roll;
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
