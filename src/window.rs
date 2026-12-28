//! Modo interactivo: ventana, teclado y ratón para volar el trineo.

use std::{collections::HashSet, sync::Arc, time::Instant};

use anyhow::Result;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorIcon, Fullscreen, Window, WindowId},
};

use crate::{
    flight::Controls,
    game::{Ask, Game, MENU_ROWS},
    lang::t,
    renderer::{FrameParams, Renderer},
    team::panel::Button,
    Gpu, Settings, Start,
};

struct State {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Renderer,
}

/// Niveles de calidad: (escala de la resolución interna, capas de pelo, pasos de nube).
const LEVELS: [(f32, f32, f32); 5] = [(1.0, 1.0, 1.0), (0.85, 1.0, 0.9), (0.72, 0.8, 0.75), (0.6, 0.6, 0.6), (0.5, 0.5, 0.5)];

/// Ajuste automático: baja de nivel si los cuadros tardan, sube si sobran.
struct Quality {
    level: usize,
    auto: bool,
    /// Tiempo medio por cuadro, suavizado (s).
    frame: f32,
    since_change: f32,
    /// Tras subir y tener que volver a bajar, no reintentar en un rato.
    hold: f32,
    raised: bool,
}

impl Quality {
    /// Devuelve cierto si cambió de nivel.
    fn tick(&mut self, dt: f32) -> bool {
        self.frame += (dt - self.frame) * (dt * 2.0).min(1.0);
        self.since_change += dt;
        self.hold -= dt;
        if !self.auto || self.since_change < 1.5 {
            return false;
        }
        if self.frame > 1.0 / 27.0 && self.level + 1 < LEVELS.len() {
            if self.raised && self.since_change < 8.0 {
                self.hold = 90.0;
            }
            self.level += 1;
            self.raised = false;
        } else if self.frame < 1.0 / 50.0 && self.level > 0 && self.hold <= 0.0 && self.since_change > 4.0 {
            self.level -= 1;
            self.raised = true;
        } else {
            return false;
        }
        self.since_change = 0.0;
        true
    }
}

struct App {
    instance: wgpu::Instance,
    start: Start,
    cloud_steps: u32,
    frame: u32,
    state: Option<State>,
    quality: Quality,
    game: Game,
    sound: Option<crate::audio::output::Output>,
    keys: HashSet<KeyCode>,
    pads: crate::pad::Pads,
    /// La ventana está al frente.
    focused: bool,
    last_cursor: Option<(f64, f64)>,
    cursor: (f32, f32),
    /// Botón izquierdo apretado: de dónde salió el arrastre.
    drag: Option<(f32, f32)>,
    /// El ratón dirige sin apretar nada, medido desde el centro de la ventana.
    mouse_fly: bool,
    /// Segundos de acelerador pendientes por la rueda.
    wheel: f32,
    /// Última vez que se movió el ratón, para esconder el cursor.
    moved: Instant,
    pointer: (CursorIcon, bool),
    maximized: bool,
    start_time: Instant,
    last_frame: Instant,
    fps_frames: u32,
    fps_since: Instant,
    error: Option<anyhow::Error>,
    quit: bool,
}

