//! Controles de juego: Xbox, PlayStation, Nintendo y genéricos. Se conectan y
//! desconectan en cualquier momento.

use gilrs::{
    ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks},
    Axis, Button, EventType, Gamepad, GamepadId, Gilrs, GilrsBuilder,
};

use crate::{
    flight::Controls,
    game::{Game, MENU_ROWS},
    lang::{self, t},
};

/// Marca del control, para nombrar sus botones.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Brand {
    Xbox,
    PlayStation,
    Nintendo,
}

impl Brand {
    fn of(pad: &Gamepad) -> Self {
        let name = pad.name().to_lowercase();
        match pad.vendor_id() {
            Some(0x054c) => Self::PlayStation,
            Some(0x057e) => Self::Nintendo,
            _ if ["playstation", "dualshock", "dualsense"].iter().any(|s| name.contains(s)) => Self::PlayStation,
            _ => Self::Xbox,
        }
    }

    /// Nombres de los botones de abajo, derecha, izquierda y arriba.
    pub fn names(self) -> [&'static str; 4] {
        match self {
            Self::Xbox => ["A", "B", "X", "Y"],
            Self::Nintendo => ["B", "A", "Y", "X"],
            Self::PlayStation => [t("cruz", "cross"), t("círculo", "circle"), t("cuadrado", "square"), t("triángulo", "triangle")],
        }
    }
}

/// Lo que marcan las palancas y los gatillos en un cuadro.
#[derive(Clone, Copy, Default, Debug)]
pub struct Sticks {
    pub left: (f32, f32),
    pub right: (f32, f32),
    /// Cruceta: derecha y arriba positivos.
    pub cross: (f32, f32),
    pub faster: f32,
    pub slower: f32,
    pub turbo: bool,
}

/// Quita la holgura del centro y suaviza el principio del recorrido.
fn shape((x, y): (f32, f32)) -> (f32, f32) {
    const DEAD: f32 = 0.18;
    let m = x.hypot(y);
    if m <= DEAD {
        return (0.0, 0.0);
    }
    let k = ((m - DEAD) / (0.97 - DEAD)).min(1.0).powf(1.4) / m;
    (x * k, y * k)
}

fn trigger(v: f32) -> f32 {
    ((v - 0.08) / 0.90).clamp(0.0, 1.0)
}

impl Sticks {
    /// Como las flechas: empujar la palanca baja la nariz, salvo con `invert`.
    pub fn controls(&self, invert: bool) -> Controls {
        let (x, y) = shape(self.left);
        Controls { turn: x, climb: if invert { y } else { -y }, throttle: trigger(self.faster) - trigger(self.slower), boost: self.turbo, land: false }
    }

    /// Hacia dónde se voltea la cabeza.
    pub fn look(&self) -> Option<(f32, f32)> {
        let (x, y) = shape(self.right);
        (x != 0.0 || y != 0.0).then_some((x * 2.4, y * 0.9))
    }
}

/// Mantener la cruceta o la palanca recorre el menú, primero de a uno y luego seguido.
#[derive(Default)]
pub struct Walk {
    held: (i32, i32),
    wait: f32,
    /// Lo que ya venía apretado al abrirse el menú no cuenta.
    stale: bool,
}

impl Walk {
    fn step(&mut self, s: &Sticks, active: bool, dt: f32) -> (i32, i32) {
        let (x, y) = (s.left.0 + s.cross.0, s.left.1 + s.cross.1);
        // Solo el eje que manda, para no torcerse en diagonal.
        let now = if y.abs() > 0.55 && y.abs() >= x.abs() {
            (0, -y.signum() as i32)
        } else if x.abs() > 0.55 {
            (x.signum() as i32, 0)
        } else {
            (0, 0)
        };
        if !active || now == (0, 0) {
            *self = Self { stale: !active && now != (0, 0), ..Self::default() };
            return (0, 0);
        }
        if self.stale {
            return (0, 0);
        }
        self.wait -= dt;
        if now == self.held && self.wait > 0.0 {
            return (0, 0);
        }
        self.wait = if now == self.held { 0.11 } else { 0.42 };
        self.held = now;
        now
    }
}

/// Un botón recién oprimido, según lo que haya en pantalla.
pub fn press(g: &mut Game, b: Button) {
    if g.menu.is_some() {
        match b {
            Button::South => g.menu_accept(),
            Button::East | Button::Start => g.menu = None,
            _ => {}
        }
    } else if g.in_title() {
        match b {
            Button::South => g.title_accept(),
            Button::East | Button::Start => g.title_back(),
            _ => {}
        }
    } else {
        match b {
            Button::South => g.land(),
            Button::West => g.auto = !g.auto,
            Button::North => g.view = g.view.next(),
            Button::RightTrigger => g.next_routine(),
            Button::Start => g.open_title(),
            Button::Select => g.show_hud = !g.show_hud,
            Button::DPadUp => g.open_menu(),
            Button::DPadDown => g.music = !g.music,
            _ => {}
        }
    }
}

