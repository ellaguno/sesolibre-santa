//! El juego: une vuelo, piloto automático, destinos y letrero. Lo usan igual
//! la ventana y la captura de video.

use glam::{DVec3, Quat, Vec3};

use crate::{
    pad::Brand,
    astro::Sky,
    climate, credits,
    geo::{self, Projection},
    guide::Guide,
    lang::{self, t},
    space::{self, Heavens},
    ufo,
    team::{panel::{self, Button, Dash, Figure}, Animal, King, SleighPose},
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
    /// Al Polo Norte, al campamento de los Reyes o a la Luna.
    World(geo::World),
}

/// Cómo se llega a un lugar nuevo.
#[derive(Clone, Copy)]
enum Arrival {
    /// En vuelo sobre el punto, a esta altura del terreno (m).
    Sky(f64),
    /// Posado, junto a la aldea del Polo.
    Parked,
    /// Con esta postura: entrando a la atmósfera o en el espacio.
    Pose(SleighPose),
}

struct Jump {
    name: String,
    world: geo::World,
    lat: f64,
    lon: f64,
    arrive: Arrival,
    /// Paso continuo entre el cielo y el astro: sin cortinilla.
    seamless: bool,
}

/// Opciones del menú principal.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Resume,
    Deliver,
    Destinations,
    Free,
    Moon,
    Home,
    Language,
    Music,
    /// Renos, caballos o Reyes Magos.
    Team,
    /// Con qué rey se va; solo con los Reyes.
    King,
    /// Solo con un control conectado.
    Invert,
    Rumble,
    Screen,
    Credits,
    Quit,
}

/// Lo que el menú le pide a la ventana.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    Screen,
    /// Abrir una página en el navegador.
    Open(&'static str),
    Quit,
}

struct Title {
    items: Vec<Choice>,
    sel: usize,
    /// Cierto al arrancar: la cámara pasea por la aldea.
    intro: bool,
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

pub const MENU_ROWS: usize = 14;

/// Medidas del menú en píxeles, comunes al dibujo y al ratón.
struct MenuGrid {
    s: f32,
    line: f32,
    pad: f32,
    col_w: f32,
    /// x, y, ancho, alto del marco.
    frame: [f32; 4],
}

impl MenuGrid {
    fn new(w: f32, h: f32) -> Self {
        let s = (h / 400.0).round().max(1.0);
        let (line, pad, col_w) = (13.0 * s, 6.0 * s, 142.0 * s);
        let (pw, ph) = (col_w * 3.0 + pad * 4.0, (MENU_ROWS as f32 + 4.0) * line + pad * 4.0);
        Self { s, line, pad, col_w, frame: [(w - pw) * 0.5, (h - ph) * 0.5, pw, ph] }
    }

    /// Esquina de la entrada `i`; las primeras `near` van en su propia columna.
    fn cell(&self, i: usize, near: usize) -> (f32, f32) {
        let (col, row) = if i < near { (0, i) } else { (1 + (i - near) / MENU_ROWS, (i - near) % MENU_ROWS) };
        (self.frame[0] + self.pad * 2.0 + col as f32 * self.col_w, self.frame[1] + self.pad * 2.0 + (row as f32 + 2.0) * self.line)
    }
}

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
    /// Mano en la palanca de velocidad, y dónde la lleva.
    pub lever_hold: Option<f32>,
    /// Giro del cielo terrestre al de la Luna, para que el paso no se note.
    moon_frame: Quat,
    /// Que asome un ovni ya mismo.
    force_ufo: bool,
    /// El usuario está mirando alrededor con el ratón.
    pub looking: bool,
    pub places: Places,
    pub menu: Option<Menu>,
    pub show_hud: bool,
    /// Control de juego conectado.
    pad: Option<Brand>,
    /// Empujar su palanca sube en vez de bajar.
    pub invert: bool,
    pub rumble: bool,
    /// Música encendida.
    pub music: bool,
    pub animal: Animal,
    /// El último rey elegido.
    king: King,
    /// La estrella que va delante de los Reyes.
    guide: Guide,
    proj: Projection,
    jump: Option<Jump>,
    title: Option<Title>,
    /// Pantalla de créditos abierta, con la opción marcada.
    credits: Option<usize>,
    /// El menú principal pide algo a la ventana.
    pub ask: Option<Ask>,
    /// El tablero tiene que repintarse en otro idioma.
    relabel: bool,
    /// Punto sobre el que empezó la subida al espacio.
    anchor: (f64, f64),
    outer: bool,
    fade: f32,
    /// Segundos con el telón cerrado esperando al mundo nuevo.
    dark: f32,
    hits: (u32, f32),
    place_name: String,
    delivered_before: u32,
    clock: f32,
    notice: Option<(String, f32)>,
}

/// Postura a la espera junto a la aldea, de cara a la salida.
fn parked_pose() -> SleighPose {
    flight::start(DVec3::ZERO, -0.12, 0.0)
}

fn origin_pose() -> SleighPose {
    flight::start(DVec3::new(0.0, 1500.0, 0.0), 1.22, 0.0)
}

impl Game {
    pub fn new(settings: Settings, start: &Start) -> Self {
        let proj = Projection::of(start.world, settings.lat, settings.lon);
        let moon_frame = space::frame(&settings.sky(0.0));
        let parked = start.sleigh.is_none() && matches!(start.world, geo::World::Pole | geo::World::Desert);
        let frozen = start.sleigh.is_some() && start.routine.is_none() && start.frozen;
        Self {
            places: Places::new(proj),
            settings,
            flight: if parked { Flight::parked(parked_pose()) } else { Flight::new(start.sleigh.unwrap_or_else(origin_pose)) },
            pilot: Autopilot::new(start.routine.unwrap_or(Routine::Deliver)),
            auto: !start.manual && !parked,
            frozen,
            placed: start.sleigh.is_some(),
            altitude: if parked { 0.0 } else { start.altitude },
            view: start.view,
            fov: start.fov,
            head: (0.0, 0.0),
            lever_hold: None,
            moon_frame,
            credits: None,
            pad: None,
            invert: false,
            rumble: false,
            force_ufo: false,
            looking: false,
            menu: None,
            show_hud: start.hud,
            music: start.music && start.audio,
            animal: start.animal,
            king: start.animal.rider().unwrap_or(King::Caspar),
            guide: Guide::new(),
            proj,
            jump: None,
            title: start.title.then(|| Title { items: Self::choices(true, false, start.animal.mounted()), sel: 0, intro: true }),
            ask: None,
            relabel: false,
            anchor: (0.0, 0.0),
            outer: false,
            fade: 0.0,
            dark: 0.0,
            hits: (0, 0.0),
            place_name: String::new(),
            delivered_before: 0,
            clock: 0.0,
            notice: if start.frozen { None } else { Some((t("Oprime H para ver la ayuda", "Press H for help").into(), 10.0)) },
        }
    }