impl App {
    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<State> {
        let attrs = Window::default_attributes()
            .with_title(t("Trineo nocturno", "Night Sleigh"))
            .with_inner_size(PhysicalSize::new(1600, 900));
        let window = Arc::new(event_loop.create_window(attrs)?);
        let surface = self.instance.create_surface(window.clone())?;
        let (adapter, gpu) = pollster::block_on(crate::request_gpu(&self.instance, Some(&surface)))?;
        let size = window.inner_size();
        // Sin tarjeta gráfica todo lo dibuja el procesador: empezar por lo más ligero.
        if self.quality.auto && adapter.get_info().device_type == wgpu::DeviceType::Cpu {
            self.quality.level = LEVELS.len() - 1;
        }
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| anyhow::anyhow!("la superficie no es compatible con el adaptador"))?;
        // El pase final entrega color lineal: hace falta un formato sRGB.
        config.format = caps.formats.iter().copied().find(|f| f.has_srgb_suffix()).unwrap_or(caps.formats[0]);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, config.format, config.width, config.height, self.game.proj())?;
        renderer.team.visible = self.start.show_team;
        Ok(State { window, surface, config, gpu, renderer })
    }

    fn axis(&self, pos: &[KeyCode], neg: &[KeyCode]) -> f32 {
        let any = |keys: &[KeyCode]| keys.iter().any(|k| self.keys.contains(k)) as i32 as f32;
        any(pos) - any(neg)
    }

    /// Mando del ratón: (giro, subida), cada uno de -1 a 1.
    fn stick(&self) -> (f32, f32) {
        let Some(st) = &self.state else { return (0.0, 0.0) };
        let (w, h) = (st.config.width as f32, st.config.height as f32);
        let from = match self.drag {
            Some(p) => p,
            None if self.mouse_fly && !self.game.looking => (w * 0.5, h * 0.5),
            None => return (0.0, 0.0),
        };
        // Recorrido completo a un cuarto de la altura; zona muerta al centro.
        let shape = |d: f32| {
            let t = d / (h * 0.25);
            (t.signum() * ((t.abs() - 0.06) / 0.94).max(0.0).powf(1.3)).clamp(-1.0, 1.0)
        };
        (shape(self.cursor.0 - from.0), shape(from.1 - self.cursor.1))
    }

    fn toggle_fullscreen(&mut self) {
        let Some(st) = &self.state else { return };
        if st.window.fullscreen().is_some() {
            st.window.set_fullscreen(None);
            // Si venía de maximizar, vuelve a una ventana normal.
            st.window.set_maximized(false);
        } else {
            st.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    /// Mano sobre lo que se puede oprimir; en pantalla completa el cursor
    /// quieto desaparece.
    fn update_pointer(&mut self) {
        let Some(st) = &self.state else { return };
        let (w, h) = (st.config.width as f32, st.config.height as f32);
        let hand = self.game.lever_hold.is_some() || self.drag.is_none() && self.game.button_at(self.cursor.0, self.cursor.1, w, h).is_some();
        let idle = st.window.fullscreen().is_some() && self.game.menu.is_none() && !self.game.in_title() && self.moved.elapsed().as_secs_f32() > 3.0;
        let want = (if hand { CursorIcon::Pointer } else { CursorIcon::Default }, !idle);
        if want != self.pointer {
            st.window.set_cursor(want.0);
            st.window.set_cursor_visible(want.1);
            self.pointer = want;
        }
    }

    fn redraw(&mut self) {
        use KeyCode::*;
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        self.update_pointer();
        let (mx, my) = self.stick();
        let notch = if self.wheel.abs() > 1e-4 { self.wheel.signum() * (self.wheel.abs() / dt.max(1e-3)).min(1.0) } else { 0.0 };
        self.wheel -= notch * dt;
        let music = self.game.music;
        let pad = self.pads.step(&mut self.game, self.focused, dt);
        if self.sound.is_none() {
            self.game.music = music;
        }
        if pad.active() {
            (self.mouse_fly, self.game.lever_hold) = (false, None);
        }
        let controls = Controls {
            turn: (self.axis(&[KeyD, ArrowRight], &[KeyA, ArrowLeft]) + mx + pad.turn).clamp(-1.0, 1.0),
            climb: (self.axis(&[KeyS, ArrowDown], &[KeyW, ArrowUp]) + my + pad.climb).clamp(-1.0, 1.0),
            throttle: (self.axis(&[KeyR], &[KeyF]) + notch + pad.throttle).clamp(-1.0, 1.0),
            boost: self.keys.contains(&ShiftLeft) || pad.boost,
            land: false,
        };

        let flying = controls.active();
        let controls = if self.game.menu.is_some() { Controls::default() } else { controls };
        if flying && self.game.menu.is_none() && !self.game.in_title() {
            // Tocar un mando le quita el trineo al piloto automático.
            self.game.auto = false;
        }
        if let Some(ask) = self.game.ask.take() {
            match ask {
                Ask::Screen => self.toggle_fullscreen(),
                Ask::Open(url) => {
                    // En pantalla completa el navegador quedaría tapado.
                    if self.state.as_ref().is_some_and(|s| s.window.fullscreen().is_some()) {
                        self.toggle_fullscreen();
                    }
                    crate::credits::open(url);
                }
                Ask::Quit => self.quit = true,
            }
        }
        let Some(st) = self.state.as_mut() else { return };
        // La carga del mundo no cuenta para medir el rendimiento.
        let busy = st.renderer.terrain.loading() + st.renderer.town.loading() > 0;
        let short = crate::vram::take_short();
        if short {
            self.quality.level = (self.quality.level + 1).min(LEVELS.len() - 1);
            (self.quality.hold, self.quality.since_change) = (60.0, 0.0);
            st.renderer.squeeze();
        }
        if short || (!busy && self.quality.tick(dt)) || self.frame == 0 {
            log::debug!("calidad {} ({:.1} ms por cuadro)", LEVELS.len() - self.quality.level, self.quality.frame * 1000.0);
            let scale = LEVELS[self.quality.level].0;
            st.renderer.resize(&st.gpu.device, ((st.config.width as f32 * scale) as u32).max(16), ((st.config.height as f32 * scale) as u32).max(16));
        }
        let (_, fur, clouds) = LEVELS[self.quality.level];
        let time = (now - self.start_time).as_secs_f32();
        let camera = self.game.step(&st.gpu.device, &st.gpu.queue, &mut st.renderer, &controls, dt, time, false);
        let sleigh = self.game.flight.pose;
        st.renderer.animate(&st.gpu.queue, &camera, &sleigh, dt, time, fur);
        if let Some(out) = &self.sound {
            if let Ok(mut s) = out.shared.lock() {
                s.scene = self.game.scene(&st.renderer);
                let on = self.game.music;
                if let Some(e) = s.engine.as_mut().filter(|e| e.music != on) {
                    e.set_music(on);
                }
            }
        }
        let (w, h) = (st.config.width, st.config.height);
        let hud = self.game.hud(w, h, &st.renderer);
        st.renderer.set_hud(&st.gpu.queue, &hud);

        self.fps_frames += 1;
        let span = (now - self.fps_since).as_secs_f32();
        if span >= 1.0 {
            let fps = self.fps_frames as f32 / span;
            st.window.set_title(&format!(
                "{} — {fps:.0} fps ({:.1} ms) · {} {}{} · {:.0} km/h · {} {}",
                t("Trineo nocturno", "Night Sleigh"),
                1000.0 / fps,
                t("calidad", "quality"),
                LEVELS.len() - self.quality.level,
                if self.quality.auto { " auto" } else { "" },
                sleigh.speed * 3.6,
                self.game.delivered(&st.renderer),
                t("regalos", "gifts")
            ));
            log::debug!("{fps:.0} fps, calidad {}", LEVELS.len() - self.quality.level);
            self.fps_frames = 0;
            self.fps_since = now;
        }

        use wgpu::CurrentSurfaceTexture as T;
        let tex = match st.surface.get_current_texture() {
            T::Success(t) | T::Suboptimal(t) => t,
            T::Outdated | T::Lost => {
                st.surface.configure(&st.gpu.device, &st.config);
                st.window.request_redraw();
                return;
            }
            _ => {
                st.window.request_redraw();
                return;
            }
        };
        let view = tex.texture.create_view(&Default::default());
        let mut encoder = st.gpu.device.create_command_encoder(&Default::default());
        let set = &self.game.settings;
        let sky = self.game.sky(time);
        let heavens = self.game.heavens(time);
        self.frame = self.frame.wrapping_add(1);
        let frame = FrameParams {
            time,
            frame: self.frame,
            sky: &sky,
            exposure: set.exposure,
            cloud_cover: set.cloud_cover,
            cloud_steps: ((self.cloud_steps as f32 * clouds) as u32).max(8),
            wind: set.wind * time,
            heavens: &heavens,
            cloud_layer: (set.cloud_base, set.cloud_base + 1400.0),
        };
        st.renderer.render(&st.gpu.queue, &mut encoder, &view, &camera, &frame);
        st.gpu.queue.submit([encoder.finish()]);
        st.window.pre_present_notify();
        st.gpu.queue.present(tex);
        st.window.request_redraw();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_none() {
            match self.init(event_loop) {
                Ok(s) => {
                    s.window.request_redraw();
                    self.state = Some(s);
                }
                Err(e) => {
                    self.error = Some(e);
                    event_loop.exit();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(st) = self.state.as_ref() {
                    // Maximizar la ventana es pedir la pantalla completa.
                    let max = st.window.is_maximized();
                    if max && !self.maximized && st.window.fullscreen().is_none() {
                        st.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                    }
                    self.maximized = max;
                }
                if let Some(st) = self.state.as_mut() {
                    if size.width > 0 && size.height > 0 {
                        log::debug!("ventana {}x{}, completa: {}, maximizada: {}", size.width, size.height, st.window.fullscreen().is_some(), st.window.is_maximized());
                        st.config.width = size.width;
                        st.config.height = size.height;
                        st.surface.configure(&st.gpu.device, &st.config);
                        let scale = LEVELS[self.quality.level].0;
                        st.renderer.resize(&st.gpu.device, ((size.width as f32 * scale) as u32).max(16), ((size.height as f32 * scale) as u32).max(16));
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        let full = self.state.as_ref().is_some_and(|s| s.window.fullscreen().is_some());
                        let alt = self.keys.contains(&KeyCode::AltLeft) || self.keys.contains(&KeyCode::AltRight);
                        let enter = code == KeyCode::Enter && alt;
                        if !event.repeat && (code == KeyCode::F11 || enter || (code == KeyCode::Escape && full && self.game.menu.is_none() && !self.game.in_title())) {
                            self.toggle_fullscreen();
                            return;
                        }
                        let g = &mut self.game;
                        if g.menu.is_none() && g.in_title() {
                            match code {
                                KeyCode::ArrowUp | KeyCode::KeyW => g.title_move(-1),
                                KeyCode::ArrowDown | KeyCode::KeyS => g.title_move(1),
                                KeyCode::ArrowLeft | KeyCode::KeyA => g.title_side(-1),
                                KeyCode::ArrowRight | KeyCode::KeyD => g.title_side(1),
                                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space if !event.repeat => g.title_accept(),
                                KeyCode::Escape if !event.repeat => g.title_back(),
                                _ => {}
                            }
                            return;
                        }
                        match (code, g.menu.is_some()) {
                            (KeyCode::Escape | KeyCode::KeyM | KeyCode::Tab, true) => g.menu = None,
                            (KeyCode::ArrowUp | KeyCode::KeyW, true) => g.menu_move(-1),
                            (KeyCode::ArrowDown | KeyCode::KeyS, true) => g.menu_move(1),
                            (KeyCode::ArrowLeft | KeyCode::KeyA, true) => g.menu_move(-(MENU_ROWS as i32)),
                            (KeyCode::ArrowRight | KeyCode::KeyD, true) => g.menu_move(MENU_ROWS as i32),
                            (KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space, true) => g.menu_accept(),
                            (KeyCode::Escape, false) if !event.repeat => g.open_title(),
                            (KeyCode::KeyL, false) if !event.repeat => {
                                g.land();
                                self.mouse_fly = false;
                            }
                            (KeyCode::KeyM | KeyCode::Tab, false) if !event.repeat => g.open_menu(),
                            (KeyCode::KeyV, false) if !event.repeat => g.view = g.view.next(),
                            (KeyCode::KeyN, false) if !event.repeat => {
                                g.next_routine();
                                self.mouse_fly = false;
                            }
                            (KeyCode::KeyB, _) if !event.repeat => g.music = self.sound.is_some() && !g.music,
                            (KeyCode::KeyC, false) if !event.repeat => {
                                self.mouse_fly = !self.mouse_fly;
                                g.tell(if self.mouse_fly { t("Mouse al mando", "Mouse steers") } else { t("Mouse libre", "Mouse free") });
                                g.auto = !self.mouse_fly && g.auto;
                            }
                            (KeyCode::KeyP, false) if !event.repeat => {
                                g.auto = !g.auto;
                                self.mouse_fly = false;
                            }
                            (KeyCode::KeyH, false) if !event.repeat => g.show_hud = !g.show_hud,
                            _ => {}
                        }
                        self.keys.insert(code);
                    } else {
                        self.keys.remove(&code);
                    }
                }
            }
            WindowEvent::Focused(true) => {
                log::debug!("ventana al frente");
                self.focused = true;
            }
            WindowEvent::Focused(false) => {
                log::debug!("ventana sin foco");
                self.focused = false;
                self.keys.clear();
                self.wheel = 0.0;
                self.game.looking = false;
                self.drag = None;
                self.game.lever_hold = None;
                self.mouse_fly = false;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } => {
                self.game.looking = state == ElementState::Pressed;
                self.last_cursor = None;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let size = self.state.as_ref().map(|s| (s.config.width as f32, s.config.height as f32));
                match (state, size) {
                    (ElementState::Pressed, Some((w, h))) if self.game.menu.is_some() => {
                        if self.game.menu_point(self.cursor.0, self.cursor.1, w, h) {
                            self.mouse_fly = false;
                            self.game.menu_accept();
                        } else if self.game.menu_outside(self.cursor.0, self.cursor.1, w, h) {
                            self.game.menu = None;
                        }
                    }
                    (ElementState::Pressed, Some((w, h))) if self.game.in_title() => {
                        if self.game.title_point(self.cursor.0, self.cursor.1, w, h) {
                            self.mouse_fly = false;
                            self.game.title_accept();
                        }
                    }
                    (ElementState::Pressed, Some((w, h))) => match self.game.button_at(self.cursor.0, self.cursor.1, w, h) {
                        Some(Button::Screen) => self.toggle_fullscreen(),
                        Some(Button::Music) if self.sound.is_none() => self.game.tell(t("Sin sonido", "No sound")),
                        Some(b) => {
                            if matches!(b, Button::Pilot | Button::Routine | Button::Land | Button::Lever(_)) {
                                self.mouse_fly = false;
                            }
                            self.game.press(b);
                        }
                        None => self.drag = Some(self.cursor),
                    },
                    _ => {
                        self.drag = None;
                        self.game.lever_hold = None;
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Middle, .. } if !self.game.in_title() => self.game.view = self.game.view.next(),
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                if self.game.in_title() && self.game.menu.is_none() {
                    if notches.abs() >= 1.0 {
                        self.game.title_move(-notches.signum() as i32);
                    }
                } else if self.game.menu.is_some() {
                    if notches.abs() >= 1.0 {
                        self.game.menu_move(-notches.signum() as i32);
                    }
                } else {
                    // Cada muesca cambia unos 16 km/h.
                    self.wheel = (self.wheel + notches * 0.15).clamp(-1.2, 1.2);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.moved = Instant::now();
                if let Some(st) = &self.state {
                    let (w, h) = (st.config.width as f32, st.config.height as f32);
                    if self.game.lever_hold.is_some() {
                        self.game.drag_lever(self.cursor.0, self.cursor.1, w, h);
                    } else if self.game.menu.is_some() {
                        self.game.menu_point(self.cursor.0, self.cursor.1, w, h);
                    } else {
                        self.game.title_point(self.cursor.0, self.cursor.1, w, h);
                    }
                }
                if self.game.looking {
                    if let Some((lx, ly)) = self.last_cursor {
                        self.game.head.0 = (self.game.head.0 + (position.x - lx) as f32 * 0.003).clamp(-2.6, 2.6);
                        self.game.head.1 = (self.game.head.1 - (position.y - ly) as f32 * 0.003).clamp(-1.2, 1.2);
                    }
                    self.last_cursor = Some((position.x, position.y));
                }
            }
            WindowEvent::Occluded(hidden) => log::debug!("ventana tapada: {hidden}"),
            WindowEvent::RedrawRequested => {
                self.redraw();
                if self.quit {
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
}

pub fn run(settings: Settings, start: Start, cloud_steps: u32) -> Result<()> {
    let event_loop = EventLoop::new()?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(
        event_loop.owned_display_handle(),
    )));
    let now = Instant::now();
    let mut game = Game::new(settings, &start);
    if let Some(name) = &start.goto {
        anyhow::ensure!(game.jump_to(name), "destino desconocido: {name}");
    }
    let sound = if start.audio {
        crate::audio::output::Output::start(start.song, start.music, start.volume).map_err(|e| log::warn!("sin sonido: {e:#}")).ok()
    } else {
        None
    };
    let mut app = App {
        instance,
        cloud_steps,
        frame: 0,
        state: None,
        quality: Quality { level: start.quality.unwrap_or(1).min(LEVELS.len() - 1), auto: start.quality.is_none(), frame: 1.0 / 40.0, since_change: 0.0, hold: 0.0, raised: false },
        game,
        sound,
        start,
        keys: HashSet::new(),
        pads: crate::pad::Pads::new(),
        focused: true,
        last_cursor: None,
        cursor: (0.0, 0.0),
        drag: None,
        mouse_fly: false,
        wheel: 0.0,
        moved: now,
        pointer: (CursorIcon::Default, true),
        maximized: false,
        start_time: now,
        last_frame: now,
        fps_frames: 0,
        fps_since: now,
        error: None,
        quit: false,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