fn open(force: bool) -> Option<Gilrs> {
    match GilrsBuilder::new().with_force_feedback(force).build() {
        Ok(g) | Err(gilrs::Error::NotImplemented(g)) => Some(g),
        Err(e) => {
            log::warn!("sin controles de juego: {e}");
            None
        }
    }
}

/// Un cable flojo se va y vuelve en un par de segundos: no vale la pena avisar.
const BLINK: f32 = 4.0;

pub struct Pads {
    gilrs: Option<Gilrs>,
    /// El último que se usó; los demás se ignoran.
    active: Option<GamepadId>,
    walk: Walk,
    looking: bool,
    hits: u32,
    /// La vibración dura mientras viva su efecto.
    buzz: Option<Effect>,
    /// Abierto con vibración. Mantenerla abierta le manda órdenes sin parar al
    /// control, y algunos se desconectan: solo se abre si el jugador la pide.
    force: bool,
    /// Segundos desde que se desconectó el que se usaba.
    lost: Option<f32>,
}

impl Pads {
    pub fn new() -> Self {
        Self { gilrs: open(false), force: false, lost: None, active: None, walk: Walk::default(), looking: false, hits: 0, buzz: None }
    }

    /// Atiende los botones y devuelve los mandos de vuelo de este cuadro. Sin
    /// `focus` (la ventana no está al frente) no se hace caso a nada.
    pub fn step(&mut self, g: &mut Game, focus: bool, dt: f32) -> Controls {
        if self.force != g.rumble {
            (self.force, self.active, self.buzz) = (g.rumble, None, None);
            self.gilrs = None;
            self.gilrs = open(self.force);
        }
        let Some(gilrs) = self.gilrs.as_mut() else { return Controls::default() };
        if let Some(t) = self.lost.as_mut() {
            *t += dt;
            if *t > BLINK {
                self.lost = None;
                g.set_pad(None);
                g.tell(lang::t("Control desconectado", "Controller unplugged"));
            }
        }
        if self.active.is_none() {
            if let Some((id, pad)) = gilrs.gamepads().next() {
                log::info!("control de juego: {} ({:?})", pad.name(), Brand::of(&pad));
                self.active = Some(id);
                self.lost = None;
                g.set_pad(Some(Brand::of(&pad)));
            }
        }
        while let Some(e) = gilrs.next_event() {
            match e.event {
                EventType::Disconnected if self.active == Some(e.id) => {
                    self.active = None;
                    self.buzz = None;
                    self.lost = Some(0.0);
                }
                EventType::Connected => {
                    let pad = gilrs.gamepad(e.id);
                    log::info!("control de juego: {} ({:?})", pad.name(), Brand::of(&pad));
                    self.active = Some(e.id);
                    g.set_pad(Some(Brand::of(&pad)));
                    if self.lost.take().is_none() {
                        g.tell(t("Control conectado", "Controller ready"));
                    }
                }
                EventType::ButtonPressed(b, _) if focus => {
                    if self.active != Some(e.id) {
                        self.active = Some(e.id);
                        g.set_pad(Some(Brand::of(&gilrs.gamepad(e.id))));
                    }
                    log::debug!("botón {b:?}");
                    press(g, b);
                }
                _ => {}
            }
        }
        let sticks = match self.active.and_then(|id| gilrs.connected_gamepad(id)) {
            Some(pad) if focus => {
                let held = |b| pad.is_pressed(b) as i32 as f32;
                let pull = |b| pad.button_data(b).map_or(0.0, |d| d.value());
                Sticks {
                    left: (pad.value(Axis::LeftStickX), pad.value(Axis::LeftStickY)),
                    right: (pad.value(Axis::RightStickX), pad.value(Axis::RightStickY)),
                    cross: (held(Button::DPadRight) - held(Button::DPadLeft), held(Button::DPadUp) - held(Button::DPadDown)),
                    faster: pull(Button::RightTrigger2),
                    slower: pull(Button::LeftTrigger2),
                    turbo: pad.is_pressed(Button::LeftTrigger),
                }
            }
            _ => Sticks::default(),
        };

        let menu = g.menu.is_some();
        let (right, down) = self.walk.step(&sticks, menu || g.in_title(), dt);
        if menu && (right, down) != (0, 0) {
            g.menu_move(down + right * MENU_ROWS as i32);
        } else if down != 0 {
            g.title_move(down);
        } else if right != 0 {
            g.title_side(right);
        }

        // La palanca derecha voltea la cabeza; al soltarla vuelve al frente.
        match sticks.look() {
            Some(to) => {
                let k = 1.0 - (-7.0 * dt).exp();
                g.head.0 += (to.0 - g.head.0) * k;
                g.head.1 += (to.1 - g.head.1) * k;
                (g.looking, self.looking) = (true, true);
            }
            None if self.looking => (g.looking, self.looking) = (false, false),
            None => {}
        }

        let (hits, power) = g.hits();
        if hits != self.hits {
            self.hits = hits;
            if g.rumble && focus {
                self.shake(power);
            }
        }
        if menu || g.in_title() { Controls::default() } else { sticks.controls(g.invert) }
    }

