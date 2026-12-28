//! La estrella que guía a los Reyes Magos: se cuelga en lo alto del próximo
//! lugar y, al llegar, se corre hacia el siguiente.

use std::collections::HashSet;

use glam::{DVec3, Vec3, Vec4};

use crate::places::Place;

/// Altura (m) a la que cuelga sobre el lugar que señala.
const HEIGHT: f64 = 4600.0;
/// A esta distancia (m) ya se llegó.
const REACHED: f64 = 1500.0;

pub struct Guide {
    pub target: Option<(String, DVec3)>,
    seen: HashSet<String>,
    dir: Vec3,
    shine: f32,
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

impl Guide {
    pub fn new() -> Self {
        Self { target: None, seen: HashSet::new(), dir: Vec3::ZERO, shine: 0.0 }
    }

    /// Avanza un cuadro. `chosen` es el destino que ya se eligió, si lo hay.
    /// Devuelve el nombre del lugar nuevo cuando la estrella se corre a otro.
    pub fn update(&mut self, pos: DVec3, yaw: f32, chosen: Option<&(String, DVec3)>, places: &[Place], dt: f32) -> Option<String> {
        let mut moved = None;
        if let Some((name, _)) = self.target.take_if(|t| flat(pos, t.1) < REACHED) {
            self.seen.insert(name);
        }
        if let Some(c) = chosen {
            if self.target.as_ref().is_none_or(|t| t.0 != c.0) && flat(pos, c.1) >= REACHED {
                self.target = Some(c.clone());
            }
        } else if self.target.is_none() {
            let cost = |p: &Place| {
                let to = p.pos - pos;
                let off = (to.x as f32).atan2(-to.z as f32) - yaw;
                let off = off.sin().atan2(off.cos()).abs() as f64;
                flat(pos, p.pos) * (1.0 + 0.5 * p.rank as f64) * (1.0 + 0.7 * off)
            };
            let near = |p: &&Place| (4000.0..70_000.0).contains(&flat(pos, p.pos));
            let next = places.iter().filter(near).filter(|p| !self.seen.contains(&p.name)).min_by(|a, b| cost(a).total_cmp(&cost(b)));
            if next.is_none() && places.iter().any(|p| near(&p)) {
                // Ya se visitó todo lo de alrededor: vuelta a empezar.
                self.seen.clear();
            }
            self.target = next.map(|p| (p.name.clone(), p.pos));
            moved = next.map(|p| p.name.clone());
        }
        if let Some((_, to)) = &self.target {
            let d = flat(pos, *to).max(1.0);
            let el = (HEIGHT.atan2(d) as f32).clamp(0.25, 0.42);
            let (x, z) = (((to.x - pos.x) / d) as f32, ((to.z - pos.z) / d) as f32);
            let goal = Vec3::new(x * el.cos(), el.sin(), z * el.cos());
            // Se desliza por el cielo en vez de saltar.
            let k = if self.dir == Vec3::ZERO { 1.0 } else { 1.0 - (-1.1 * dt).exp() };
            self.dir = self.dir.lerp(goal, k).normalize_or(goal);
        }
        self.shine += (self.target.is_some() as u32 as f32 - self.shine) * (1.0 - (-1.5 * dt).exp());
        moved
    }

    pub fn light(&self) -> Vec4 {
        self.dir.extend(self.shine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasa_al_siguiente_pueblo() {
        let at = |name: &str, x: f64| Place { name: name.into(), rank: 1, pos: DVec3::new(x, 0.0, 0.0) };
        let list = [at("uno", 6000.0), at("dos", 14_000.0)];
        let mut g = Guide::new();
        let east = std::f32::consts::FRAC_PI_2;
        assert_eq!(g.update(DVec3::ZERO, east, None, &list, 0.1).as_deref(), Some("uno"));
        assert!(g.light().x > 0.5 && g.light().y > 0.25);
        assert_eq!(g.update(DVec3::new(3000.0, 0.0, 0.0), east, None, &list, 0.1), None);
        assert_eq!(g.update(DVec3::new(5900.0, 0.0, 0.0), east, None, &list, 0.1).as_deref(), Some("dos"));
        // Manda el destino elegido en el menú.
        g.update(DVec3::ZERO, east, Some(&("tres".into(), DVec3::new(0.0, 0.0, -9000.0))), &list, 0.1);
        assert_eq!(g.target.as_ref().unwrap().0, "tres");
    }
}