    pub fn proj(&self) -> Projection {
        self.proj
    }

    /// Cielo y luz del mundo en que se vuela.
    pub fn sky(&self, time: f32) -> Sky {
        let sky = self.settings.sky(time);
        if self.proj.world == geo::World::Moon { space::moon_sky(&sky, self.moon_frame, self.flight.pose.pos.y) } else { sky }
    }

    pub fn heavens(&self, time: f32) -> Heavens {
        let mut h = space::heavens(self.proj.world, self.flight.pose.pos, self.anchor, &self.settings.sky(time), self.settings.moon_scale, self.settings.lat, self.settings.lon, self.fade, self.moon_frame);
        if self.animal.mounted() && !self.outer && self.proj.world != geo::World::Moon {
            h.guide = self.guide.light();
        }
        h
    }

    pub fn camera(&self) -> Camera {
        if self.title.as_ref().is_some_and(|m| m.intro) && matches!(self.proj.world, geo::World::Pole | geo::World::Desert) {
            // Vuelta lenta alrededor de la plaza.
            let a = 0.35 + self.clock * 0.045;
            let o = self.flight.pose.pos;
            let mut cam = Camera::new(o + DVec3::new(-58.0 + (a.cos() * 92.0) as f64, 38.0 + 4.0 * (self.clock * 0.11).sin() as f64, (a.sin() * 92.0) as f64), 0.0, 0.0);
            cam.fov_y = self.fov;
            cam.look_at(o + DVec3::new(-62.0, 12.0, 0.0));
            // La aldea a la derecha, para dejarle sitio al menú.
            cam.yaw -= 0.24;
            return cam;
        }
        let mut cam = flight::camera(&self.flight.pose, self.view, self.head, self.fov, self.animal.rider());
        // La sacudida de un golpe, muy amortiguada fuera del asiento.
        let k = self.flight.shake * if self.view == View::Seat { 1.0 } else { 0.4 };
        cam.pitch += k * 0.05 * (self.clock * 31.0).sin();
        cam.roll += k * 0.04 * (self.clock * 23.0).sin();
        cam.pos.y += (k * 0.12 * (self.clock * 27.0).sin()) as f64;
        cam
    }

    pub fn delivered(&self, renderer: &Renderer) -> u32 {
        self.delivered_before + renderer.town.life.delivered
    }

    /// Salta a un destino del mundo por nombre, en cualquiera de los idiomas.
    pub fn jump_to(&mut self, name: &str) -> bool {
        match places::plain(name).as_str() {
            "POLO" | "POLO NORTE" | "POLE" | "NORTH POLE" => self.go_world(geo::World::Pole),
            "ORIENTE" | "CAMPAMENTO" | "DESIERTO" | "EAST" | "CAMP" => self.go_world(geo::World::Desert),
            "LUNA" | "MOON" => self.go_world(geo::World::Moon),
            _ => match places::find(name) {
                Some((n, lat, lon)) => self.go(n, lat, lon),
                None => return false,
            },
        }
        true
    }

    fn go(&mut self, name: &str, lat: f64, lon: f64) {
        self.jump = Some(Jump { name: places::local(name).to_string(), world: geo::World::Earth, lat, lon, arrive: Arrival::Sky(380.0), seamless: false });
    }

    fn go_world(&mut self, world: geo::World) {
        let (lat, lon) = (self.settings.lat, self.settings.lon);
        self.jump = Some(match world {
            geo::World::Moon => Jump { name: t("la Luna", "the Moon").into(), world, lat, lon, arrive: Arrival::Sky(6000.0), seamless: false },
            geo::World::Desert => Jump { name: t("Oriente", "the East").into(), world, lat: geo::DESERT.0, lon: geo::DESERT.1, arrive: Arrival::Parked, seamless: false },
            _ => Jump { name: t("el Polo Norte", "the North Pole").into(), world: geo::World::Pole, lat: 89.9, lon, arrive: Arrival::Parked, seamless: false },
        });
    }

    /// A la Luna, o de regreso si ya se está en ella.
    fn voyage(&mut self) {
        self.auto = true;
        self.pilot = Autopilot::new(Routine::Moon);
        self.pilot.airless = self.proj.world == geo::World::Moon;
    }

    /// Posarse aquí mismo; en tierra, despegar.
    pub fn land(&mut self) {
        self.auto = false;
        if self.flight.grounded {
            self.flight.hop();
        } else if !self.outer {
            self.flight.landing = !self.flight.landing;
        }
    }

    fn swap_team(&mut self) {
        self.animal = match self.animal {
            Animal::Reindeer => Animal::Horse,
            Animal::Horse => Animal::Kings(self.king),
            Animal::Kings(_) => Animal::Reindeer,
        };
        self.refresh_title();
        // Cada quien sale de su casa: si se está posado en la otra, se cambia.
        let home = self.animal.home();
        let at_home = matches!(self.proj.world, geo::World::Pole | geo::World::Desert) && self.flight.grounded && self.flight.pose.pos.x.hypot(self.flight.pose.pos.z) < 300.0;
        if at_home && self.proj.world == home {
            self.jump = None;
        } else if at_home {
            self.go_world(home);
            if let Some(j) = self.jump.as_mut().filter(|_| self.title.is_some()) {
                j.name.clear();
            }
        }
    }

    /// Pasa al siguiente rey: se mira desde sus ojos y los otros dos van a los lados.
    fn swap_king(&mut self) {
        if let Some(k) = self.animal.rider() {
            self.king = k.next();
            self.animal = Animal::Kings(self.king);
        }
    }

    /// Acción de un guion de captura, como si se oprimiera la tecla.
    pub fn act(&mut self, what: &str) -> bool {
        let menu = self.menu.is_some();
        match what {
            "arriba" | "abajo" => {
                let by = if what == "arriba" { -1 } else { 1 };
                if menu { self.menu_move(by) } else { self.title_move(by) }
            }
            "enter" if menu => self.menu_accept(),
            "enter" => self.title_accept(),
            "esc" if menu => self.menu = None,
            "esc" if self.in_title() => self.title_back(),
            "esc" => self.open_title(),
            "destinos" => self.open_menu(),
            "aterrizar" => self.land(),
            "piloto" => self.auto = !self.auto,
            "manual" => self.auto = false,
            "rutina" => self.next_routine(),
            "tiro" => self.swap_team(),
            "rey" => self.swap_king(),
            "vista" => self.view = self.view.next(),
            w if w.starts_with("palanca=") => match w[8..].parse() {
                Ok(f) => self.set_lever(f),
                Err(_) => return false,
            },
            "luna" => self.voyage(),
            "creditos" => {
                self.open_title();
                self.credits = Some(0);
            }
            "ovni" => self.force_ufo = true,
            "soltar" => self.lever_hold = None,
            _ => return false,
        }
        true
    }