    /// Vibra según lo fuerte del golpe. No todos los controles pueden.
    fn shake(&mut self, power: f32) {
        let (Some(gilrs), Some(id)) = (self.gilrs.as_mut(), self.active) else { return };
        if !gilrs.gamepad(id).is_ff_supported() {
            return;
        }
        let force = |k: f32| ((0.25 + 0.75 * power) * k * u16::MAX as f32) as u16;
        let once = Replay { play_for: Ticks::from_ms(140 + (power * 260.0) as u32), ..Default::default() };
        let effect = EffectBuilder::new()
            .add_effect(BaseEffect { kind: BaseEffectType::Strong { magnitude: force(0.9) }, scheduling: once, ..Default::default() })
            .add_effect(BaseEffect { kind: BaseEffectType::Weak { magnitude: force(0.6) }, scheduling: once, ..Default::default() })
            .repeat(gilrs::ff::Repeat::For(once.play_for))
            .gamepads(&[id])
            .finish(gilrs);
        match effect.and_then(|e| e.play().map(|_| e)) {
            Ok(e) => self.buzz = Some(e),
            Err(e) => log::debug!("sin vibración: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(menu: bool) -> Game {
        let settings = crate::Settings { unix_start: 1.8e9, lat: 47.0, lon: 11.0, cloud_cover: 0.3, cloud_base: 2000.0, moon_scale: 2.0, exposure: 1.0, wind: glam::Vec2::ZERO };
        let start = crate::Start {
            sleigh: None,
            view: crate::flight::View::Seat,
            fov: 1.0,
            show_team: true,
            animal: crate::team::Animal::Reindeer,
            above_ground: None,
            altitude: 400.0,
            routine: None,
            manual: false,
            frozen: false,
            hud: false,
            menu: false,
            quality: None,
            audio: false,
            music: true,
            volume: 1.0,
            song: 0,
            script: Vec::new(),
            world: crate::geo::World::Earth,
            title: menu,
            goto: None,
        };
        Game::new(settings, &start)
    }

    #[test]
    fn holgura_y_recorrido() {
        // Un control gastado no debe quitarle el trineo al piloto.
        let s = Sticks { left: (0.12, -0.12), right: (0.1, 0.1), faster: 0.05, ..Default::default() };
        let c = s.controls(false);
        assert_eq!((c.turn, c.climb, c.throttle), (0.0, 0.0, 0.0));
        assert!(s.look().is_none());
        // A fondo llega al máximo, también en diagonal sin pasarse.
        let c = Sticks { left: (1.0, 0.0), faster: 1.0, ..Default::default() }.controls(false);
        assert!((c.turn - 1.0).abs() < 1e-5 && c.throttle == 1.0);
        let c = Sticks { left: (0.8, 0.8), ..Default::default() }.controls(false);
        assert!(c.turn.hypot(c.climb) <= 1.0 + 1e-5);
        // Jalar la palanca sube; invertida, baja.
        let s = Sticks { left: (0.0, -1.0), ..Default::default() };
        assert!(s.controls(false).climb > 0.9 && s.controls(true).climb < -0.9);
    }

    #[test]
    fn recorre_el_menu() {
        let mut w = Walk::default();
        let down = Sticks { cross: (0.0, -1.0), ..Default::default() };
        // Uno al apretar, y luego seguido.
        assert_eq!(w.step(&down, true, 0.02), (0, 1));
        let n = (0..50).filter(|_| w.step(&down, true, 0.02) != (0, 0)).count();
        assert!((5..=7).contains(&n), "{n}");
        // Abrir el menú con la cruceta no mueve nada hasta soltarla.
        w.step(&down, false, 0.02);
        assert!((0..50).all(|_| w.step(&down, true, 0.02) == (0, 0)));
        w.step(&Sticks::default(), true, 0.02);
        assert_eq!(w.step(&down, true, 0.02), (0, 1));
    }

    #[test]
    fn botones_segun_la_pantalla() {
        let mut g = game(false);
        let auto = g.auto;
        press(&mut g, Button::West);
        assert_ne!(g.auto, auto);
        press(&mut g, Button::DPadUp);
        assert!(g.menu.is_some());
        press(&mut g, Button::East);
        assert!(g.menu.is_none());
        press(&mut g, Button::Start);
        assert!(g.in_title());
        press(&mut g, Button::South);
        assert!(!g.in_title(), "el primer renglón es Continuar");
        let was = g.flight.landing;
        press(&mut g, Button::South);
        assert_ne!(g.flight.landing, was);
        // Créditos: del enlace se vuelve al menú, sin salir de él.
        let mut g = game(true);
        assert!(g.act("creditos"));
        press(&mut g, Button::South);
        assert!(matches!(g.ask.take(), Some(crate::game::Ask::Open(u)) if u.contains("linkedin")));
        g.title_side(-1);
        press(&mut g, Button::South);
        assert!(g.ask.is_none() && g.in_title());
        // El menú de arranque no se cierra con el botón de regresar.
        let mut g = game(true);
        press(&mut g, Button::East);
        assert!(g.in_title());
    }
}
