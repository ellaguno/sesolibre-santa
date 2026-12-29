#![cfg_attr(windows, windows_subsystem = "windows")]

mod astro;
mod audio;
mod autopilot;
mod camera;
mod climate;
mod credits;
mod game;
mod hud;
mod pixel;
mod places;
mod flight;
mod font;
mod geo;
mod guide;
mod lang;
#[cfg(target_os = "macos")]
mod mac;
mod net;
mod capture;
mod noise;
mod pad;
mod renderer;
mod space;
mod team;
mod terrain;
mod town;
mod ufo;
mod vector;
mod vram;
mod window;

use anyhow::{Context, Result};
use glam::{DVec3, Vec2, Vec3};

/// Parámetros del mundo que comparten la ventana y la captura.
#[derive(Clone)]
pub struct Settings {
    /// Instante inicial, segundos Unix UTC.
    pub unix_start: f64,
    pub lat: f64,
    pub lon: f64,
    pub cloud_cover: f32,
    /// Base de las nubes, metros sobre el nivel del mar.
    pub cloud_base: f32,
    pub moon_scale: f32,
    pub exposure: f32,
    /// Viento en m/s (este, sur).
    pub wind: Vec2,
}

impl Settings {
    pub fn sky(&self, time: f32) -> astro::Sky {
        astro::compute(self.unix_start + time as f64, self.lat, self.lon)
    }
}

/// Punto de partida y vista, comunes a la ventana y a la captura.
pub struct Start {
    /// Postura inicial del trineo; `None` = sobre el origen del mundo.
    pub sleigh: Option<team::SleighPose>,
    pub view: flight::View,
    pub fov: f32,
    pub show_team: bool,
    /// Quién tira del trineo.
    pub animal: team::Animal,
    /// Con --agl: ojos y objetivo dados como altura sobre el terreno.
    pub above_ground: Option<(DVec3, DVec3)>,
    /// Altura sobre el terreno del vuelo de prueba (m).
    pub altitude: f64,
    /// Rutina con la que arranca el piloto automático.
    pub routine: Option<autopilot::Routine>,
    /// Arrancar con el mando manual.
    pub manual: bool,
    /// Con --pos y sin rutina, el trineo no se mueve (captura).
    pub frozen: bool,
    pub hud: bool,
    pub menu: bool,
    /// Nivel de calidad fijo en la ventana (0 = máxima); `None` = automático.
    pub quality: Option<usize>,
    pub audio: bool,
    pub music: bool,
    pub volume: f32,
    /// Villancico con el que empieza la música.
    pub song: usize,
    /// Acciones de la captura: (segundo, acción).
    pub script: Vec<(f32, String)>,
    /// Mundo en el que se arranca.
    pub world: geo::World,
    /// Arrancar con el menú principal.
    pub title: bool,
    /// Destino del mundo al que saltar al arrancar.
    pub goto: Option<String>,
}

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

pub async fn request_gpu(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Result<(wgpu::Adapter, Gpu)> {
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .context("no se encontró un adaptador gráfico compatible")?;
    let info = adapter.get_info();
    log::info!("GPU: {} ({:?}, {:?})", info.name, info.device_type, info.backend);
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor { label: Some("trineo"), ..Default::default() })
        .await?;
    vram::watch(&device);
    Ok((adapter, Gpu { device, queue }))
}

/// Un solo aviso visible por sesión cuando fallan las descargas; el resto, a depuración.
pub fn offline_notice(what: &str) {
    static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if SHOWN.swap(true, std::sync::atomic::Ordering::Relaxed) {
        log::debug!("sin datos: {what}");
    } else {
        log::warn!("no se pudieron bajar datos del mapa ({what}); donde falten se inventa el relieve y no hay poblaciones");
    }
}