    // -------------------------------------------------------- menú principal

    fn choices(intro: bool, pad: bool, mounted: bool) -> Vec<Choice> {
        use Choice::*;
        let mut all = if intro { vec![Deliver, Destinations, Free, Moon, Team, Language, Music, Screen, Credits, Quit] } else { vec![Resume, Destinations, Moon, Home, Team, Language, Music, Screen, Credits, Quit] };
        if mounted {
            let at = all.iter().position(|c| *c == Team).map_or(0, |i| i + 1);
            all.insert(at, King);
        }
        if pad {
            let at = all.len() - 3;
            all.splice(at..at, [Invert, Rumble]);
        }
        all
    }

    pub fn open_title(&mut self) {
        self.menu = None;
        self.title = Some(Title { items: Self::choices(false, self.pad.is_some(), self.animal.mounted()), sel: 0, intro: false });
    }

    /// Se conectó o desconectó un control: el menú muestra o quita sus opciones.
    pub fn set_pad(&mut self, pad: Option<Brand>) {
        self.pad = pad;
        self.refresh_title();
    }

    /// Vuelve a armar el menú abierto, sin mover la selección.
    fn refresh_title(&mut self) {
        let (pad, mounted) = (self.pad.is_some(), self.animal.mounted());
        if let Some(m) = self.title.as_mut() {
            let was = m.items[m.sel];
            m.items = Self::choices(m.intro, pad, mounted);
            m.sel = m.items.iter().position(|c| *c == was).unwrap_or(0);
        }
    }

    /// Golpes recibidos y la fuerza del último.
    pub fn hits(&self) -> (u32, f32) {
        self.hits
    }

    pub fn in_title(&self) -> bool {
        self.title.is_some()
    }

    /// Esc: del juego al menú, y del menú de vuelta al juego.
    pub fn title_back(&mut self) {
        if self.credits.take().is_some() {
            return;
        }
        if self.title.as_ref().is_some_and(|m| !m.intro) {
            self.title = None;
        }
    }

    fn choice_text(&self, c: Choice) -> String {
        let on = |b: bool| if b { t("sí", "on") } else { "no" };
        match c {
            Choice::Resume => t("Continuar", "Continue").into(),
            Choice::Deliver => t("Empezar el reparto", "Start delivering").into(),
            Choice::Destinations => t("Elegir destino", "Choose a destination").into(),
            Choice::Free if self.animal.mounted() => t("Seguir a la estrella", "Follow the star").into(),
            Choice::Free => t("Vuelo libre desde el Polo", "Free flight from the Pole").into(),
            Choice::Moon if self.proj.world == geo::World::Moon => t("Viaje a la Tierra", "Fly to Earth").into(),
            Choice::Moon => t("Viaje a la Luna", "Fly to the Moon").into(),
            Choice::Home if self.animal.mounted() => t("Volver al campamento", "Back to the camp").into(),
            Choice::Home => t("Volver al Polo Norte", "Back to the North Pole").into(),
            Choice::Language => t("Idioma: español", "Language: English").into(),
            Choice::Music => format!("{}: {}", t("Música", "Music"), if lang::english() && !self.music { "off" } else { on(self.music) }),
            Choice::Team => match self.animal {
                Animal::Reindeer => t("Tiro: renos", "Team: reindeer"),
                Animal::Horse => t("Tiro: caballos", "Team: horses"),
                Animal::Kings(_) => t("Tiro: Reyes Magos", "Team: Three Kings"),
            }
            .into(),
            Choice::King => match self.king {
                King::Caspar => t("Rey: Gaspar, dromedario", "King: Caspar, camel"),
                King::Melchior => t("Rey: Melchor, caballo", "King: Melchior, horse"),
                King::Balthazar => t("Rey: Baltasar, elefante", "King: Balthazar, elephant"),
            }
            .into(),
            Choice::Invert => if self.invert { t("Palanca: empujar sube", "Stick: push to climb") } else { t("Palanca: empujar baja", "Stick: push to dive") }.into(),
            Choice::Rumble => format!("{}: {}", t("Vibración", "Rumble"), if lang::english() && !self.rumble { "off" } else { on(self.rumble) }),
            Choice::Screen => t("Pantalla completa", "Full screen").into(),
            Choice::Credits => t("Créditos", "Credits").into(),
            Choice::Quit => t("Salir", "Quit").into(),
        }
    }

    /// Marco del menú principal y alto de cada renglón, en píxeles.
    fn title_grid(&self, w: f32, h: f32) -> Option<(f32, f32, [f32; 4])> {
        let m = self.title.as_ref()?;
        let s = (h / 300.0).round().max(1.0);
        // Con muchas opciones los renglones se juntan, para no tapar el título.
        let line = if m.intro { (15.0 * s).min((h * 0.66 - 28.0 * s) / m.items.len() as f32) } else { 15.0 * s };
        let (pw, ph) = (190.0 * s, m.items.len() as f32 * line + 16.0 * s);
        let y = if m.intro { h * 0.34 } else { (h - ph) * 0.5 };
        Some((s, line, [if m.intro { w * 0.06 } else { (w - pw) * 0.5 }, y.min(h - ph - 12.0 * s), pw, ph]))
    }

    /// Izquierda y derecha: solo cuentan en los créditos.
    pub fn title_side(&mut self, by: i32) {
        if self.credits.is_some() {
            self.title_move(by);
        }
    }

    pub fn title_move(&mut self, by: i32) {
        if let Some(i) = self.credits.as_mut() {
            *i = (*i as i32 + by).rem_euclid(credits::ITEMS as i32) as usize;
            return;
        }
        if let Some(m) = self.title.as_mut() {
            m.sel = (m.sel as i32 + by).rem_euclid(m.items.len() as i32) as usize;
        }
    }

    pub fn title_point(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        if let Some(i) = self.credits.as_mut() {
            let hit = credits::at(x, y, w, h);
            *i = hit.unwrap_or(*i);
            return hit.is_some();
        }
        let Some((s, line, [x0, y0, pw, _])) = self.title_grid(w, h) else { return false };
        let Some(m) = self.title.as_mut() else { return false };
        let k = ((y - y0 - 8.0 * s) / line).floor();
        let hit = x >= x0 && x < x0 + pw && k >= 0.0 && (k as usize) < m.items.len();
        if hit {
            m.sel = k as usize;
        }
        hit
    }

