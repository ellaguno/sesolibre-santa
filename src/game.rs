//! El juego: une vuelo, piloto automático, destinos y letrero. Lo usan igual
//! la ventana y la captura de video.

use glam::DVec3;

use crate::{
    autopilot::{Autopilot, Routine, World},
    camera::Camera,
    flight::{self, Controls, Flight, View},
    hud::{self, Hud, HudVertex},
    places::{self, Places},
    renderer::Renderer,
    Settings, Start,
};

enum Target {
    /// Volar hasta ahí con el piloto automático.
    Fly(DVec3),
    /// Saltar a otra parte del mundo (latitud, longitud).
    Jump(f64, f64),
}

struct Entry {
    label: String,
    detail: String,
    target: Target,
}

pub struct Menu {
    entries: Vec<Entry>,
    near: usize,
    sel: usize,
}

const MENU_ROWS: usize = 12;

pub struct Game {
    pub settings: Settings,
    pub flight: Flight,
    pub pilot: Autopilot,
    /// Piloto automático al mando.
    pub auto: bool,
    /// Trineo clavado en su sitio (tomas fijas de captura).
    pub frozen: bool,
    /// Falso hasta conocer el relieve bajo el punto de partida.
    pub placed: bool,
    altitude: f64,
    pub view: View,
    fov: f32,
    /// Giro de la cabeza en el asiento (yaw, pitch).
    pub head: (f32, f32),
    /// El usuario está mirando alrededor con el ratón.
    pub looking: bool,
    pub places: Places,
    pub menu: Option<Menu>,
    pub show_hud: bool,
    jump: Option<(String, f64, f64)>,
    place_name: String,
    delivered_before: u32,
    notice: Option<(String, f32)>,
}

fn origin_pose() -> crate::team::SleighPose {
    flight::start(DVec3::new(0.0, 1500.0, 0.0), 1.22, 0.0)
}

impl Game {
    pub fn new(settings: Settings, start: &Start) -> Self {
        let frozen = start.sleigh.is_some() && start.routine.is_none() && start.frozen;
        Self {
            places: Places::new(settings.lat, settings.lon),
            settings,
            flight: Flight::new(start.sleigh.unwrap_or_else(origin_pose)),
            pilot: Autopilot::new(start.routine.unwrap_or(Routine::Deliver)),
            auto: !start.manual,
            frozen,
            placed: start.sleigh.is_some(),
            altitude: start.altitude,
            view: start.view,
            fov: start.fov,
            head: (0.0, 0.0),
            looking: false,
            menu: None,
            show_hud: start.hud,
            jump: None,
            place_name: String::new(),
            delivered_before: 0,
            notice: None,
        }
    }

    pub fn camera(&self) -> Camera {
        flight::camera(&self.flight.pose, self.view, self.head, self.fov)
    }

    pub fn delivered(&self, renderer: &Renderer) -> u32 {
        self.delivered_before + renderer.town.life.delivered
    }

    /// Salta a un destino del mundo por nombre.
    pub fn jump_to(&mut self, name: &str) -> bool {
        let wanted = places::plain(name);
        match places::WORLD.iter().find(|(n, ..)| places::plain(n) == wanted) {
            Some(&(n, lat, lon)) => {
                self.jump = Some((places::plain(n), lat, lon));
                true
            }
            None => false,
        }
    }

    pub fn next_routine(&mut self) {
        let next = match self.pilot.routine {
            Routine::Deliver => Routine::Skim,
            Routine::Skim => Routine::AboveClouds,
            Routine::AboveClouds => Routine::Land,
            Routine::Land => Routine::Travel,
            Routine::Travel => Routine::Deliver,
        };
        // En tierra el aterrizaje tiene que terminar con su despegue.
        if !self.flight.grounded {
            self.pilot = Autopilot::new(next);
        }
        self.auto = true;
    }

    // ------------------------------------------------------------- destinos

    pub fn open_menu(&mut self) {
        let pos = self.flight.pose.pos;
        let dist = |p: DVec3| (p.x - pos.x).hypot(p.z - pos.z);
        let mut near: Vec<&places::Place> = self.places.list.iter().filter(|p| (2500.0..90_000.0).contains(&dist(p.pos))).collect();
        near.sort_by(|a, b| (dist(a.pos) * (1.0 + 0.6 * a.rank as f64)).total_cmp(&(dist(b.pos) * (1.0 + 0.6 * b.rank as f64))));
        near.truncate(MENU_ROWS);
        near.sort_by(|a, b| dist(a.pos).total_cmp(&dist(b.pos)));
        let mut entries: Vec<Entry> = near
            .iter()
            .map(|p| Entry { label: p.name.chars().take(15).collect(), detail: format!("{:.0} KM", dist(p.pos) / 1000.0), target: Target::Fly(p.pos) })
            .collect();
        let near = entries.len();
        entries.extend(places::WORLD.iter().map(|&(n, lat, lon)| Entry { label: places::plain(n), detail: String::new(), target: Target::Jump(lat, lon) }));
        let sel = self.menu.as_ref().map_or(0, |m| m.sel.min(entries.len() - 1));
        self.menu = Some(Menu { entries, near, sel });
    }