struct Args {
    capture_dir: Option<String>,
    frames: u32,
    fps: u32,
    width: u32,
    height: u32,
    cloud_steps: u32,
    bench: bool,
    view: flight::View,
    show_team: bool,
    animal: team::Animal,
    agl: bool,
    routine: Option<autopilot::Routine>,
    manual: bool,
    hud: Option<bool>,
    menu: bool,
    title: bool,
    script: Vec<(f32, String)>,
    /// Se pidió un lugar o una rutina: sin menú de arranque.
    direct: bool,
    world: geo::World,
    goto: Option<String>,
    quality: Option<usize>,
    video: Option<String>,
    seconds: Option<f32>,
    audio: bool,
    music: bool,
    volume: f32,
    song: usize,
    melody: Option<String>,
    alt: f64,
    fur: f32,
    pos: Option<DVec3>,
    look: Option<DVec3>,
    fov: f32,
    settings: Settings,
}

fn vec3(s: &str) -> Result<DVec3> {
    let v: Vec<f64> = s.split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>()?;
    anyhow::ensure!(v.len() == 3, "se esperaba X,Y,Z");
    Ok(DVec3::new(v[0], v[1], v[2]))
}

const HELP: &str = "trineo [opciones]

Sin --capture abre la ventana con el menú de arranque, en el Polo Norte.
El piloto automático encadena rutinas: reparto, vuelo rasante, sobre las nubes,
aterrizaje y viaje.
  P piloto automático sí/no · N siguiente rutina · M destinos (flechas y Enter, o clic)
  Mouse: arrastrar con el botón izquierdo dirige · rueda cambia la velocidad ·
    botón derecho mira alrededor · C deja el mouse al mando sin apretar botones
    Clic en el tablero: letrero o brújula = destinos, foquitos = piloto y música,
    velocímetro o palanca = velocidad (la palanca se arrastra; al fondo, aterriza);
    botón central = vista
  F11 (o maximizar) pantalla completa; Esc sale de ella
  A/D o ←/→ girar · W/S o ↑/↓ picar/subir · R/F acelerar/frenar · Shift turbo
  L aterrizar aquí mismo, o despegar
    (tocar un mando quita el piloto; se puede tocar el suelo o un tejado a
     cualquier velocidad; para ir a la Luna, apuntarle y acelerar con R)
  Control de juego: palanca izquierda vuela, derecha mira, gatillos velocidad,
    A/cruz aterrizar, X/cuadrado piloto, Y/triángulo vista, LB turbo, RB rutina,
    cruceta destinos y música, Start menú, Select ayuda
  B música sí/no · V cambiar de vista · H ayuda y datos en pantalla · Esc menú

Juego:
  --manual                arranca con el mando manual
  --routine RUTINA        reparto, rasante, nubes, aterrizaje, viaje o luna
  --goto LUGAR            salta al arrancar a un destino de la lista (p. ej. Praga, polo, oriente o luna)
  --polo / --luna         arranca en la aldea del Polo Norte o en la Luna
  --oriente               arranca con los Reyes Magos en su campamento del desierto
  --inicio                muestra el menú de arranque (es lo normal si no se pide lugar ni rutina)
  --lang es|en            idioma; por omisión el del sistema (español, o inglés si es otro)
  --hud / --no-hud        ayuda y datos en pantalla (no por omisión: están en el tablero)
  --menu                  con --capture: muestra la lista de destinos

Sonido (villancicos arreglados con un sintetizador propio; con --capture se
escribe DIR/audio.wav):
  --song N                villancico inicial: 1 Adeste fideles, 2 Jingle Bells, 3 Noche de paz,
                          4 Deck the Halls, 5 We Wish You a Merry Christmas, 6 Joy to the World
  --no-music              solo viento, cascabeles y avisos de regalo
  --volume 0..2           volumen general (1)
  --no-audio              sin sonido
  --melody ARCHIVO.wav    escribe solo la melodía de --song y sale (para revisar notas)

Mundo:
  --utc AAAA-MM-DDTHH:MM  fecha y hora UTC (por omisión 2026-12-24T21:30, Nochebuena con luna llena)
  --lat G --lon G         lugar en grados (por omisión 47.27 N, 11.39 E: Innsbruck)
  --clouds 0..1           cobertura de nubes (0.35)
  --cloud-base M          altura de la base de las nubes sobre el mar (2600)
  --moon-scale N          tamaño de la luna respecto al real (2.2)
  --exposure N            exposición (0.6)

