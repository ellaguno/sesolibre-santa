//! Modo interactivo: ventana, teclado y ratón para volar el trineo.

use std::{collections::HashSet, sync::Arc, time::Instant};

use anyhow::Result;
use glam::DVec3;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::{
    flight::{self, Controls, View},
    renderer::{FrameParams, Renderer},
    team::SleighPose,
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
    /// Falso hasta conocer la altura del terreno bajo el punto de partida.
    placed: bool,
    state: Option<State>,
    sleigh: SleighPose,
    view: View,
    /// Giro libre de la cabeza en el asiento (yaw, pitch).
    look: (f32, f32),
    keys: HashSet<KeyCode>,
    looking: bool,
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

        let Some(st) = self.state.as_mut() else { return };
        // Al arrancar, colocarse sobre el terreno en cuanto se conoce su altura.
        let ground = st.renderer.terrain.height_at(self.sleigh.pos.x, self.sleigh.pos.z);
        if let (false, Some(h)) = (self.placed, ground) {
            self.placed = true;
            if self.start.sleigh.is_none() {
                self.sleigh.pos.y = h as f64 + self.start.altitude;
            }
        }
        flight::update(&mut self.sleigh, &controls, dt, ground);
        // La cabeza vuelve sola al frente al soltar el ratón.
        if !self.looking {
            let back = (-3.0 * dt).exp();
            self.look = (self.look.0 * back, self.look.1 * back);
        }
        let camera = flight::camera(&self.sleigh, self.view, self.look, self.start.fov);
        let time = (now - self.start_time).as_secs_f32();
        st.renderer.update(&st.gpu.device, &st.gpu.queue, &camera);
        st.renderer.animate(&st.gpu.queue, &camera, &self.sleigh, dt, time, 1.0);

        self.fps_frames += 1;
        let span = (now - self.fps_since).as_secs_f32();
        if span >= 1.0 {
            let fps = self.fps_frames as f32 / span;
            let (tiles, trees) = st.renderer.terrain.stats();
            st.window.set_title(&format!(
                "Trineo nocturno — {fps:.0} fps ({:.1} ms) · {:.0} km/h · {} regalos · {tiles} teselas · {trees} árboles · cargando {}",
                1000.0 / fps,
                self.sleigh.speed * 3.6,
                st.renderer.town.life.delivered,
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
        let sky = self.settings.sky(time);
        self.frame = self.frame.wrapping_add(1);
        let frame = FrameParams {
            time,
            frame: self.frame,
            sky: &sky,
            exposure: self.settings.exposure,
            cloud_cover: self.settings.cloud_cover,
            cloud_steps: self.cloud_steps,
            wind: self.settings.wind * time,
            moon_scale: self.settings.moon_scale,
            cloud_layer: (self.settings.cloud_base, self.settings.cloud_base + 1400.0),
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
                        match code {
                            KeyCode::Escape => event_loop.exit(),
                            KeyCode::KeyV if !event.repeat => self.view = self.view.next(),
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
                self.looking = false;
            }
            WindowEvent::MouseInput { state, button: MouseButton::Right, .. } => {
                self.looking = state == ElementState::Pressed;
                self.last_cursor = None;
            }
            WindowEvent::CursorMoved { position, .. } => {
                if self.looking {
                    if let Some((lx, ly)) = self.last_cursor {
                        self.look.0 = (self.look.0 + (position.x - lx) as f32 * 0.003).clamp(-2.6, 2.6);
                        self.look.1 = (self.look.1 - (position.y - ly) as f32 * 0.003).clamp(-1.2, 1.2);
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
    let mut app = App {
        instance,
        settings,
        cloud_steps,
        frame: 0,
        placed: false,
        state: None,
        sleigh: start.sleigh.unwrap_or_else(|| flight::start(DVec3::new(0.0, 1500.0, 0.0), 1.22, 0.0)),
        view: start.view,
        start,
        look: (0.0, 0.0),
        keys: HashSet::new(),
        looking: false,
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