    pub fn title_accept(&mut self) {
        if let Some(i) = self.credits {
            match credits::link(i) {
                Some(url) => self.ask = Some(Ask::Open(url)),
                None => self.credits = None,
            }
            return;
        }
        let Some(m) = &self.title else { return };
        let c = m.items[m.sel];
        match c {
            Choice::Resume => self.title = None,
            Choice::Deliver => {
                self.title = None;
                let (name, lat, lon) = if self.animal.mounted() { places::bethlehem() } else { places::WORLD[0] };
                self.go(name, lat, lon);
                self.auto = true;
            }
            Choice::Destinations => self.open_menu(),
            Choice::Free => {
                self.title = None;
                self.auto = false;
                let key = self.pad.map_or("L", |p| p.names()[0]);
                self.notice = Some((format!("{} {key} {}", t("Oprime", "Press"), t("para despegar", "to take off")), 8.0));
            }
            Choice::Moon => {
                self.title = None;
                self.voyage();
            }
            Choice::Home => {
                self.title = None;
                self.go_world(self.animal.home());
            }
            Choice::Language => {
                lang::set_english(!lang::english());
                self.relabel = true;
            }
            Choice::Music => self.music = !self.music,
            Choice::Team => self.swap_team(),
            Choice::King => self.swap_king(),
            Choice::Invert => self.invert = !self.invert,
            Choice::Rumble => self.rumble = !self.rumble,
            Choice::Screen => self.ask = Some(Ask::Screen),
            Choice::Credits => self.credits = Some(0),
            Choice::Quit => self.ask = Some(Ask::Quit),
        }
    }

    /// Rayo del cursor (píxeles de una ventana de w×h) en el espacio del trineo.
    fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> (glam::Vec3, glam::Vec3) {
        let cam = self.camera();
        let ndc = glam::Vec3::new(x / w * 2.0 - 1.0, 1.0 - y / h * 2.0, 1.0);
        let dir = cam.view_proj_relative(w / h).inverse().project_point3(ndc).normalize();
        let back = self.flight.pose.rotation().inverse();
        (back * (cam.pos - self.flight.pose.pos).as_vec3(), back * dir)
    }

    /// Arrastra la palanca hasta el cursor.
    pub fn drag_lever(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let (from, dir) = self.ray(x, y, w, h);
        if let Some(f) = panel::lever(from, dir) {
            self.set_lever(f);
        }
    }

    /// Alto total es aterrizar; desde tierra, empujarla es despegar.
    pub fn set_lever(&mut self, f: f32) {
        let f = if f < 0.05 { 0.0 } else { f };
        self.lever_hold = Some(f);
        self.auto = false;
        let fly = &mut self.flight;
        if f == 0.0 {
            fly.cruise = 0.0;
            fly.landing = !fly.grounded && !self.outer;
        } else {
            if fly.grounded {
                fly.hop();
            }
            fly.landing = false;
            fly.cruise = panel::speed_at(f) / 3.6;
        }
    }

    /// Botón del tablero bajo el cursor (píxeles de una ventana de w×h).
    pub fn button_at(&self, x: f32, y: f32, w: f32, h: f32) -> Option<Button> {
        if self.view != View::Seat || self.animal.mounted() || self.menu.is_some() || self.title.is_some() {
            return None;
        }
        let (from, dir) = self.ray(x, y, w, h);
        panel::pick(from, dir)
    }

    /// Oprime un botón del tablero. La pantalla completa la atiende la ventana.
    pub fn press(&mut self, b: Button) {
        match b {
            Button::Destinations => self.open_menu(),
            Button::Routine => self.next_routine(),
            Button::Pilot => self.auto = !self.auto,
            Button::Music => self.music = !self.music,
            Button::View => self.view = self.view.next(),
            Button::Help => self.show_hud = !self.show_hud,
            Button::Land => self.land(),
            Button::Lever(f) => self.set_lever(f),
            Button::Speed(kmh) if !self.flight.grounded => {
                self.auto = false;
                self.flight.cruise = (kmh / 3.6).max(0.0);
            }
            Button::Speed(_) | Button::Screen => {}
        }
    }

    /// Cierto si el punto cae fuera del menú abierto.
    pub fn menu_outside(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let [fx, fy, fw, fh] = MenuGrid::new(w, h).frame;
        x < fx || y < fy || x > fx + fw || y > fy + fh
    }

    /// Aviso breve en el tablero.
    pub fn tell(&mut self, text: &str) {
        self.notice = Some((text.into(), 3.0));
    }

    pub fn next_routine(&mut self) {
        let next = match self.pilot.routine {
            Routine::Deliver => Routine::Skim,
            Routine::Skim => Routine::AboveClouds,
            Routine::AboveClouds => Routine::Land,
            Routine::Land => Routine::Travel,
            Routine::Travel | Routine::Moon => Routine::Deliver,
        };
        let next = if self.proj.world == geo::World::Moon && !matches!(next, Routine::Skim | Routine::Deliver | Routine::Land) { Routine::Skim } else { next };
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
            .map(|p| Entry { label: p.name.chars().take(26).collect(), detail: format!("{:.0} km", dist(p.pos) / 1000.0), target: Target::Fly(p.pos) })
            .collect();
        let near = entries.len();
        entries.push(Entry { label: t("Polo Norte", "North Pole").into(), detail: String::new(), target: Target::World(geo::World::Pole) });
        entries.push(Entry { label: t("Campamento de Oriente", "Camp in the East").into(), detail: String::new(), target: Target::World(geo::World::Desert) });
        entries.push(Entry { label: t("Luna", "Moon").into(), detail: String::new(), target: Target::World(geo::World::Moon) });
        entries.extend(places::WORLD.iter().map(|&(n, lat, lon)| Entry { label: places::local(n).to_string(), detail: String::new(), target: Target::Jump(lat, lon) }));
        let sel = self.menu.as_ref().map_or(0, |m| m.sel.min(entries.len() - 1));
        self.menu = Some(Menu { entries, near, sel });
    }

    pub fn menu_move(&mut self, by: i32) {
        if let Some(m) = self.menu.as_mut() {
            m.sel = (m.sel as i32 + by).rem_euclid(m.entries.len() as i32) as usize;
        }
    }

    /// Pasa el ratón por el menú: marca la fila y dice si hay una ahí.
    pub fn menu_point(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let Some(m) = self.menu.as_mut() else { return false };
        let g = MenuGrid::new(w, h);
        let hit = (0..m.entries.len()).find(|&i| {
            let (cx, cy) = g.cell(i, m.near);
            x >= cx - 2.0 * g.s && x < cx + g.col_w - 6.0 * g.s && y >= cy - 3.0 * g.s && y < cy - 3.0 * g.s + g.line
        });
        if let Some(i) = hit {
            m.sel = i;
        }
        hit.is_some()
    }