Trineo y cámara:
  --pos X,Y,Z  --look X,Y,Z   dónde están los ojos del pasajero y hacia dónde va el trineo
                              (metros; +X este, +Z sur, Y = altitud sobre el mar)
  --view VISTA                asiento (por omisión), detras, lado o frente
  --fov GRADOS                campo de visión vertical (60)
  --tiro renos|caballos|reyes quién tira del trineo, o a lomo con los Reyes Magos
                              (melchor, gaspar o baltasar para ir con uno en particular)
  --no-team                   oculta el tiro y el trineo
  --alt METROS                altura inicial sobre el terreno sin --pos (380)
  --agl                       la Y de --pos y --look es altura sobre el terreno (solo --capture)

Ventana:
  --quality NIVEL         auto (por omisión: se ajusta sola para mantener la fluidez),
                          alta, media o baja

Video (sin ventana, a paso de tiempo fijo y calidad máxima; el mismo comando
produce siempre el mismo resultado):
  --video ARCHIVO.mp4     escribe el video con su sonido directamente (necesita ffmpeg)
  --seconds N             duración; alternativa a --frames
  --capture DIR           en vez de un video, cuadros PNG sueltos y audio.wav
  --frames N --fps N --size ANCHOxALTO --cloud-steps N
  --fur N                 detalle de los animales: 0.5 mínimo, 0.9 medio, 1 completo
  --guion S:ACCION,...    acciones en ciertos segundos: arriba, abajo, enter, esc, destinos,
                          aterrizar, piloto, manual, rutina, vista, tiro, rey, creditos, luna (o de
                          regreso), ovni, palanca=0..1, soltar
  --bench                 con --capture: mide ms por cuadro sin escribir archivos";

const HELP_EN: &str = "trineo [options]

Without --capture it opens the window with the start menu, at the North Pole.
  Mouse: drag with the left button to steer, wheel for speed, right button to look
  Arrows or WASD fly · R/F speed · Shift boost · L land or take off · P autopilot
  N next routine · M destinations · B music · V view · H help · F11 full screen · Esc menu

Main options (run with --lang es for the full list, in Spanish):
  --lang es|en            language; the system one by default
  --goto PLACE            jump to a destination (Prague, pole, moon...)
  --lat D --lon D         any place, in degrees
  --utc YYYY-MM-DDTHH:MM  date and time
  --manual                start with manual controls
  --tiro reindeer|horses|kings  who pulls the sleigh, or ride with the Three Kings
                          (melchior, caspar or balthazar to pick one)
  --quality auto|alta|media|baja
  --no-music  --no-audio  --volume 0..2
  --video FILE.mp4 --seconds N --size WxH   render a video (needs ffmpeg)";