    pub fn menu_move(&mut self, by: i32) {
        if let Some(m) = self.menu.as_mut() {
            m.sel = (m.sel as i32 + by).rem_euclid(m.entries.len() as i32) as usize;
        }
    }

    pub fn menu_accept(&mut self) {
        let Some(m) = self.menu.take() else { return };
        let e = &m.entries[m.sel];
        match e.target {
            Target::Fly(p) => {
                self.auto = true;
                if self.flight.grounded {
                    self.notice = Some(("DESPEGA PRIMERO".into(), 4.0));
                } else {
                    self.pilot.travel_to(e.label.clone(), p);
                }
            }
            Target::Jump(lat, lon) => self.jump = Some((e.label.clone(), lat, lon)),
        }
    }

    // ----------------------------------------------------------------- paso

    /// Avanza un cuadro y devuelve la cámara. Con `block` espera a que el
    /// mundo termine de cargar (captura determinista).
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, manual: &Controls, dt: f32, time: f32, block: bool) -> Camera {
        if let Some((name, lat, lon)) = self.jump.take() {
            // Se conserva la hora solar: allá también es de noche.
            self.settings.unix_start -= (lon - self.settings.lon) / 360.0 * 86_400.0;
            self.settings.lat = lat;
            self.settings.lon = lon;
            self.delivered_before += renderer.town.life.delivered;
            renderer.relocate(device, lat, lon);
            self.places = Places::new(lat, lon);
            self.flight = Flight::new(origin_pose());
            self.pilot = Autopilot::new(Routine::Deliver);
            self.placed = false;
            self.frozen = false;
            self.altitude = 380.0;
            self.place_name.clear();
            self.notice = Some((format!("RUMBO A {name}"), 6.0));
        }
        if !self.placed {
            if block {
                renderer.settle(device, queue, &self.camera());
            }
            let p = self.flight.pose.pos;
            if let Some(h) = renderer.terrain.height_at(p.x, p.z) {
                self.flight.pose.pos.y = h as f64 + self.altitude;
                self.placed = true;
            }
        }
        if self.placed && !self.frozen {
            let terrain = &renderer.terrain;
            let ground = |x: f64, z: f64| terrain.height_at(x, z);
            let town = &renderer.town;
            let clear = |x: f64, z: f64| town.built(x, z) == Some(false) && terrain.covered(x, z) == Some(false);
            let controls = if self.auto {
                let world = World {
                    ground: &ground,
                    clear: &clear,
                    roof: &|x, z| town.roof(x, z).unwrap_or(0.0),
                    places: &self.places.list,
                    chimney: renderer.town.nearest_chimney(self.flight.pose.pos),
                    cloud_top: self.settings.cloud_base + 1400.0,
                    moon_dir: self.settings.sky(time).moon_dir,
                };
                self.pilot.step(&self.flight, &world, dt)
            } else {
                *manual
            };
            self.flight.update(&controls, dt, &ground);
        }
        if !self.looking {
            let want = if self.auto && !self.frozen { self.pilot.look } else { (0.0, 0.0) };
            let k = 1.0 - (-3.0 * dt).exp();
            self.head.0 += (want.0 - self.head.0) * k;
            self.head.1 += (want.1 - self.head.1) * k;
        }
        if let Some((_, left)) = self.notice.as_mut() {
            *left -= dt;
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        renderer.town.life.dropping = self.flight.agl.is_none_or(|a| a > 35.0);
        let camera = self.camera();
        if block {
            renderer.settle(device, queue, &camera);
        } else {
            renderer.update(device, queue, &camera);
        }
        self.places.update(self.flight.pose.pos);
        if let Some(p) = self.places.nearest(self.flight.pose.pos) {
            let d = (p.pos.x - self.flight.pose.pos.x).hypot(p.pos.z - self.flight.pose.pos.z);
            self.place_name = if d < 3500.0 { format!("SOBRE {}", p.name) } else { format!("{} A {:.0} KM", p.name, d / 1000.0) };
        }
        camera
    }

    /// Estado del juego que oye el sonido.
    pub fn scene(&self, renderer: &Renderer) -> crate::audio::Scene {
        let p = &self.flight.pose;
        crate::audio::Scene { speed: if self.frozen { 45.0 } else { p.speed }, air: p.air, delivered: self.delivered(renderer) }
    }

    // -------------------------------------------------------------- letrero

    pub fn hud(&self, w: u32, h: u32, renderer: &Renderer) -> Vec<HudVertex> {
        let mut hud = Hud::new(w, h);
        if !self.show_hud && self.menu.is_none() {
            return hud.verts;
        }
        let s = (h as f32 / 400.0).round().max(1.0);
        let line = 10.0 * s;
        let pad = 6.0 * s;
        let pose = &self.flight.pose;
        if self.show_hud {
            let mode = if !self.placed {
                "CARGANDO EL MUNDO".to_string()
            } else if self.frozen {
                "TOMA FIJA".to_string()
            } else if self.auto {
                format!("PILOTO AUTOMATICO: {}", self.pilot.label())
            } else if self.flight.grounded {
                "MANUAL: EN TIERRA".to_string()
            } else {
                "VUELO MANUAL".to_string()
            };
            let mut lines = vec![(hud::GOLD, self.place_name.clone()), (hud::WHITE, mode)];
            if let (true, Some((name, p))) = (self.auto, &self.pilot.destination) {
                let d = (p.x - pose.pos.x).hypot(p.z - pose.pos.z);
                lines.push((hud::WHITE, format!("DESTINO: {name}  {:.1} KM", d / 1000.0)));
            }
            let agl = self.flight.agl.map_or("---".to_string(), |a| format!("{:.0}", a.max(0.0)));
            lines.push((
                hud::WHITE,
                format!("ALTITUD {:.0} M  SUELO {agl} M  {:.0} KM/H  RUMBO {:03.0}", pose.pos.y, pose.speed * 3.6, pose.yaw.to_degrees().rem_euclid(360.0)),
            ));
            lines.push((hud::WHITE, format!("REGALOS ENTREGADOS: {}", self.delivered(renderer))));
            lines.push((hud::DIM, "P PILOTO  N RUTINA  M DESTINOS  V VISTA  H LETRERO".to_string()));
            lines.push((hud::DIM, "MAPA: (C) COLABORADORES DE OPENSTREETMAP".to_string()));
            let width = lines.iter().map(|(_, t)| Hud::width(t, s)).fold(0.0, f32::max);
            let height = lines.len() as f32 * line + pad * 2.0 - 3.0 * s;
            let (x, y) = (pad * 2.0, h as f32 - height - pad * 2.0);
            hud.rect(x - pad, y - pad, width + pad * 2.0, height, hud::PANEL);
            for (i, (color, text)) in lines.iter().enumerate() {
                hud.text(x, y + i as f32 * line, s, *color, text);
            }
            if let Some((text, _)) = &self.notice {
                let s2 = s * 2.0;
                let tw = Hud::width(text, s2);
                let (x, y) = ((w as f32 - tw) * 0.5, h as f32 * 0.16);
                hud.rect(x - pad * 2.0, y - pad * 2.0, tw + pad * 4.0, 7.0 * s2 + pad * 4.0, hud::PANEL);
                hud.text(x, y, s2, hud::GOLD, text);
            }
        }
        if let Some(m) = &self.menu {
            let col_w = 23.0 * 6.0 * s;
            let cols = 3.0;
            let (pw, ph) = (col_w * cols + pad * 4.0, (MENU_ROWS as f32 + 5.0) * line + pad * 4.0);
            let (x0, y0) = ((w as f32 - pw) * 0.5, (h as f32 - ph) * 0.5);
            hud.rect(x0, y0, pw, ph, [0.0, 0.01, 0.03, 0.82]);
            let (tx, ty) = (x0 + pad * 2.0, y0 + pad * 2.0);
            hud.text(tx, ty, s, hud::GOLD, "CERCA: VOLAR");
            hud.text(tx + col_w, ty, s, hud::GOLD, "MUNDO: SALTAR");
            for (i, e) in m.entries.iter().enumerate() {
                let (col, row) = if i < m.near { (0, i) } else { (1 + (i - m.near) / MENU_ROWS, (i - m.near) % MENU_ROWS) };
                let (x, y) = (tx + col as f32 * col_w, ty + (row as f32 + 2.0) * line);
                let on = i == m.sel;
                if on {
                    hud.rect(x - 2.0 * s, y - 1.5 * s, col_w - 4.0 * s, line, [1.0, 0.72, 0.22, 0.22]);
                    hud.text(x, y, s, hud::GOLD, ">");
                }
                hud.text(x + 12.0 * s, y, s, if on { hud::GOLD } else { hud::WHITE }, &e.label);
                hud.text(x + col_w - Hud::width(&e.detail, s) - 10.0 * s, y, s, hud::DIM, &e.detail);
            }
            if m.near == 0 {
                hud.text(tx, ty + 2.0 * line, s, hud::DIM, "(BUSCANDO PUEBLOS)");
            }
            hud.text(tx, y0 + ph - pad * 2.0 - 7.0 * s, s, hud::DIM, "FLECHAS ELEGIR   ENTER IR   M O ESC CERRAR");
        }
        hud.verts
    }
}