    pub fn menu_accept(&mut self) {
        let Some(m) = self.menu.take() else { return };
        let e = &m.entries[m.sel];
        self.title = None;
        match e.target {
            Target::Fly(p) => {
                self.auto = true;
                if self.flight.grounded {
                    self.notice = Some((t("Despega primero", "Take off first").into(), 4.0));
                } else {
                    self.pilot.travel_to(e.label.clone(), p);
                }
            }
            Target::Jump(lat, lon) => {
                self.auto = true;
                self.jump = Some(Jump { name: e.label.clone(), world: geo::World::Earth, lat, lon, arrive: Arrival::Sky(380.0), seamless: false });
            }
            Target::World(w) => self.go_world(w),
        }
    }

    // ----------------------------------------------------------------- paso

    /// Cambia de lugar o de mundo.
    fn arrive(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, j: Jump) {
        // Se conserva la hora solar: allá también es de noche.
        self.settings.unix_start -= (j.lon - self.settings.lon) / 360.0 * 86_400.0;
        (self.settings.lat, self.settings.lon) = (j.lat, j.lon);
        self.delivered_before += renderer.town.life.delivered;
        self.proj = Projection::of(j.world, j.lat, j.lon);
        renderer.relocate(device, queue, self.proj);
        self.places = Places::new(self.proj);
        self.anchor = (0.0, 0.0);
        self.frozen = false;
        self.guide = Guide::new();
        self.place_name.clear();
        self.dark = 0.0;
        let was = self.pilot.routine;
        self.pilot = Autopilot::new(match j.world {
            geo::World::Moon => Routine::Skim,
            _ => Routine::Deliver,
        });
        self.pilot.airless = j.world == geo::World::Moon;
        match j.arrive {
            Arrival::Sky(h) => {
                self.flight = Flight::new(origin_pose());
                (self.placed, self.altitude) = (false, h);
            }
            Arrival::Parked => {
                self.flight = Flight::parked(parked_pose());
                (self.placed, self.altitude, self.auto) = (false, 0.0, false);
            }
            Arrival::Pose(p) => {
                self.flight = Flight::new(p);
                self.placed = true;
                if j.world == geo::World::Earth && was == Routine::Moon {
                    self.pilot = Autopilot::new(Routine::Deliver);
                }
            }
        }
        self.outer = j.world != geo::World::Moon && space::altitude(self.flight.pose.pos, self.anchor) > space::SPACE;
        if j.world == geo::World::Moon && !j.seamless {
            self.moon_frame = space::frame(&self.settings.sky(self.clock));
        }
        if !j.name.is_empty() {
            self.notice = Some((format!("{} {}", t("Rumbo a", "Bound for"), j.name), 6.0));
        }
    }

    /// Velocidad máxima (m/s): crece con la altura, y entre la Tierra y la Luna
    /// deja llegar en unos segundos sin pasarse de largo.
    fn speed_limit(&self, moon_gap: f64) -> f32 {
        let p = &self.flight.pose;
        let alt = if self.proj.world == geo::World::Moon { p.pos.y } else { space::altitude(p.pos, self.anchor) };
        // De regreso se frena antes, para ver crecer la Tierra.
        let down = space::homeward(p.pos, self.anchor).normalize_or_zero().as_vec3().dot(p.rotation() * Vec3::NEG_Z);
        let gain = if self.outer && down > 0.0 { 1.5 - 1.12 * (down as f64 * 2.0).min(1.0) } else { 1.5 };
        (2000.0 + gain * alt.max(0.0)).min(2000.0 + 0.4 * moon_gap) as f32
    }

    /// Paso de un mundo a otro según la altura.
    fn cross(&mut self, moon: DVec3, moon_gap: f64) {
        let p = self.flight.pose;
        if self.proj.world == geo::World::Moon {
            if p.pos.y > space::MOON_EXIT {
                // De vuelta al espacio: la misma vista, medida desde la Tierra.
                let sky = self.settings.sky(self.clock);
                let (center, radius) = space::moon(DVec3::ZERO, (0.0, 0.0), &sky, self.settings.moon_scale);
                let back = self.moon_frame.inverse();
                let mut q = space::turned(&p, back);
                q.pos = center + (back * Vec3::Y).as_dvec3() * (radius * (1.0 + p.pos.y / geo::MOON_RADIUS_M));
                q.speed *= self.settings.moon_scale;
                let world = geo::World::at(self.settings.lat, self.settings.lon);
                self.jump = Some(Jump { name: t("la Tierra", "Earth").into(), world, lat: self.settings.lat, lon: self.settings.lon, arrive: Arrival::Pose(q), seamless: true });
            }
            return;
        }
        let alt = space::altitude(p.pos, self.anchor);
        if !self.outer {
            if p.pos.y < space::SPACE * 0.45 {
                self.anchor = (p.pos.x, p.pos.z);
            }
            self.outer = alt > space::SPACE;
            // Muy lejos del origen el plano ya no se parece a la esfera.
            if self.proj.world == geo::World::Earth && p.pos.y < space::SPACE * 0.45 && p.pos.x.hypot(p.pos.z) > 700_000.0 {
                let (lat, lon) = self.proj.lat_lon(p.pos.x, p.pos.z);
                let q = SleighPose { pos: DVec3::new(0.0, p.pos.y.max(5000.0), 0.0), ..p };
                self.jump = Some(Jump { name: String::new(), world: geo::World::Earth, lat, lon, arrive: Arrival::Pose(q), seamless: false });
            }
            return;
        }
        if moon_gap < space::MOON_ARRIVAL && (p.rotation() * Vec3::NEG_Z).dot(moon.as_vec3()) > 0.0 {
            // La esfera que ya llena la vista pasa a ser el suelo: se gira el
            // mundo para que quede debajo y se conserva todo lo demás.
            self.moon_frame = Quat::from_rotation_arc(moon.normalize().as_vec3(), Vec3::NEG_Y);
            let scale = self.settings.moon_scale;
            let mut q = space::turned(&p, self.moon_frame);
            q.pos = DVec3::new(0.0, moon_gap / scale as f64, 0.0);
            q.speed /= scale;
            self.jump = Some(Jump { name: t("la Luna", "the Moon").into(), world: geo::World::Moon, lat: self.settings.lat, lon: self.settings.lon, arrive: Arrival::Pose(q), seamless: true });
        } else if alt < space::SPACE * 0.9 {
            let drift = (p.pos.x - self.anchor.0).hypot(p.pos.z - self.anchor.1);
            if drift < 60_000.0 {
                self.outer = false;
                self.place_name.clear();
                return;
            }
            let (lat, lon) = space::below(p.pos, self.anchor, self.settings.lat, self.settings.lon);
            let mut q = flight::start(DVec3::new(0.0, 60_000.0, 0.0), p.yaw, -0.5);
            q.speed = 6000.0;
            self.jump = Some(Jump { name: String::new(), world: geo::World::Earth, lat: lat.clamp(-82.0, 82.0), lon, arrive: Arrival::Pose(q), seamless: false });
        }
    }