fn parse_args() -> Result<Args> {
    let mut a = Args {
        capture_dir: None,
        frames: 120,
        fps: 30,
        width: 1920,
        height: 1080,
        cloud_steps: 0,
        bench: false,
        view: flight::View::Seat,
        show_team: true,
        animal: team::Animal::Reindeer,
        agl: false,
        routine: None,
        manual: false,
        hud: None,
        menu: false,
        title: false,
        script: Vec::new(),
        direct: false,
        world: geo::World::Earth,
        goto: None,
        quality: None,
        video: None,
        seconds: None,
        audio: true,
        music: true,
        volume: 1.0,
        song: 0,
        melody: None,
        alt: 380.0,
        fur: 0.0,
        pos: None,
        look: None,
        fov: 60.0,
        settings: Settings {
            unix_start: astro::unix_from_civil(2026, 12, 24, 21, 30),
            lat: 47.27,
            lon: 11.39,
            cloud_cover: 0.35,
            cloud_base: 2600.0,
            moon_scale: 2.2,
            exposure: 0.6,
            wind: Vec2::new(16.0, 7.0),
        },
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        a.direct |= matches!(arg.as_str(), "--lat" | "--lon" | "--pos" | "--routine" | "--manual" | "--goto" | "--alt" | "--menu" | "--polo" | "--luna" | "--oriente");
        let mut val = || it.next().with_context(|| format!("falta el valor de {arg}"));
        match arg.as_str() {
            "--capture" => a.capture_dir = Some(val()?),
            "--frames" => a.frames = val()?.parse()?,
            "--fps" => a.fps = val()?.parse()?,
            "--cloud-steps" => a.cloud_steps = val()?.parse()?,
            "--size" => {
                let v = val()?;
                let (w, h) = v.split_once('x').context("--size espera ANCHOxALTO")?;
                a.width = w.parse()?;
                a.height = h.parse()?;
            }
            "--utc" => a.settings.unix_start = astro::parse_utc(&val()?).context("--utc espera AAAA-MM-DDTHH:MM")?,
            "--lat" => a.settings.lat = val()?.parse()?,
            "--lon" => a.settings.lon = val()?.parse()?,
            "--clouds" => a.settings.cloud_cover = val()?.parse()?,
            "--cloud-base" => a.settings.cloud_base = val()?.parse()?,
            "--moon-scale" => a.settings.moon_scale = val()?.parse()?,
            "--exposure" => a.settings.exposure = val()?.parse()?,
            "--pos" => a.pos = Some(vec3(&val()?)?),
            "--look" => a.look = Some(vec3(&val()?)?),
            "--fov" => a.fov = val()?.parse()?,
            "--bench" => a.bench = true,
            "--view" => a.view = flight::View::parse(&val()?).context("--view espera asiento, detras, lado o frente")?,
            "--no-team" => a.show_team = false,
            "--tiro" => a.animal = match val()?.as_str() {
                "renos" | "reindeer" => team::Animal::Reindeer,
                "caballos" | "horses" => team::Animal::Horse,
                "reyes" | "kings" | "gaspar" | "caspar" => team::Animal::Kings(team::King::Caspar),
                "melchor" | "melchior" => team::Animal::Kings(team::King::Melchior),
                "baltasar" | "balthazar" => team::Animal::Kings(team::King::Balthazar),
                _ => anyhow::bail!("--tiro espera renos, caballos, reyes, melchor, gaspar o baltasar"),
            },
            "--agl" => a.agl = true,
            "--routine" => a.routine = Some(autopilot::Autopilot::parse(&val()?).context("--routine espera reparto, rasante, nubes, aterrizaje o viaje")?),
            "--manual" => a.manual = true,
            "--hud" => a.hud = Some(true),
            "--no-hud" => a.hud = Some(false),
            "--menu" => a.menu = true,
            "--goto" => a.goto = Some(val()?),
            "--inicio" => a.title = true,
            "--guion" => {
                for step in val()?.split(',') {
                    let (at, what) = step.split_once(':').context("--guion espera SEGUNDO:ACCION,...")?;
                    a.script.push((at.trim().parse()?, what.trim().to_string()));
                }
            }
            "--polo" => a.world = geo::World::Pole,
            "--luna" => a.world = geo::World::Moon,
            "--oriente" => {
                a.world = geo::World::Desert;
                if !a.animal.mounted() {
                    a.animal = team::Animal::Kings(team::King::Caspar);
                }
            }
            "--lang" => lang::set_english(match val()?.as_str() {
                "es" => false,
                "en" => true,
                _ => anyhow::bail!("--lang espera es o en"),
            }),
            "--quality" => {
                a.quality = match val()?.as_str() {
                    "auto" => None,
                    "alta" => Some(0),
                    "media" => Some(2),
                    "baja" => Some(4),
                    _ => anyhow::bail!("--quality espera auto, alta, media o baja"),
                }
            }
            "--video" => a.video = Some(val()?),
            "--seconds" => a.seconds = Some(val()?.parse()?),
            "--no-audio" => a.audio = false,
            "--no-music" => a.music = false,
            "--volume" => a.volume = val()?.parse::<f32>()?.clamp(0.0, 2.0),
            "--song" => a.song = val()?.parse::<usize>()?.saturating_sub(1),
            "--melody" => a.melody = Some(val()?),
            "--alt" => a.alt = val()?.parse()?,
            "--fur" => a.fur = val()?.parse()?,
            // Para empaquetar: escribe el icono y sale.
            "--icon" => {
                capture::write_png(std::path::Path::new(&val()?), 1024, 1024, &team::panel::icon(1024))?;
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("{}", lang::t(HELP, HELP_EN));
                std::process::exit(0);
            }
            other => anyhow::bail!("argumento desconocido: {other} (use --help)"),
        }
    }
    Ok(a)
}

