//! Modo interactivo: ventana, teclado y ratón para volar el trineo.

use std::{collections::HashSet, sync::Arc, time::Instant};

use anyhow::Result;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::{
    flight::Controls,
    game::Game,
    renderer::{FrameParams, Renderer},
    Gpu, Settings, Start,
};

struct State {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    renderer: Renderer,
}

struct App {
    instance: wgpu::Instance,
    settings: Settings,
    start: Start,
    cloud_steps: u32,
    frame: u32,
    state: Option<State>,
    game: Game,
    sound: Option<crate::audio::output::Output>,
    keys: HashSet<KeyCode>,
    last_cursor: Option<(f64, f64)>,
    start_time: Instant,
    last_frame: Instant,
    fps_frames: u32,
    fps_since: Instant,
    error: Option<anyhow::Error>,
}

impl App {
    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<State> {
        let attrs = Window::default_attributes()
            .with_title("Trineo nocturno")
            .with_inner_size(PhysicalSize::new(1600, 900));
        let window = Arc::new(event_loop.create_window(attrs)?);
        let surface = self.instance.create_surface(window.clone())?;
        let (adapter, gpu) = pollster::block_on(crate::request_gpu(&self.instance, Some(&surface)))?;
        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| anyhow::anyhow!("la superficie no es compatible con el adaptador"))?;
        // El pase final entrega color lineal: hace falta un formato sRGB.
        config.format = caps.formats.iter().copied().find(|f| f.has_srgb_suffix()).unwrap_or(caps.formats[0]);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let mut renderer = Renderer::new(&gpu.device, &gpu.queue, config.format, config.width, config.height, self.settings.lat, self.settings.lon)?;
        renderer.team.visible = self.start.show_team;
        Ok(State { window, surface, config, gpu, renderer })
    }

    fn axis(&self, pos: &[KeyCode], neg: &[KeyCode]) -> f32 {
        let any = |keys: &[KeyCode]| keys.iter().any(|k| self.keys.contains(k)) as i32 as f32;
        any(pos) - any(neg)
    }

    fn redraw(&mut self) {
        use KeyCode::*;
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        let controls = Controls {
            turn: self.axis(&[KeyD, ArrowRight], &[KeyA, ArrowLeft]),
            climb: self.axis(&[KeyS, ArrowDown], &[KeyW, ArrowUp]),
            throttle: self.axis(&[KeyR], &[KeyF]),
            boost: self.keys.contains(&ShiftLeft),
        };

        let flying = controls.turn != 0.0 || controls.climb != 0.0 || controls.throttle != 0.0;
        let controls = if self.game.menu.is_some() { Controls::default() } else { controls };
        if flying && self.game.menu.is_none() {
            // Tocar un mando le quita el trineo al piloto automático.
            self.game.auto = false;
        }
        let Some(st) = self.state.as_mut() else { return };
        let time = (now - self.start_time).as_secs_f32();
        let camera = self.game.step(&st.gpu.device, &st.gpu.queue, &mut st.renderer, &controls, dt, time, false);
        let sleigh = self.game.flight.pose;
        st.renderer.animate(&st.gpu.queue, &camera, &sleigh, dt, time, 1.0);
        if let Some(out) = &self.sound {
            if let Ok(mut s) = out.shared.lock() {
                s.scene = self.game.scene(&st.renderer);
            }
        }
        let (w, h) = st.renderer.size();
        let hud = self.game.hud(w, h, &st.renderer);
        st.renderer.set_hud(&st.gpu.queue, &hud);

        self.fps_frames += 1;
        let span = (now - self.fps_since).as_secs_f32();
        if span >= 1.0 {
            let fps = self.fps_frames as f32 / span;
            let (tiles, trees) = st.renderer.terrain.stats();
            st.window.set_title(&format!(
                "Trineo nocturno — {fps:.0} fps ({:.1} ms) · {:.0} km/h · {} regalos · {tiles} teselas · {trees} árboles · cargando {}",
                1000.0 / fps,
                sleigh.speed * 3.6,
                self.game.delivered(&st.renderer),
                st.renderer.terrain.loading()
            ));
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
        let sky = set.sky(time);
        self.frame = self.frame.wrapping_add(1);
        let frame = FrameParams {
            time,
            frame: self.frame,
            sky: &sky,
            exposure: set.exposure,
            cloud_cover: set.cloud_cover,
            cloud_steps: self.cloud_steps,
            wind: set.wind * time,
            moon_scale: set.moon_scale,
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
                if let Some(st) = self.state.as_mut() {
                    if size.width > 0 && size.height > 0 {
                        st.config.width = size.width;
                        st.config.height = size.height;
                        st.surface.configure(&st.gpu.device, &st.config);
                        st.renderer.resize(&st.gpu.device, size.width, size.height);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        let g = &mut self.game;
                        match (code, g.menu.is_some()) {
                            (KeyCode::Escape | KeyCode::KeyM | KeyCode::Tab, true) => g.menu = None,
                            (KeyCode::ArrowUp | KeyCode::KeyW, true) => g.menu_move(-1),
                            (KeyCode::ArrowDown | KeyCode::KeyS, true) => g.menu_move(1),
                            (KeyCode::ArrowLeft | KeyCode::KeyA, true) => g.menu_move(-12),
                            (KeyCode::ArrowRight | KeyCode::KeyD, true) => g.menu_move(12),
                            (KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space, true) => g.menu_accept(),
                            (KeyCode::Escape, false) => event_loop.exit(),
                            (KeyCode::KeyM | KeyCode::Tab, false) if !event.repeat => g.open_menu(),
                            (KeyCode::KeyV, false) if !event.repeat => g.view = g.view.next(),
                            (KeyCode::KeyP, false) if !event.repeat => g.auto = !g.auto,
                            (KeyCode::KeyN, false) if !event.repeat => g.next_routine(),
                            (KeyCode::KeyH, false) if !event.repeat => g.show_hud = !g.show_hud,
                            _ => {}
                        }
                        self.keys.insert(code);
                    } else {
                        self.keys.remove(&code);
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.game.looking = false;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } => {
                self.game.looking = state == ElementState::Pressed;
                self.last_cursor = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.game.looking {
                    if let Some((lx, ly)) = self.last_cursor {
                        self.game.head.0 = (self.game.head.0 + (position.x - lx) as f32 * 0.003).clamp(-2.6, 2.6);
                        self.game.head.1 = (self.game.head.1 - (position.y - ly) as f32 * 0.003).clamp(-1.2, 1.2);
                    }
                    self.last_cursor = Some((position.x, position.y));
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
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
    let mut game = Game::new(settings.clone(), &start);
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
        settings,
        cloud_steps,
        frame: 0,
        state: None,
        game,
        sound,
        start,
        keys: HashSet::new(),
        last_cursor: None,
        start_time: now,
        last_frame: now,
        fps_frames: 0,
        fps_since: now,
        error: None,
    };
    event_loop.run_app(&mut app)?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