    /// Mueve la estrella de los Reyes. Quien la sigue por el desierto llega a Belén.
    fn follow_star(&mut self, dt: f32) {
        if !self.animal.mounted() || !self.placed || self.outer || self.proj.world == geo::World::Moon {
            return;
        }
        let p = &self.flight.pose;
        let (name, lat, lon) = places::bethlehem();
        let desert = self.proj.world == geo::World::Desert;
        // Lejos, a la derecha del campamento: queda enfrente al despegar.
        let west = (places::local(name).to_string(), DVec3::new(3400.0, 0.0, -17_600.0));
        let chosen = if desert { Some(&west) } else { self.pilot.destination.as_ref().filter(|_| self.auto && !self.frozen) };
        let moved = self.guide.update(p.pos, p.yaw, chosen, &self.places.list, dt);
        let settled = self.notice.is_none() && self.title.is_none() && !self.frozen;
        if let Some(to) = moved.filter(|_| settled) {
            self.notice = Some((format!("{} {to}", t("La estrella señala", "The star points to")), 5.0));
        }
        if desert && self.jump.is_none() && !self.flight.grounded {
            if self.auto && self.pilot.destination.is_none() && self.pilot.routine != Routine::Moon {
                self.pilot.travel_to(west.0, west.1);
            }
            if self.flight.pose.pos.x.hypot(self.flight.pose.pos.z) > 5000.0 && self.flight.pose.pos.distance(west.1) < 13_500.0 {
                self.go(name, lat, lon);
            }
        }
    }