/// En Windows el programa no abre consola propia; si se lanzó desde una, la usa.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
    }
    // SAFETY: llamada sin punteros; si no hay consola madre, falla sin efecto.
    unsafe { AttachConsole(u32::MAX) };
}

fn main() -> Result<()> {
    #[cfg(windows)]
    attach_console();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,trineo=info")).init();
    lang::detect();
    let mut args = parse_args()?;
    args.title |= !args.direct && args.capture_dir.is_none() && args.video.is_none();
    if args.title {
        args.world = args.animal.home();
    }
    if args.world == geo::World::Desert {
        // La misma hora solar que en el lugar de costumbre.
        args.settings.unix_start -= (geo::DESERT.1 - args.settings.lon) / 360.0 * 86_400.0;
        (args.settings.lat, args.settings.lon) = geo::DESERT;
    }
    if args.world == geo::World::Pole {
        args.settings.lat = 89.9;
    }
    let sky = args.settings.sky(0.0);
    let deg = |v: Vec3| (v.y.asin().to_degrees(), v.x.atan2(-v.z).to_degrees().rem_euclid(360.0));
    let ((ma, mz), (sa, _)) = (deg(sky.moon_dir), deg(sky.sun_dir));
    log::info!("luna: altura {ma:.1}°, acimut {mz:.1}°, iluminada {:.0} %; sol: altura {sa:.1}°", sky.moon_phase * 100.0);

    // Con --pos los ojos del pasajero quedan justo ahí, mirando hacia --look.
    let eyes = args.pos.map(|eye| (eye, args.look.unwrap_or(eye + DVec3::new(0.0, 0.0, -1.0))));
    let sleigh = eyes.map(|(eye, look)| flight::sleigh_at(eye, look));
    let start = Start { sleigh, view: args.view, fov: args.fov.to_radians(), show_team: args.show_team, animal: args.animal, above_ground: eyes.filter(|_| args.agl),
        altitude: args.alt,
        routine: args.routine,
        manual: args.manual,
        frozen: args.capture_dir.is_some() || args.video.is_some(),
        hud: args.hud.unwrap_or(false),
        menu: args.menu,
        world: args.world,
        title: args.title,
        script: args.script,
        goto: args.goto,
        quality: args.quality,
        audio: args.audio,
        music: args.music,
        volume: args.volume,
        song: args.song,
    };
    if let Some(path) = &args.melody {
        let (samples, line) = audio::Engine::render_melody(48_000.0, args.song)?;
        audio::write_wav(std::path::Path::new(path), 48_000, &samples)?;
        for (t, d, n) in line {
            println!("{t:.3} {d:.3} {n}");
        }
        return Ok(());
    }
    let frames = args.seconds.map_or(args.frames, |s| (s * args.fps as f32).round().max(1.0) as u32);
    // --video usa una carpeta temporal propia para sus archivos intermedios.
    let capture_dir = args.capture_dir.clone().or_else(|| args.video.as_ref().map(|_| std::env::temp_dir().join(format!("trineo-{}", std::process::id())).to_string_lossy().into_owned()));
    match capture_dir {
        Some(dir) => capture::run(&capture::Job {
            dir: &dir,
            video: args.video.as_deref(),
            frames,
            fps: args.fps,
            width: args.width,
            height: args.height,
            cloud_steps: if args.cloud_steps > 0 { args.cloud_steps } else { 128 },
            fur_quality: if args.fur > 0.0 { args.fur } else { 2.0 },
            bench: args.bench,
            start: &start,
            settings: &args.settings,
        }),
        None => window::run(args.settings, start, if args.cloud_steps > 0 { args.cloud_steps } else { 64 }),
    }
}