    /// Avanza un cuadro y devuelve la cámara. Con `block` espera a que el
    /// mundo termine de cargar (captura determinista).
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, manual: &Controls, dt: f32, time: f32, block: bool) -> Camera {
        if block {
            self.fade = 1.0;
        } else if self.jump.as_ref().is_some_and(|j| !j.seamless) {
            self.fade = (self.fade - dt * 2.2).max(0.0);
        } else {
            // El telón se abre cuando el mundo nuevo ya está ahí.
            self.dark += dt;
            let ready = self.placed && (self.outer || renderer.terrain.loading() + renderer.town.loading() == 0);
            if self.fade > 0.0 || ready || self.dark > 5.0 {
                self.fade = (self.fade + dt * 1.1).min(1.0);
            }
        }
        if std::mem::take(&mut self.relabel) {
            renderer.team.repaint(device, queue);
        }
        if self.fade <= 0.0 || block || self.jump.as_ref().is_some_and(|j| j.seamless) {
            if let Some(j) = self.jump.take() {
                self.arrive(device, queue, renderer, j);
            }
        }
        self.clock = time;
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
        let (moon, radius) = space::moon(self.flight.pose.pos, self.anchor, &self.settings.sky(time), self.settings.moon_scale);
        let moon_gap = (moon.length() - radius).max(0.0);
        let outer = self.outer;
        if self.placed && !self.frozen && self.title.is_none() && self.jump.is_none() {
            let terrain = &renderer.terrain;
            let ground = |x: f64, z: f64| if outer { None } else { terrain.height_at(x, z) };
            let town = &renderer.town;
            let clear = |x: f64, z: f64| town.built(x, z) == Some(false) && terrain.covered(x, z) == Some(false);
            let controls = if self.auto {
                let world = World {
                    ground: &ground,
                    clear: &clear,
                    roof: &|x, z| town.roof(x, z).unwrap_or(0.0),
                    places: &self.places.list,
                    star: self.guide.target.as_ref().filter(|_| self.animal.mounted()),
                    chimney: renderer.town.nearest_chimney(self.flight.pose.pos),
                    cloud_top: self.settings.cloud_base + 1400.0,
                    moon_dir: self.settings.sky(time).moon_dir,
                    moon: (self.proj.world != geo::World::Moon).then_some(moon),
                    home: outer.then(|| space::homeward(self.flight.pose.pos, self.anchor)),
                    moon_near: (moon_gap / radius) as f32,
                    leave: space::leave(self.moon_frame),
                };
                self.pilot.airless = self.proj.world == geo::World::Moon;
                self.pilot.step(&self.flight, &world, dt)
            } else {
                *manual
            };
            let rooftop = |x: f64, z: f64| town.rooftop(x, z);
            let limit = self.speed_limit(if self.proj.world == geo::World::Moon { f64::MAX } else { moon_gap });
            self.flight.update(&controls, dt, &flight::Terrain { ground: &ground, roof: &rooftop, limit });
            if let Some(h) = self.flight.hit.take() {
                renderer.town.life.splash(h.pos, h.vel, h.power, if self.proj.world == geo::World::Moon { 0.22 } else { 0.8 });
                self.hits = (self.hits.0 + 1, h.power);
            }
            self.cross(moon, moon_gap);
        }
        self.follow_star(dt);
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
        if self.frozen {
            self.outer = self.proj.world != geo::World::Moon && self.flight.pose.pos.y > space::SPACE;
        }
        renderer.outer = self.outer;
        let camera = self.camera();
        if block {
            renderer.settle(device, queue, &camera);
        } else {
            renderer.update(device, queue, &camera);
        }
        let (lat, lon) = self.proj.lat_lon(camera.pos.x, camera.pos.z);
        renderer.climate = match self.proj.world {
            geo::World::Moon => (0.0, 0.0),
            geo::World::Desert => (20_000.0, 1.0),
            _ => climate::snow(lat, lon, self.settings.unix_start),
        };
        if !self.frozen || self.force_ufo {
            let p = &self.flight.pose;
            let zone = if outer {
                ufo::Where::Space
            } else if self.proj.world == geo::World::Moon {
                ufo::Where::Moon
            } else if p.pos.y < 4000.0 && (matches!(self.proj.world, geo::World::Pole | geo::World::Desert) && p.pos.x.hypot(p.pos.z) < 1500.0 || self.places.nearest(p.pos).is_some_and(|t| (t.pos.x - p.pos.x).hypot(t.pos.z - p.pos.z) < [6000.0, 3500.0, 2000.0][t.rank.min(2) as usize])) {
                ufo::Where::Town
            } else {
                ufo::Where::Wild
            };
            if std::mem::take(&mut self.force_ufo) {
                renderer.ufos.summon();
            }
            let terrain = &renderer.terrain;
            let ground = |x: f64, z: f64| if outer { None } else { terrain.height_at(x, z) };
            renderer.ufos.update(queue, self.camera().pos, p, zone, &ground, dt, time);
        }
        renderer.team.animal = self.animal;
        renderer.team.dash = self.dash(renderer);
        self.places.update(self.flight.pose.pos);
        let gap = |m: f64| match (m / 1000.0) as u64 {
            k if k >= 1000 => format!("{},{:03} km", k / 1000, k % 1000),
            k => format!("{k} km"),
        };
        if self.outer {
            let alt = space::altitude(self.flight.pose.pos, self.anchor);
            self.place_name = if moon_gap < alt { format!("{} {}", t("Luna a", "Moon"), gap(moon_gap)) } else { format!("{} {}", t("Tierra a", "Earth"), gap(alt)) };
        } else if self.proj.world == geo::World::Moon {
            self.place_name = t("En la Luna", "On the Moon").into();
        } else if self.proj.world == geo::World::Pole {
            let d = self.flight.pose.pos.x.hypot(self.flight.pose.pos.z);
            self.place_name = if d < 1500.0 { t("Aldea de Santa", "Santa's village").into() } else { format!("{} {}", t("Aldea a", "Village"), gap(d)) };
        } else if self.proj.world == geo::World::Desert {
            let d = self.flight.pose.pos.x.hypot(self.flight.pose.pos.z);
            self.place_name = if d < 1500.0 { t("Campamento de Oriente", "Camp in the East").into() } else { format!("{} {}", t("Campamento a", "Camp"), gap(d)) };
        } else if let Some(p) = self.places.nearest(self.flight.pose.pos) {
            let d = (p.pos.x - self.flight.pose.pos.x).hypot(p.pos.z - self.flight.pose.pos.z);
            self.place_name = if d < 3500.0 { format!("{} {}", t("Sobre", "Over"), p.name) } else { format!("{} {} {:.0} km", p.name, t("a", "·"), d / 1000.0) };
        }
        camera
    }

    /// Lecturas para los instrumentos del tablero.
    fn dash(&self, renderer: &Renderer) -> Dash {
        let p = &self.flight.pose;
        let going = self.pilot.destination.as_ref().filter(|_| self.auto && !self.frozen);
        let mode = if !self.placed {
            t("Cargando", "Loading").to_string()
        } else if self.frozen {
            t("Nochebuena", "Christmas eve").to_string()
        } else if let Some((name, to)) = going {
            format!("{} {name} {:.0} km", t("A", "To"), (to.x - p.pos.x).hypot(to.z - p.pos.z) / 1000.0)
        } else if self.auto && self.outer && self.pilot.routine != Routine::Moon {
            t("Rumbo a la Tierra", "Bound for Earth").to_string()
        } else if self.auto {
            self.pilot.label().to_string()
        } else if self.flight.landing {
            t("Aterrizando", "Landing").to_string()
        } else if self.flight.grounded {
            t("En tierra", "On the ground").to_string()
        } else {
            t("Vuelo manual", "Manual flight").to_string()
        };
        Dash {
            yaw: p.yaw,
            kmh: p.speed * 3.6,
            altitude: if self.outer { space::altitude(p.pos, self.anchor) as f32 } else { p.pos.y as f32 },
            agl: self.flight.agl,
            gifts: self.delivered(renderer),
            bearing: going.map(|(_, to)| (to.x - p.pos.x).atan2(p.pos.z - to.z) as f32),
            place: self.notice.as_ref().map_or_else(|| self.place_name.clone(), |n| n.0.clone()),
            mode,
            lever: self.lever_hold.unwrap_or_else(|| panel::speed_fraction(3.6 * if self.flight.grounded || self.flight.landing { p.speed } else { self.flight.cruise })),
            auto: self.auto,
            music: self.music,
            santa: match self.view {
                View::Seat => None,
                View::Side => Some(Figure::Side),
                View::Front => Some(Figure::Front),
                View::Chase => Some(Figure::Back),
            },
        }
    }

    /// Estado del juego que oye el sonido.
    pub fn scene(&self, renderer: &Renderer) -> crate::audio::Scene {
        let p = &self.flight.pose;
        crate::audio::Scene { speed: if self.frozen { 45.0 } else { p.speed }, air: if self.proj.world == geo::World::Moon || self.outer { 0.0 } else { p.air }, delivered: self.delivered(renderer), hits: self.hits.0, power: self.hits.1 }
    }

    // -------------------------------------------------------------- letrero

    pub fn hud(&self, w: u32, h: u32, renderer: &Renderer) -> Vec<HudVertex> {
        let mut hud = Hud::new(w, h);
        let s = (h as f32 / 400.0).round().max(1.0);
        let line = 13.0 * s;
        let pad = 6.0 * s;
        let pose = &self.flight.pose;
        if self.show_hud && self.title.is_none() {
            let mode = if !self.placed {
                t("Cargando el mundo", "Loading the world").to_string()
            } else if self.frozen {
                t("Toma fija", "Still shot").to_string()
            } else if self.auto {
                format!("{}: {}", t("Piloto automático", "Autopilot"), self.pilot.label())
            } else if self.flight.grounded {
                t("Manual: en tierra", "Manual: on the ground").to_string()
            } else {
                t("Vuelo manual", "Manual flight").to_string()
            };
            let mut lines = vec![(hud::GOLD, self.place_name.clone()), (hud::WHITE, mode)];
            if let (true, Some((name, p))) = (self.auto, &self.pilot.destination) {
                let d = (p.x - pose.pos.x).hypot(p.z - pose.pos.z);
                lines.push((hud::WHITE, format!("{}: {name}  {:.1} km", t("Destino", "Destination"), d / 1000.0)));
            }
            let agl = self.flight.agl.map_or("---".to_string(), |a| format!("{:.0}", a.max(0.0)));
            lines.push((
                hud::WHITE,
                format!("{} {:.0} m  {} {agl} m  {:.0} km/h  {} {:03.0}", t("Altitud", "Altitude"), pose.pos.y, t("suelo", "ground"), pose.speed * 3.6, t("rumbo", "heading"), pose.yaw.to_degrees().rem_euclid(360.0)),
            ));
            lines.push((hud::WHITE, format!("{}: {}", t("Regalos entregados", "Gifts delivered"), self.delivered(renderer))));
            if let Some([a, b, x, y]) = self.pad.map(|p| p.names()) {
                let [l, r] = if self.pad == Some(Brand::PlayStation) { ["L1", "R1"] } else { ["LB", "RB"] };
                for text in [
                    t("Control: palanca izquierda volar · derecha mirar · gatillos velocidad", "Controller: left stick fly · right look · triggers speed").to_string(),
                    format!("{a} {} · {b} {} · {x} {} · {y} {}", t("aterrizar o despegar", "land or take off"), t("regresar", "back"), t("piloto", "pilot"), t("vista", "view")),
                    format!("{l} turbo · {r} {} · {}", t("rutina", "routine"), t("cruceta: arriba destinos, abajo música · Start menú", "D-pad: up destinations, down music · Start menu")),
                ] {
                    lines.push((hud::DIM, text));
                }
            }
            for (es, en) in [
                ("Mouse: botón izquierdo dirigir · derecho mirar · rueda velocidad", "Mouse: left button steer · right look · wheel speed"),
                ("El tablero y la palanca se manejan con el mouse · botón central: vista", "Use the dashboard and the lever with the mouse · middle button: view"),
                ("C mouse siempre · flechas o WASD volar · R y F velocidad · Shift turbo", "C mouse always · arrows or WASD fly · R and F speed · Shift boost"),
                ("L aterrizar o despegar · P piloto · N rutina · M destinos · B música", "L land or take off · P pilot · N routine · M destinations · B music"),
                ("V vista · H ayuda · F11 pantalla completa · Esc menú", "V view · H help · F11 full screen · Esc menu"),
                ("Mapa: © colaboradores de OpenStreetMap", "Map: © OpenStreetMap contributors"),
            ] {
                lines.push((hud::DIM, t(es, en).to_string()));
            }
            let width = lines.iter().map(|(_, t)| Hud::width(t, s)).fold(0.0, f32::max);
            let height = lines.len() as f32 * line + pad * 2.0 - 4.0 * s;
            let (x, y) = (pad * 2.0, pad * 2.0);
            hud.rect(x - pad, y - pad, width + pad * 2.0, height, hud::PANEL);
            for (i, (color, text)) in lines.iter().enumerate() {
                hud.text(x, y + i as f32 * line, s, *color, text);
            }
        }
        // Montado no hay tablero: lo esencial va en un renglón al pie.
        if self.animal.mounted() && self.view == View::Seat && !self.show_hud && self.title.is_none() && self.menu.is_none() && renderer.team.visible {
            let high = self.flight.agl.unwrap_or(pose.pos.y as f32).max(0.0);
            let mut text = format!("{:.0} km/h · {high:.0} m · {} {} · {}", pose.speed * 3.6, t("Regalos", "Gifts"), self.delivered(renderer), self.place_name);
            if let Some((name, to)) = self.guide.target.as_ref().filter(|_| !self.outer && self.proj.world != geo::World::Moon) {
                text += &format!(" · {}: {name} {:.0} km", t("Estrella", "Star"), (to.x - pose.pos.x).hypot(to.z - pose.pos.z) / 1000.0);
            }
            let tw = Hud::width(&text, s);
            let (x, y) = ((w as f32 - tw) * 0.5, h as f32 - 7.0 * s - pad * 3.0);
            hud.rect(x - pad * 2.0, y - pad, tw + pad * 4.0, 7.0 * s + pad * 2.0, hud::PANEL);
            hud.text(x, y, s, hud::GOLD, &text);
        }
        // En el asiento los avisos salen en el tablero.
        if self.title.is_none() && (self.view != View::Seat || self.animal.mounted() || !renderer.team.visible || self.fade < 0.5) {
            if let Some((text, _)) = &self.notice {
                let s2 = s * 2.0;
                let tw = Hud::width(text, s2);
                let (x, y) = ((w as f32 - tw) * 0.5, h as f32 * 0.16);
                hud.rect(x - pad * 2.0, y - pad * 2.0, tw + pad * 4.0, 7.0 * s2 + pad * 4.0, hud::PANEL);
                hud.text(x, y, s2, hud::GOLD, text);
            }
        }
        if let (Some(_), Some(sel)) = (&self.title, self.credits) {
            let keys = self.pad.map_or_else(
                || t("Enter abre la página · Esc vuelve", "Enter opens the page · Esc goes back").to_string(),
                |p| format!("{} {} · {} {}", p.names()[0], t("abre la página", "opens the page"), p.names()[1], t("vuelve", "goes back")),
            );
            credits::draw(&mut hud, w as f32, h as f32, sel, &keys);
        } else if let (Some(m), Some((s, line, f)), None) = (&self.title, self.title_grid(w as f32, h as f32), &self.menu) {
            if m.intro {
                // Rótulo de bombillas sobre el menú.
                let name = t("Trineo Nocturno", "Night Sleigh");
                let k = s * 3.2;
                let (x, y) = (f[0], f[1] - 13.5 * k);
                hud.text(x + k * 0.6, y + k * 0.6, k, [0.10, 0.02, 0.01, 0.9], name);
                hud.text(x, y, k, hud::GOLD, name);
            }
            hud.plaque(s, f);
            for (i, c) in m.items.iter().enumerate() {
                let y = f[1] + 8.0 * s + i as f32 * line;
                let on = i == m.sel;
                if on {
                    hud.rect(f[0] + 4.0 * s, y, f[2] - 8.0 * s, line - s, [1.0, 0.72, 0.22, 0.22]);
                    hud.text(f[0] + 8.0 * s, y + 4.0 * s, s, hud::GOLD, "›");
                }
                hud.text(f[0] + 18.0 * s, y + 4.0 * s, s, if on { hud::GOLD } else { hud::WHITE }, &self.choice_text(*c));
            }
        }
        if let Some(m) = &self.menu {
            let grid = MenuGrid::new(w as f32, h as f32);
            let (col_w, [x0, y0, pw, ph]) = (grid.col_w, grid.frame);
            hud.plaque(s, [x0, y0, pw, ph]);
            let (tx, ty) = (x0 + pad * 2.0, y0 + pad * 2.0);
            hud.text(tx, ty, s, hud::GOLD, t("Cerca: volar", "Nearby: fly"));
            hud.text(tx + col_w, ty, s, hud::GOLD, t("Mundo: saltar", "World: jump"));
            for (i, e) in m.entries.iter().enumerate() {
                let (x, y) = grid.cell(i, m.near);
                let on = i == m.sel;
                if on {
                    hud.rect(x - 2.0 * s, y - 3.0 * s, col_w - 4.0 * s, line, [1.0, 0.72, 0.22, 0.22]);
                    hud.text(x + 1.0 * s, y, s, hud::GOLD, "›");
                }
                let room = col_w - Hud::width(&e.detail, s) - 28.0 * s;
                hud.text(x + 12.0 * s, y, Hud::fit(&e.label, s, room), if on { hud::GOLD } else { hud::WHITE }, &e.label);
                hud.text(x + col_w - Hud::width(&e.detail, s) - 10.0 * s, y, s, hud::DIM, &e.detail);
            }
            if m.near == 0 && self.proj.world == geo::World::Earth {
                hud.text(tx, ty + 2.0 * line, s, hud::DIM, t("Buscando pueblos…", "Looking for towns…"));
            }
            hud.text(tx, y0 + ph - pad * 2.0 - 7.0 * s, s, hud::DIM, &self.pad.map_or_else(|| t("Flechas o mouse elegir · Enter o clic ir · M o Esc cerrar", "Arrows or mouse choose · Enter or click go · M or Esc close").to_string(), |p| { let [a, b, ..] = p.names(); format!("{} · {a} {} · {b} {}", t("Cruceta o palanca elegir", "D-pad or stick to choose"), t("ir", "go"), t("cerrar", "close")) }));
        }
        hud.verts
    }
}
