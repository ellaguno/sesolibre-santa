//! Tablero del trineo: madera y latón, con una brújula grande, relojes de
//! aguja, engranes, contador de regalos, dos letreros y la palanca de la
//! velocidad. El metal es malla; carátulas, agujas y letras son calcas de un atlas pintado al arrancar.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use super::sdf::{self, Material, SkinVertex};
use crate::{font, lang::t, renderer::{self, TexSpec}};

/// Figuras planas de Santa, una por vista exterior.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Figure {
    Side,
    Front,
    Back,
}

/// Lo que muestran los instrumentos.
#[derive(Clone, Default)]
pub struct Dash {
    pub yaw: f32,
    pub kmh: f32,
    pub altitude: f32,
    /// Altura sobre el suelo, si se conoce.
    pub agl: Option<f32>,
    pub gifts: u32,
    /// Rumbo al destino del piloto automático.
    pub bearing: Option<f32>,
    pub place: String,
    pub mode: String,
    /// Posición de la palanca, de 0 (alto) a 1.
    pub lever: f32,
    pub auto: bool,
    pub music: bool,
    /// Santa en su asiento, según de qué lado se le mire.
    pub santa: Option<Figure>,
}

/// Lo que se puede oprimir con el ratón en el tablero.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    /// Letrero del lugar o brújula: lista de destinos.
    Destinations,
    /// Letrero de la derecha: siguiente rutina.
    Routine,
    Pilot,
    Music,
    /// Punto del velocímetro, en km/h.
    Speed(f32),
    /// Palanca de velocidad, de 0 (alto total: aterrizar) a 1.
    Lever(f32),
    View,
    Help,
    Screen,
    /// Posarse aquí mismo, o despegar.
    Land,
}

/// Punto del tablero donde lo corta un rayo, a la altura `w` sobre la madera.
fn hit(origin: Vec3, dir: Vec3, w: f32) -> Option<Vec2> {
    let (v, n) = axes();
    let down = dir.dot(n);
    if down >= -1e-4 {
        return None;
    }
    let origin = CENTER + (origin - BASE) / SCALE;
    let t = (CENTER + n * w - origin).dot(n) / down;
    let d = origin + dir * t - CENTER;
    Some(Vec2::new(d.x, d.dot(v)))
}

/// Lo que marcaría la palanca si se llevara hasta el rayo.
pub fn lever(origin: Vec3, dir: Vec3) -> Option<f32> {
    hit(origin, dir, KNOB.1).map(|p| ((p.y - LEVER.y) / THROW * 0.5 + 0.5).clamp(0.0, 1.0))
}

/// Botón bajo un rayo dado en el espacio del trineo.
pub fn pick(origin: Vec3, dir: Vec3) -> Option<Button> {
    let p = hit(origin, dir, 0.008)?;
    let inside = |c: Vec2, half: Vec2| ((p - c).abs() - half).max_element() <= 0.0;
    let k = hit(origin, dir, KNOB.1)?;
    if (k.x - KNOB.0).abs() < 0.040 && (k.y - LEVER.y).abs() < THROW + 0.035 || inside(LEVER, LEVER_HALF) {
        return lever(origin, dir).map(Button::Lever);
    }
    if let Some(k) = KEYS.iter().find(|k| inside(k.0, KEY_HALF + Vec2::splat(0.003))) {
        return Some(k.2);
    }
    let lamp = |c: Vec2| inside(c - Vec2::new(0.042, 0.0), Vec2::new(0.062, 0.019));
    if lamp(LAMPS[0]) {
        return Some(Button::Pilot);
    }
    if lamp(LAMPS[1]) {
        return Some(Button::Music);
    }
    if inside(SIGNS[0], SIGN_HALF) || (p - COMPASS.0).length() < COMPASS.1 {
        return Some(Button::Destinations);
    }
    if inside(SIGNS[1], SIGN_HALF) {
        return Some(Button::Routine);
    }
    let q = p - SPEED.0;
    if q.length() < SPEED.1 && q.length() > SPEED.1 * 0.2 {
        let f = (q.x.atan2(q.y).to_degrees() + 135.0) / 270.0;
        return (-0.05..1.05).contains(&f).then(|| Button::Speed(speed_at(f)));
    }
    None
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PanelVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    tint: [f32; 4],
    mat: [f32; 2],
}

pub const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4, 4 => Float32x2];
pub const MAX_VERTS: usize = 3072;

// ------------------------------------------------------------- geometría

const CENTER: Vec3 = Vec3::new(0.0, 1.10, -0.80);
/// Lugar y tamaño definitivos: algo más chico y a la izquierda, para la palanca.
const BASE: Vec3 = Vec3::new(-0.085, 1.075, -0.80);
const SCALE: f32 = 0.82;
const TILT: f32 = 0.50;
const HALF: Vec2 = Vec2::new(0.62, 0.18);
/// Luz de los propios relojes sobre el latón.
pub const GLOW: Vec3 = Vec3::new(0.0, 1.32, -0.48);

const COMPASS: (Vec2, f32) = (Vec2::new(0.0, 0.025), 0.170);
const SPEED: (Vec2, f32) = (Vec2::new(-0.300, 0.058), 0.084);
const ALTI: (Vec2, f32) = (Vec2::new(0.300, 0.058), 0.084);
const GROUND: (Vec2, f32) = (Vec2::new(-0.503, 0.066), 0.070);
const GIFTS: Vec2 = Vec2::new(0.503, 0.018);
const GIFT_HALF: Vec2 = Vec2::new(0.072, 0.024);
const SIGNS: [Vec2; 2] = [Vec2::new(-0.400, -0.100), Vec2::new(0.400, -0.100)];
const SIGN_HALF: Vec2 = Vec2::new(0.190, 0.025);
const LAMPS: [Vec2; 2] = [Vec2::new(-0.385, -0.054), Vec2::new(0.405, -0.054)];
/// Engranes: centro, radio, dientes y sentido.
const GEARS: [(Vec2, f32, f32, f32); 3] =
    [(Vec2::new(0.452, 0.112), 0.044, 16.0, 1.0), (Vec2::new(0.519, 0.130), 0.030, 10.0, -1.0), (Vec2::new(0.566, 0.094), 0.034, 12.0, 1.0)];

/// Placa de la palanca, con su ranura.
const LEVER: Vec2 = Vec2::new(0.742, 0.0);
const LEVER_HALF: Vec2 = Vec2::new(0.066, 0.192);
/// Recorrido hacia cada lado desde el centro.
const THROW: f32 = 0.140;
/// Posición u de la ranura y altura de la perilla sobre la placa.
const KNOB: (f32, f32) = (LEVER.x + 0.022, 0.052);

fn axes() -> (Vec3, Vec3) {
    let (s, c) = TILT.sin_cos();
    (Vec3::new(0.0, c, -s), Vec3::new(0.0, s, c))
}

/// Punto del tablero (u derecha, v arriba, w hacia el pasajero).
fn at(p: Vec2, w: f32) -> Vec3 {
    let (v, n) = axes();
    CENTER + Vec3::X * p.x + v * p.y + n * w
}

/// De las medidas del tablero a su sitio en el trineo.
fn place(p: Vec3) -> Vec3 {
    BASE + (p - CENTER) * SCALE
}

/// Pieza torneada alrededor de la normal del tablero; perfil de (radio, altura).
fn lathe(verts: &mut Vec<SkinVertex>, idx: &mut Vec<u32>, c: Vec2, profile: &[(f32, f32)], sides: u32, m: &Material) {
    let (v, n) = axes();
    for w in profile.windows(2) {
        let base = verts.len() as u32;
        let d = Vec2::new(w[1].0 - w[0].0, w[1].1 - w[0].1).normalize_or_zero();
        for k in 0..=sides {
            let (s, co) = (k as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            let out = Vec3::X * co + v * s;
            let normal = (out * -d.y + n * d.x) * if d.x < 0.0 || (d.x == 0.0 && d.y > 0.0) { -1.0 } else { 1.0 };
            for p in w {
                verts.push(sdf::vertex(at(c, p.1) + out * p.0, normal, [0; 4], [255, 0, 0, 0], m));
            }
        }
        for k in 0..sides {
            let i = base + k * 2;
            idx.extend([i, i + 1, i + 2, i + 2, i + 1, i + 3]);
        }
    }
}

fn slab(verts: &mut Vec<SkinVertex>, idx: &mut Vec<u32>, c: Vec2, half: Vec2, w0: f32, w1: f32, m: &Material) {
    let (v, n) = axes();
    let corner = |sx: f32, sy: f32, w: f32| at(c + Vec2::new(half.x * sx, half.y * sy), w);
    let faces = [
        (n, [corner(-1., -1., w1), corner(1., -1., w1), corner(1., 1., w1), corner(-1., 1., w1)]),
        (-n, [corner(1., -1., w0), corner(-1., -1., w0), corner(-1., 1., w0), corner(1., 1., w0)]),
        (v, [corner(-1., 1., w1), corner(1., 1., w1), corner(1., 1., w0), corner(-1., 1., w0)]),
        (-v, [corner(-1., -1., w0), corner(1., -1., w0), corner(1., -1., w1), corner(-1., -1., w1)]),
        (Vec3::X, [corner(1., -1., w1), corner(1., -1., w0), corner(1., 1., w0), corner(1., 1., w1)]),
        (-Vec3::X, [corner(-1., -1., w0), corner(-1., -1., w1), corner(-1., 1., w1), corner(-1., 1., w0)]),
    ];
    for (normal, q) in faces {
        let i = verts.len() as u32;
        verts.extend(q.map(|p| sdf::vertex(p, normal, [0; 4], [255, 0, 0, 0], m)));
        idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
}

/// Partes de madera y metal.
pub fn build() -> (Vec<SkinVertex>, Vec<u32>) {
    let mat = |r, g, b, gloss| Material { color: Vec3::new(r, g, b), gloss, emissive: 0.0, fur: 0.0 };
    let wood = mat(0.09, 0.035, 0.014, 0.35);
    let brass = mat(0.62, 0.40, 0.11, 1.0);
    let copper = mat(0.55, 0.20, 0.09, 0.9);
    let dark = mat(0.02, 0.016, 0.012, 0.3);
    let (mut vs, mut ix) = (Vec::new(), Vec::new());

    slab(&mut vs, &mut ix, Vec2::ZERO, HALF, -0.035, 0.0, &wood);
    let pipe = |vs: &mut Vec<SkinVertex>, ix: &mut Vec<u32>, path: &[Vec3], r: f32, closed: bool, m: &Material| {
        sdf::tube(vs, ix, path, &vec![r; path.len()], 10, closed, 0, m);
    };
    // Marco de latón con las esquinas redondeadas.
    let mut frame = Vec::new();
    let rc = 0.03;
    for (k, (sx, sy)) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
        let c = Vec2::new((HALF.x - rc) * sx, (HALF.y - rc) * sy);
        for j in 0..=6 {
            let a = (k as f32 + j as f32 / 6.0) * std::f32::consts::FRAC_PI_2;
            frame.push(at(c + Vec2::new(a.cos(), a.sin()) * rc, 0.002));
        }
    }
    pipe(&mut vs, &mut ix, &frame, 0.010, true, &brass);

    // Biseles de los relojes; la brújula lleva uno doble y una caja detrás.
    for (c, r) in [SPEED, ALTI, GROUND] {
        lathe(&mut vs, &mut ix, c, &[(r, 0.004), (r + 0.003, 0.015), (r + 0.010, 0.019), (r + 0.017, 0.013), (r + 0.019, 0.0)], 56, &brass);
        lathe(&mut vs, &mut ix, c, &[(0.0, 0.003), (r + 0.001, 0.003)], 56, &dark);
    }
    let (c, r) = COMPASS;
    lathe(&mut vs, &mut ix, c, &[(r, 0.006), (r + 0.004, 0.026), (r + 0.012, 0.031), (r + 0.020, 0.024), (r + 0.021, 0.014), (r + 0.030, 0.011), (r + 0.033, 0.0), (r + 0.033, -0.030)], 96, &brass);
    lathe(&mut vs, &mut ix, c, &[(0.0, 0.005), (r + 0.001, 0.005)], 96, &dark);
    lathe(&mut vs, &mut ix, c, &[(r + 0.033, -0.030), (0.0, -0.045)], 96, &copper);
    // Tornillos alrededor de la brújula y remaches en el marco.
    let rivet = |vs: &mut Vec<SkinVertex>, ix: &mut Vec<u32>, c: Vec2, w: f32, r: f32| {
        lathe(vs, ix, c, &[(0.0, w + r * 0.7), (r * 0.6, w + r * 0.55), (r, w)], 10, &brass);
    };
    for k in 0..12 {
        let a = (k as f32 + 0.5) / 12.0 * std::f32::consts::TAU;
        rivet(&mut vs, &mut ix, c + Vec2::new(a.cos(), a.sin()) * (r + 0.026), 0.012, 0.0042);
    }
    for sx in [-1.0f32, 1.0] {
        for p in [Vec2::new(0.590, 0.150), Vec2::new(0.590, -0.150), Vec2::new(0.222, 0.155), Vec2::new(0.590, -0.020)] {
            rivet(&mut vs, &mut ix, Vec2::new(p.x * sx, p.y), 0.0, 0.007);
        }
    }
    // Letreros de foquitos y contador: caja oscura con marco.
    for (c, h) in [(SIGNS[0], SIGN_HALF), (SIGNS[1], SIGN_HALF), (GIFTS, GIFT_HALF)] {
        slab(&mut vs, &mut ix, c, h, 0.0, 0.004, &dark);
        let ring = [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| at(c + Vec2::new(h.x * x, h.y * y), 0.005));
        for k in 0..4 {
            pipe(&mut vs, &mut ix, &[ring[k], ring[(k + 1) % 4]], 0.0055, false, &brass);
        }
        for p in ring {
            let d = p - CENTER;
            rivet(&mut vs, &mut ix, Vec2::new(d.x, d.dot(axes().0)), 0.006, 0.0075);
        }
    }
    for (c, r, ..) in GEARS {
        lathe(&mut vs, &mut ix, c, &[(0.0, 0.012), (r * 0.12, 0.011), (r * 0.16, 0.006)], 12, &copper);
    }
    for c in LAMPS {
        lathe(&mut vs, &mut ix, c, &[(0.010, 0.002), (0.012, 0.008), (0.015, 0.006), (0.016, 0.0)], 24, &brass);
    }
    // Placa de la palanca.
    slab(&mut vs, &mut ix, LEVER, LEVER_HALF, -0.030, 0.001, &wood);
    let ring = [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| at(LEVER + LEVER_HALF * Vec2::new(x, y), 0.002));
    for k in 0..4 {
        pipe(&mut vs, &mut ix, &[ring[k], ring[(k + 1) % 4]], 0.008, false, &brass);
        let d = ring[k] - CENTER;
        rivet(&mut vs, &mut ix, Vec2::new(d.x, d.dot(axes().0)), 0.004, 0.011);
    }
    pipe(&mut vs, &mut ix, &[at(Vec2::new(0.60, -0.10), -0.02), at(LEVER - Vec2::new(0.0, 0.10), -0.02)], 0.012, false, &copper);
    pipe(&mut vs, &mut ix, &[at(Vec2::new(0.60, 0.10), -0.02), at(LEVER + Vec2::new(0.0, 0.10), -0.02)], 0.012, false, &copper);
    // Tubería de cobre por arriba, con uniones, y los soportes a la caja.
    for sx in [-1.0f32, 1.0] {
        let p = |u: f32, v: f32, w: f32| at(Vec2::new(u * sx, v), w);
        pipe(&mut vs, &mut ix, &[p(0.20, 0.196, -0.012), p(0.50, 0.196, -0.012), p(0.585, 0.196, -0.012), p(0.625, 0.180, -0.012), p(0.645, 0.140, -0.012), p(0.645, -0.12, -0.012), p(0.640, -0.20, -0.03)], 0.011, false, &copper);
        for u in [0.30, 0.48] {
            pipe(&mut vs, &mut ix, &[p(u, 0.196, -0.012), p(u + 0.022, 0.196, -0.012)], 0.0155, false, &brass);
        }
        pipe(&mut vs, &mut ix, &[p(0.645, 0.02, -0.012), p(0.645, -0.01, -0.012)], 0.0155, false, &brass);
        pipe(&mut vs, &mut ix, &[p(0.46, -0.16, -0.03), Vec3::new(0.46 * sx, 0.62, -0.84)], 0.016, false, &brass);
    }
    for v in &mut vs {
        v.pos = place(Vec3::from_array(v.pos)).to_array();
    }
    for sx in [-1.0f32, 1.0] {
        // Argollas por donde pasan las riendas.
        let (v, _) = axes();
        let c = super::sleigh::REINS[if sx > 0.0 { 0 } else { 1 }];
        let ring: Vec<Vec3> = (0..20).map(|k| (k as f32 / 20.0 * std::f32::consts::TAU).sin_cos()).map(|(s, co)| c + (Vec3::X * co + v * s) * 0.017).collect();
        pipe(&mut vs, &mut ix, &ring, 0.0045, true, &brass);
    }
    (vs, ix)
}

/// La palanca en su posición, en el espacio del trineo: triángulos sueltos.
pub fn lever_mesh(f: f32) -> Vec<SkinVertex> {
    let mat = |r, g, b, gloss, emissive| Material { color: Vec3::new(r, g, b), gloss, emissive, fur: 0.0 };
    let (brass, red) = (mat(0.62, 0.40, 0.11, 1.0, 0.02), mat(0.50, 0.02, 0.012, 1.0, 0.10));
    let y = (f.clamp(0.0, 1.0) * 2.0 - 1.0) * THROW;
    let tip = at(Vec2::new(KNOB.0, LEVER.y + y), KNOB.1);
    let foot = at(Vec2::new(KNOB.0, LEVER.y + y * 0.8), -0.010);
    let d = (tip - foot).normalize();
    let (mut vs, mut ix) = (Vec::new(), Vec::new());
    sdf::tube(&mut vs, &mut ix, &[foot, foot.lerp(tip, 0.45), tip], &[0.0105, 0.0085, 0.0075], 10, false, 0, &brass);
    sdf::tube(&mut vs, &mut ix, &[tip - d * 0.030, tip - d * 0.026, tip - d * 0.018], &[0.006, 0.013, 0.011], 12, false, 0, &brass);
    let turn = |k: usize| (k as f32 / 8.0 * std::f32::consts::PI).sin_cos();
    let path: Vec<Vec3> = (0..=8).map(|k| tip - d * turn(k).1 * 0.025).collect();
    let radii: Vec<f32> = (0..=8).map(|k| (turn(k).0 * 0.027).max(0.0002)).collect();
    sdf::tube(&mut vs, &mut ix, &path, &radii, 16, false, 0, &red);
    ix.into_iter().map(|i| SkinVertex { pos: place(Vec3::from_array(vs[i as usize].pos)).to_array(), ..vs[i as usize] }).collect()
}

// ----------------------------------------------------------------- atlas

const AW: usize = 2048;
const AH: usize = 2048;
/// Celdas: x, y, ancho, alto.
type Cell = [f32; 4];
const CARD: Cell = [0.0, 0.0, 768.0, 768.0];
const F_SPEED: Cell = [768.0, 0.0, 400.0, 400.0];
const F_ALTI: Cell = [1168.0, 0.0, 400.0, 400.0];
const F_GROUND: Cell = [1568.0, 0.0, 400.0, 400.0];
const BOARD: Cell = [768.0, 408.0, 1200.0, 348.0];
const GEAR_CELLS: [Cell; 3] = [[0.0, 776.0, 300.0, 300.0], [308.0, 776.0, 300.0, 300.0], [616.0, 776.0, 300.0, 300.0]];
const NEEDLE: Cell = [924.0, 776.0, 64.0, 300.0];
const BUG: Cell = [996.0, 776.0, 96.0, 96.0];
const JEWEL: Cell = [1100.0, 776.0, 128.0, 128.0];
const PLATE: Cell = [1236.0, 776.0, 640.0, 64.0];
/// Botones de latón: centro, medio tamaño y rótulo.
const KEY_HALF: Vec2 = Vec2::new(0.051, 0.0125);
const KEYS: [(Vec2, [&str; 2], Button); 4] = [
    (Vec2::new(-0.537, -0.149), ["Ayuda", "Help"], Button::Help),
    (Vec2::new(-0.424, -0.149), ["Vista", "View"], Button::View),
    (Vec2::new(-0.311, -0.149), ["Pantalla", "Screen"], Button::Screen),
    (Vec2::new(-0.198, -0.149), ["Aterrizar", "Land"], Button::Land),
];
const KEY_CELLS: [Cell; 4] = [[1236.0, 848.0, 288.0, 64.0], [1532.0, 848.0, 288.0, 64.0], [1236.0, 920.0, 288.0, 64.0], [1532.0, 920.0, 288.0, 64.0]];
const SANTA: Cell = [0.0, 1504.0, 358.0, 512.0];
const SANTA_FRONT: Cell = [366.0, 1504.0, 278.0, 512.0];
const SANTA_BACK: Cell = [652.0, 1504.0, 278.0, 512.0];
const PLAIN: Cell = [1900.0, 776.0, 32.0, 32.0];
const MARK: Cell = [996.0, 880.0, 96.0, 96.0];
/// Las letras sueltas: el atlas de la tipografía, entero, en esta franja.
const INK_Y: f32 = 1092.0;
const LEVER_CELL: Cell = [960.0, 1504.0, 176.0, 512.0];

struct Canvas {
    px: Vec<[f32; 4]>,
}

const INK: [f32; 3] = [0.030, 0.017, 0.010];
const RED: [f32; 3] = [0.42, 0.025, 0.015];

impl Canvas {
    /// Pinta sobre una celda. La función recibe coordenadas desde el centro
    /// (y hacia arriba, en píxeles) y da distancia con signo y color.
    fn paint(&mut self, cell: Cell, f: impl Fn(Vec2) -> (f32, [f32; 3])) {
        let (x0, y0, w, h) = (cell[0] as usize, cell[1] as usize, cell[2] as usize, cell[3] as usize);
        for y in 0..h {
            for x in 0..w {
                let (d, c) = f(Vec2::new(x as f32 + 0.5 - w as f32 * 0.5, h as f32 * 0.5 - y as f32 - 0.5));
                let a = (0.5 - d).clamp(0.0, 1.0);
                if a > 0.0 {
                    let p = &mut self.px[(y0 + y) * AW + x0 + x];
                    for k in 0..3 {
                        p[k] = p[k] * (1.0 - a) + c[k] * a;
                    }
                    p[3] = p[3] * (1.0 - a) + a;
                }
            }
        }
    }

    /// Igual, pero solo recorre el entorno de una forma pequeña.
    fn small(&mut self, cell: Cell, c: Vec2, r: f32, color: [f32; 3], f: impl Fn(Vec2) -> f32) {
        let mid = Vec2::new(cell[0] + cell[2] * 0.5, cell[1] + cell[3] * 0.5);
        let r = r.ceil() + 2.0;
        let x0 = (mid.x + c.x - r).floor().max(cell[0]);
        let y0 = (mid.y - c.y - r).floor().max(cell[1]);
        let x1 = (mid.x + c.x + r).ceil().min(cell[0] + cell[2]);
        let y1 = (mid.y - c.y + r).ceil().min(cell[1] + cell[3]);
        let sub = [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)];
        let shift = Vec2::new(x0 + sub[2] * 0.5 - mid.x, mid.y - y0 - sub[3] * 0.5);
        self.paint(sub, |p| (f(p + shift), color));
    }

    fn seg(&mut self, cell: Cell, a: Vec2, b: Vec2, r: f32, color: [f32; 3]) {
        self.small(cell, (a + b) * 0.5, (b - a).length() * 0.5 + r, color, |p| {
            let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
            (p - a - (b - a) * t).length() - r
        });
    }

    fn triangle(&mut self, cell: Cell, t: [Vec2; 3], color: [f32; 3]) {
        let c = (t[0] + t[1] + t[2]) / 3.0;
        let r = t.iter().map(|p| (*p - c).length()).fold(0.0, f32::max);
        let turn = (t[1] - t[0]).perp_dot(t[2] - t[0]).signum();
        self.small(cell, c, r, color, |p| (0..3).map(|k| -(t[(k + 1) % 3] - t[k]).normalize().perp_dot(p - t[k]) * turn).fold(f32::MIN, f32::max));
    }

    /// Texto centrado en `c` con mayúsculas de alto `size`, girado `angle` (horario).
    fn text(&mut self, cell: Cell, c: Vec2, size: f32, angle: f32, color: [f32; 3], text: &str) {
        let (w, h, cover) = font::get().stamp(text, size / font::CAP);
        let (sn, cs) = angle.sin_cos();
        let at = |x: isize, y: isize| if x < 0 || y < 0 || x >= w as isize || y >= h as isize { 0.0 } else { cover[y as usize * w + x as usize] };
        self.small(cell, c, (w as f32).hypot(h as f32) * 0.5, color, |p| {
            let p = p - c;
            let q = Vec2::new(p.x * cs - p.y * sn + w as f32 * 0.5 - 0.5, h as f32 * 0.5 - 0.5 - (p.x * sn + p.y * cs));
            let (i, f) = (q.floor(), q - q.floor());
            let (x, y) = (i.x as isize, i.y as isize);
            let a = (at(x, y) * (1.0 - f.x) + at(x + 1, y) * f.x) * (1.0 - f.y) + (at(x, y + 1) * (1.0 - f.x) + at(x + 1, y + 1) * f.x) * f.y;
            0.5 - a
        });
    }
}

fn dir(a: f32) -> Vec2 {
    Vec2::new(a.sin(), a.cos())
}

/// Ruido de valor suave para manchas y vetas.
fn grain(p: Vec2) -> f32 {
    let h = |x: f32, y: f32| ((x * 127.1 + y * 311.7).sin() * 43_758.547).rem_euclid(1.0);
    let (i, f) = (p.floor(), p - p.floor());
    let f = f * f * (3.0 - 2.0 * f);
    let a = h(i.x, i.y) * (1.0 - f.x) + h(i.x + 1.0, i.y) * f.x;
    let b = h(i.x, i.y + 1.0) * (1.0 - f.x) + h(i.x + 1.0, i.y + 1.0) * f.x;
    a * (1.0 - f.y) + b * f.y
}

/// Pergamino envejecido, más tostado hacia el borde.
fn parchment(cv: &mut Canvas, cell: Cell, r: f32) {
    cv.paint(cell, |p| {
        let t = p.length() / r;
        let stain = 0.82 + 0.18 * grain(p / (r * 0.16)) + 0.06 * grain(p / (r * 0.03));
        let k = stain * (1.0 - 0.42 * t.powi(5));
        (p.length() - r, [0.74 * k, 0.60 * k * (1.0 - 0.06 * t), 0.37 * k * (1.0 - 0.18 * t)])
    });
}

/// Ángulo de la aguja para una fracción del recorrido.
fn sweep(f: f32) -> f32 {
    (f.clamp(0.0, 1.0) * 270.0 - 135.0).to_radians()
}

/// Marcas del reloj de altura sobre el suelo, a intervalos iguales.
const AGL_MARKS: [f32; 7] = [0.0, 10.0, 30.0, 100.0, 300.0, 1000.0, 3000.0];
/// Marcas del velocímetro (km/h): cada tramo corre más que el anterior.
const SPEED_MARKS: [f32; 8] = [0.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 5000.0, 20_000.0];

pub fn speed_fraction(v: f32) -> f32 {
    for k in 0..7 {
        let (a, b) = (SPEED_MARKS[k], SPEED_MARKS[k + 1]);
        if v < b {
            return (k as f32 + ((v.max(0.0) - a) / (b - a)).clamp(0.0, 1.0)) / 7.0;
        }
    }
    1.0
}

pub fn speed_at(f: f32) -> f32 {
    let x = f.clamp(0.0, 1.0) * 7.0;
    let k = (x as usize).min(6);
    SPEED_MARKS[k] + (SPEED_MARKS[k + 1] - SPEED_MARKS[k]) * (x - k as f32)
}

fn agl_fraction(v: f32) -> f32 {
    for k in 0..6 {
        let (a, b) = (AGL_MARKS[k], AGL_MARKS[k + 1]);
        if v < b {
            return (k as f32 + ((v.max(0.0) - a) / (b - a)).clamp(0.0, 1.0)) / 6.0;
        }
    }
    1.0
}

fn bake() -> Vec<[f32; 4]> {
    let mut cv = Canvas { px: vec![[0.0; 4]; AW * AH] };

    // Rosa de los vientos.
    let r = 374.0;
    parchment(&mut cv, CARD, r);
    for (rr, t) in [(0.985, 2.5), (0.885, 1.2), (0.60, 1.2)] {
        cv.paint(CARD, |p| ((p.length() - r * rr).abs() - t, INK));
    }
    for k in 0..72 {
        let d = dir((k as f32 * 5.0).to_radians());
        let (a, t) = if k % 6 == 0 { (0.885, 3.4) } else if k % 2 == 0 { (0.92, 2.0) } else { (0.945, 1.3) };
        cv.seg(CARD, d * r * a, d * r * 0.98, t, INK);
    }
    for k in 0..12 {
        if k % 3 != 0 {
            let a = (k as f32 * 30.0).to_radians();
            cv.text(CARD, dir(a) * r * 0.80, r * 0.085, a, INK, &format!("{}", k * 30));
        }
    }
    let gold = [0.42, 0.22, 0.04];
    for (off, len, wide, a, b) in [(22.5, 0.40, 0.05, [0.35, 0.24, 0.12], INK), (45.0, 0.50, 0.085, gold, INK), (0.0, 0.60, 0.115, [0.62, 0.47, 0.26], INK)] {
        let n = if off == 22.5 { 8 } else { 4 };
        for k in 0..n {
            let ang = (off + k as f32 * 360.0 / n as f32).to_radians();
            let (d, s) = (dir(ang), dir(ang + std::f32::consts::FRAC_PI_2));
            let north = off == 0.0 && k == 0;
            let side = d * r * wide;
            cv.triangle(CARD, [d * r * len, side + s * r * wide, Vec2::ZERO], if north { [0.60, 0.07, 0.04] } else { a });
            cv.triangle(CARD, [d * r * len, side - s * r * wide, Vec2::ZERO], if north { [0.28, 0.012, 0.01] } else { b });
        }
    }
    cv.paint(CARD, |p| (p.length() - r * 0.075, gold));
    cv.paint(CARD, |p| (p.length() - r * 0.045, INK));
    for (k, t) in ["N", "E", "S", t("O", "W")].iter().enumerate() {
        let a = k as f32 * std::f32::consts::FRAC_PI_2;
        cv.text(CARD, dir(a) * r * 0.745, r * 0.185, a, if k == 0 { RED } else { INK }, t);
    }

    // Relojes.
    let r = 192.0;
    for (cell, title, unit) in [(F_SPEED, t("Velocidad", "Speed"), "km/h"), (F_ALTI, t("Altitud", "Altitude"), "x100 m"), (F_GROUND, t("Suelo", "Ground"), t("Metros", "Meters"))] {
        parchment(&mut cv, cell, r);
        cv.paint(cell, |p| ((p.length() - r * 0.965).abs() - 1.6, INK));
        let tick = |cv: &mut Canvas, a: f32, long: bool, c| cv.seg(cell, dir(a) * r * if long { 0.82 } else { 0.88 }, dir(a) * r * 0.95, if long { 3.0 } else { 1.4 }, c);
        if cell == F_ALTI {
            for k in 0..50 {
                tick(&mut cv, k as f32 / 50.0 * std::f32::consts::TAU, k % 5 == 0, INK);
            }
            for k in 0..10 {
                cv.text(cell, dir(k as f32 / 10.0 * std::f32::consts::TAU) * r * 0.68, r * 0.20, 0.0, INK, &k.to_string());
            }
        } else if cell == F_SPEED {
            for k in 0..=35 {
                let f = k as f32 / 35.0;
                tick(&mut cv, sweep(f), k % 5 == 0, if k >= 30 { RED } else { INK });
                if k % 5 == 0 {
                    cv.text(cell, dir(sweep(f)) * r * 0.67, r * 0.125, 0.0, if k >= 30 { RED } else { INK }, &{
                        let m = SPEED_MARKS[k / 5];
                        if m >= 1000.0 { format!("{}k", m / 1000.0) } else { format!("{m}") }
                    });
                }
            }
        } else {
            for k in 0..=24 {
                tick(&mut cv, sweep(k as f32 / 24.0), k % 4 == 0, if k <= 4 { RED } else { INK });
                if k % 4 == 0 {
                    let m = AGL_MARKS[k / 4];
                    let label = if m >= 1000.0 { format!("{}k", m / 1000.0) } else { format!("{m}") };
                    cv.text(cell, dir(sweep(k as f32 / 24.0)) * r * 0.64, r * 0.18, 0.0, if k <= 4 { RED } else { INK }, &label);
                }
            }
        }
        // En el altímetro el 5 ocupa la parte baja: el rótulo va más adentro.
        let (ty, uy) = if cell == F_ALTI { (0.38, -0.38) } else { (-0.56, -0.78) };
        cv.text(cell, Vec2::new(0.0, ty * r), r * 0.108, 0.0, INK, title);
        cv.text(cell, Vec2::new(0.0, uy * r), r * 0.115, 0.0, INK, unit);
    }

    // Madera de nogal barnizada.
    cv.paint(BOARD, |p| {
        let wave = p.y + 14.0 * grain(Vec2::new(p.x / 190.0, p.y / 60.0)) + 5.0 * grain(p / 37.0);
        let ring = (wave * 0.21).sin() * 0.5 + 0.5;
        let fine = grain(Vec2::new(p.x / 60.0, p.y * 0.9));
        let k = 0.6 + 1.1 * ring * ring + 0.5 * fine;
        (-1.0, [0.150 * k, 0.056 * k, 0.020 * k])
    });

    // Engranes.
    for (cell, g) in GEAR_CELLS.into_iter().zip(GEARS) {
        let (r, teeth) = (138.0, g.2);
        let tint = if g.3 > 0.0 { [0.60, 0.38, 0.10] } else { [0.52, 0.19, 0.08] };
        cv.paint(cell, |p| {
            let (a, d) = (p.x.atan2(p.y), p.length());
            let wave = ((a * teeth).cos() * 3.0).clamp(-1.0, 1.0);
            let rim = d - (r - 13.0 + 11.0 * wave);
            let spoke = (a * 5.0 * 0.5).sin().abs() * d * 0.62 - 10.0;
            let hollow = (d - r * 0.66).max(r * 0.30 - d).max(-spoke);
            let dd = rim.max(-hollow);
            let edge = if dd > -5.0 { 1.35 } else { 0.8 + 0.2 * grain(Vec2::new(d / 3.0, a * 4.0)) };
            (dd, tint.map(|c: f32| c * edge))
        });
    }

    // Aguja (blanca, se tiñe), puntero de destino, marca fija y joya.
    let white = [1.0; 3];
    cv.triangle(NEEDLE, [Vec2::new(0.0, 146.0), Vec2::new(9.0, -20.0), Vec2::new(-9.0, -20.0)], white);
    cv.seg(NEEDLE, Vec2::new(0.0, 0.0), Vec2::new(0.0, -62.0), 4.5, white);
    cv.small(NEEDLE, Vec2::new(0.0, -74.0), 16.0, white, |p| ((p - Vec2::new(0.0, -74.0)).length() - 12.0).abs() - 4.0);
    cv.small(NEEDLE, Vec2::ZERO, 18.0, white, |p| p.length() - 16.0);
    cv.triangle(BUG, [Vec2::new(0.0, 42.0), Vec2::new(34.0, -34.0), Vec2::new(0.0, -14.0)], white);
    cv.triangle(BUG, [Vec2::new(0.0, 42.0), Vec2::new(0.0, -14.0), Vec2::new(-34.0, -34.0)], white);
    cv.triangle(MARK, [Vec2::new(0.0, -44.0), Vec2::new(22.0, 40.0), Vec2::new(-22.0, 40.0)], white);
    cv.paint(JEWEL, |p| {
        let t = p.length() / 60.0;
        let shine = (1.0 - (p - Vec2::new(-18.0, 20.0)).length() / 22.0).max(0.0);
        (p.length() - 60.0, [0.35 + 0.65 * (1.0 - t * t) + shine; 3])
    });
    cv.paint(PLATE, |p| {
        let edge = p.x.abs().max(p.y.abs() + 288.0) - 316.0;
        let k = if edge > -3.0 { 0.6 } else { 0.85 + 0.15 * grain(Vec2::new(p.x / 40.0, p.y)) };
        (edge, [0.58 * k, 0.38 * k, 0.12 * k])
    });
    cv.text(PLATE, Vec2::ZERO, 24.0, 0.0, INK, t("Mapa © OpenStreetMap", "Map © OpenStreetMap"));
    for ((_, text, _), cell) in KEYS.iter().zip(KEY_CELLS) {
        let text = t(text[0], text[1]);
        cv.paint(cell, |p| {
            let edge = (p.x.abs() - 124.0).max(0.0).hypot((p.y.abs() - 12.0).max(0.0)) - 18.0;
            let k = if edge > -4.0 { 0.75 + 0.55 * (p.y / 30.0) } else { 0.95 + 0.12 * grain(Vec2::new(p.x / 40.0, p.y)) };
            (edge, [0.62 * k, 0.41 * k, 0.13 * k])
        });
        cv.text(cell, Vec2::ZERO, if text.len() > 8 { 27.0 } else { 30.0 }, 0.0, INK, text);
    }
    let figures = [
        (SANTA, &include_bytes!("../../assets/santa_lado.png")[..]),
        (SANTA_FRONT, &include_bytes!("../../assets/santa_frente.png")[..]),
        (SANTA_BACK, &include_bytes!("../../assets/santa_atras.png")[..]),
    ];
    if let Err(e) = figures.into_iter().try_for_each(|(cell, png)| santa(&mut cv, cell, png)) {
        log::warn!("sin figura de Santa: {e}");
    }
    cv.paint(PLAIN, |_| (-1.0, white));

    // Placa de la palanca: marcas, rótulos y la ranura.
    let half = LEVER_CELL[3] * 0.5 / LEVER_HALF.y;
    let slot = (KNOB.0 - LEVER.x) * half;
    cv.paint(LEVER_CELL, |p| {
        let k = 0.80 + 0.20 * grain(p / 30.0) - 0.25 * (p.y / 256.0).powi(4);
        ((p.x.abs() - 84.0).max(p.y.abs() - 252.0), [0.74 * k, 0.60 * k, 0.37 * k])
    });
    let reach = THROW * half;
    cv.seg(LEVER_CELL, Vec2::new(slot, -reach - 4.0), Vec2::new(slot, reach + 4.0), 15.0, [0.30, 0.19, 0.05]);
    cv.seg(LEVER_CELL, Vec2::new(slot, -reach - 4.0), Vec2::new(slot, reach + 4.0), 11.0, [0.004; 3]);
    for (k, m) in SPEED_MARKS.into_iter().enumerate() {
        let y = (k as f32 / 7.0 * 2.0 - 1.0) * reach;
        let ink = if k == 0 { RED } else { INK };
        cv.seg(LEVER_CELL, Vec2::new(slot - 32.0, y), Vec2::new(slot - 20.0, y), 2.2, ink);
        let label = if k == 0 { t("Alto", "Stop").to_string() } else if m >= 1000.0 { format!("{}k", m / 1000.0) } else { format!("{m}") };
        cv.text(LEVER_CELL, Vec2::new(if k == 0 { -44.0 } else { -40.0 }, y), 21.0, 0.0, ink, &label);
    }
    cv.text(LEVER_CELL, Vec2::new(0.0, reach + 42.0), 20.0, 0.0, INK, "km/h");
    cv.text(LEVER_CELL, Vec2::new(-4.0, -reach - 40.0), 17.0, 0.0, RED, t("y a tierra", "and land"));

    // Letras sueltas para letreros y rótulos.
    for (p, c) in cv.px[INK_Y as usize * AW..].iter_mut().zip(&font::get().cover) {
        *p = [*c as f32 / 255.0; 4];
    }
    cv.px
}

/// Copia al atlas la figura recortada de Santa sentado.
fn santa(cv: &mut Canvas, cell: Cell, bytes: &[u8]) -> anyhow::Result<()> {
    let (w, h, px) = renderer::decode_figure(bytes)?;
    anyhow::ensure!((w, h) == (cell[2] as usize, cell[3] as usize), "tamaño inesperado");
    for (y, row) in px.chunks_exact(w).enumerate() {
        let at = (cell[1] as usize + y) * AW + cell[0] as usize;
        cv.px[at..at + w].copy_from_slice(row);
    }
    Ok(())
}

/// Icono del programa: la brújula con su bisel, RGBA de `size` píxeles de lado.
pub fn icon(size: u32) -> Vec<u8> {
    let px = bake();
    let n = size as f32;
    let srgb = |v: f32| ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = Vec2::new((x as f32 + 0.5) / n - 0.5, 0.5 - (y as f32 + 0.5) / n);
            let d = p.length();
            // Bisel torneado, iluminado desde arriba a la izquierda.
            let t = ((d - 0.395) / 0.085).clamp(0.0, 1.0);
            let slope = (t * std::f32::consts::PI).cos();
            let light = 0.45 + 0.75 * (p / d.max(1e-4)).dot(Vec2::new(-0.6, 0.8)) * -slope + 0.35 * (t * std::f32::consts::PI).sin();
            let mut c = [0.62, 0.40, 0.11].map(|k: f32| k * light.max(0.08));
            if d < 0.398 {
                // La rosa, girada un poco para que se note la aguja.
                let (s, co) = (-0.35f32).sin_cos();
                let q = Vec2::new(p.x * co - p.y * s, p.x * s + p.y * co) * (374.0 / 0.398);
                let (fx, fy) = ((q.x + 383.5).clamp(0.0, 766.0), (383.5 - q.y).clamp(0.0, 766.0));
                let (ix, iy) = (fx as usize, fy as usize);
                let (u, v) = (fx.fract(), fy.fract());
                let at = |x: usize, y: usize, k: usize| px[y * AW + x][k];
                let shade = 1.15 * (0.55 + 0.45 * ((0.398 - d) / 0.03).clamp(0.0, 1.0));
                for (k, c) in c.iter_mut().enumerate() {
                    *c = ((at(ix, iy, k) * (1.0 - u) + at(ix + 1, iy, k) * u) * (1.0 - v) + (at(ix, iy + 1, k) * (1.0 - u) + at(ix + 1, iy + 1, k) * u) * v) * shade;
                }
            }
            let a = ((0.48 - d) * n + 0.5).clamp(0.0, 1.0);
            out.extend([srgb(c[0]), srgb(c[1]), srgb(c[2]), (a * 255.0) as u8]);
        }
    }
    out
}

/// Pinta el atlas y lo sube con sus reducciones.
pub fn atlas(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    const MIPS: u32 = 5;
    let tex = renderer::texture(device, TexSpec {
        label: "tablero",
        size: (AW as u32, AH as u32, 1),
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        mips: MIPS,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    });
    renderer::upload_mips(queue, &tex, bake(), (AW, AH), MIPS);
    tex.create_view(&Default::default())
}

// ----------------------------------------------------------- instrumentos

/// Agujas con algo de inercia, para que no salten.
#[derive(Default)]
pub struct Needles {
    ready: bool,
    heading: f32,
    card_rate: f32,
    speed: f32,
    altitude: f32,
    agl: f32,
    bug: f32,
    gear: f32,
    pub lever: f32,
}

struct Decals {
    verts: Vec<PanelVertex>,
}

impl Decals {
    #[allow(clippy::too_many_arguments)]
    fn quad(&mut self, c: Vec2, half: Vec2, w: f32, angle: f32, cell: Cell, tint: [f32; 4], emis: f32, gloss: f32) {
        let (s, co) = angle.sin_cos();
        let normal = axes().1.to_array();
        let v = |x: f32, y: f32| {
            let p = Vec2::new(x * half.x, y * half.y);
            let p = Vec2::new(p.x * co + p.y * s, -p.x * s + p.y * co);
            PanelVertex {
                pos: place(at(c + p, w)).to_array(),
                normal,
                uv: [(cell[0] + cell[2] * (x * 0.5 + 0.5)) / AW as f32, (cell[1] + cell[3] * (0.5 - y * 0.5)) / AH as f32],
                tint,
                mat: [emis, gloss],
            }
        };
        let (a, b, c, d) = (v(-1., -1.), v(1., -1.), v(1., 1.), v(-1., 1.));
        self.verts.extend([a, b, c, a, c, d]);
    }

    /// Santa, de cara a la cámara de afuera. El trineo le tapa las piernas.
    fn santa(&mut self, figure: Figure) {
        // Hacia la cámara en el espacio del trineo, recorte, metros por píxel
        // y posición de los ojos (o de la nuca) dentro de él.
        let (n, cell, k, eye) = match figure {
            Figure::Side => (Vec3::new(8.5, 0.0, -6.9), SANTA, 1.41e-3 * 852.0 / 512.0, Vec2::new(150.0, 84.0)),
            Figure::Front => (Vec3::new(3.5, 0.0, -8.9), SANTA_FRONT, 1.6e-3 * 745.0 / 512.0, Vec2::new(141.0, 81.0)),
            Figure::Back => (Vec3::Z, SANTA_BACK, 1.6e-3 * 745.0 / 512.0, Vec2::new(137.0, 81.0)),
        };
        let n = n.normalize();
        let r = Vec3::Y.cross(n);
        // De atrás va más alto: si no, el respaldo solo deja ver el gorro.
        let seat = super::sleigh::EYE + Vec3::new(0.0, if figure == Figure::Back { 0.30 } else { -0.04 }, 0.02);
        let v = |x: f32, y: f32| PanelVertex {
            pos: (seat + r * (x * cell[2] - eye.x) * k - Vec3::Y * (y * cell[3] - eye.y) * k).to_array(),
            normal: n.to_array(),
            uv: [(cell[0] + x * cell[2]) / AW as f32, (cell[1] + y * cell[3]) / AH as f32],
            tint: [1.0; 4],
            mat: [0.16, 0.0],
        };
        let (a, b, c, d) = (v(0., 1.), v(1., 1.), v(1., 0.), v(0., 0.));
        self.verts.extend([a, b, c, a, c, d]);
    }

    fn needle(&mut self, c: Vec2, len: f32, w: f32, angle: f32, wide: f32, color: [f32; 3]) {
        // La punta queda a 146 de los 150 píxeles de media celda.
        let half = Vec2::new(len * 32.0 / 146.0 * wide, len * 150.0 / 146.0);
        // Sombra sobre la carátula y luego la aguja.
        self.quad(c + Vec2::new(0.002, -0.003), half, w - 0.0005, angle, NEEDLE, [0.0, 0.0, 0.0, 0.35], 0.0, 0.0);
        self.quad(c, half, w, angle, NEEDLE, [color[0], color[1], color[2], 1.0], 0.10, 0.4);
    }

    /// Texto centrado en `c` con letras de `em`; lo que salga de `half` a los
    /// lados no se dibuja. `slide` lo corre hacia la izquierda.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, c: Vec2, em: f32, w: f32, text: &str, tint: [f32; 4], emis: f32, half: f32, slide: f32) {
        let f = font::get();
        let left = -f.width(text) * em * 0.5 - slide;
        for (pen, g) in f.layout(text) {
            let (a, b) = (left + (pen + g.min[0]) * em, left + (pen + g.min[0] + g.size[0]) * em);
            let (a1, b1) = (a.max(-half), b.min(half));
            if a1 >= b1 {
                continue;
            }
            let k = g.cell[2] / (b - a);
            let cell = [g.cell[0] + (a1 - a) * k, INK_Y + g.cell[1], (b1 - a1) * k, g.cell[3]];
            let y = font::CAP * 0.5 - g.min[1] - g.size[1] * 0.5;
            self.quad(c + Vec2::new((a1 + b1) * 0.5, (y - font::CAP) * em), Vec2::new((b1 - a1) * 0.5, g.size[1] * em * 0.5), w, 0.0, cell, tint, emis, 0.0);
        }
    }

    /// Letrero encendido; lo que no cabe va pasando.
    fn sign(&mut self, c: Vec2, text: &str, time: f32) {
        let inner = SIGN_HALF.x - 0.010;
        let wide = font::get().width(text);
        let em = (inner * 2.0 / wide.max(1.0)).clamp(0.027, 0.040);
        self.quad(c, SIGN_HALF - Vec2::splat(0.003), 0.0050, 0.0, PLAIN, [0.035, 0.012, 0.005, 1.0], 0.25, 0.3);
        let flick = 1.0 + 0.04 * (time * 11.0).sin();
        let tint = [1.0, 0.56, 0.17, 1.0];
        if wide * em <= inner * 2.0 {
            self.text(c, em, 0.006, text, tint, 1.3 * flick, inner, 0.0);
        } else {
            // Dos copias seguidas, para que la vuelta no se note.
            let lap = wide * em + 0.08;
            let slide = (time * 0.045).rem_euclid(lap) - (lap - inner * 2.0) * 0.5 + 0.0;
            self.text(c, em, 0.006, text, tint, 1.3 * flick, inner, slide);
            self.text(c, em, 0.006, text, tint, 1.3 * flick, inner, slide - lap);
        }
    }
}

impl Needles {
    pub fn update(&mut self, d: &Dash, dt: f32, time: f32) -> Vec<PanelVertex> {
        use std::f32::consts::{PI, TAU};
        let wrap = |a: f32| (a + PI).rem_euclid(TAU) - PI;
        let agl = agl_fraction(d.agl.unwrap_or(0.0));
        if !self.ready {
            *self = Self { ready: true, lever: d.lever, heading: d.yaw, speed: d.kmh, altitude: d.altitude, agl, bug: d.bearing.unwrap_or(d.yaw), ..Default::default() };
        }
        // La rosa flota: sigue al rumbo como un péndulo muy amortiguado.
        let steps = (dt / 0.01).ceil().max(1.0);
        for _ in 0..steps as u32 {
            let h = dt / steps;
            self.card_rate += (wrap(d.yaw - self.heading) * 60.0 - self.card_rate * 11.0) * h;
            self.heading += self.card_rate * h;
        }
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        self.speed += (d.kmh - self.speed) * ease(5.0);
        self.altitude += (d.altitude - self.altitude) * ease(6.0);
        self.agl += (agl - self.agl) * ease(5.0);
        self.lever += (d.lever - self.lever) * ease(9.0);
        self.gear = (self.gear + dt * (0.15 + d.kmh / 260.0)).rem_euclid(TAU * 240.0);
        if let Some(b) = d.bearing {
            self.bug += wrap(b - self.bug) * ease(4.0);
        }

        let mut q = Decals { verts: Vec::with_capacity(MAX_VERTS) };
        let full = [1.0; 4];
        q.quad(Vec2::ZERO, HALF - Vec2::splat(0.004), 0.001, 0.0, BOARD, full, 0.09, 0.5);
        let first = GEARS[0].2;
        for ((c, r, teeth, way), cell) in GEARS.into_iter().zip(GEAR_CELLS) {
            q.quad(c + Vec2::new(0.003, -0.004), Vec2::splat(r * 150.0 / 138.0), 0.002, way * self.gear * first / teeth, cell, [0.0, 0.0, 0.0, 0.5], 0.0, 0.0);
            q.quad(c, Vec2::splat(r * 150.0 / 138.0), 0.004, way * self.gear * first / teeth, cell, full, 0.06, 0.8);
        }
        // Luz de gas detrás de las carátulas, apenas temblorosa.
        let glow = 0.21 * (1.0 + 0.03 * (time * 7.0).sin() + 0.02 * (time * 17.0).sin());
        let lit = [1.0, 0.86, 0.66, 1.0];
        for ((c, r), cell) in [(SPEED, F_SPEED), (ALTI, F_ALTI), (GROUND, F_GROUND)] {
            q.quad(c, Vec2::splat(r * 200.0 / 192.0), 0.0045, 0.0, cell, lit, glow, 0.4);
        }
        let blue = [0.02, 0.03, 0.07];
        q.needle(SPEED.0, SPEED.1 * 0.80, 0.009, sweep(speed_fraction(self.speed)), 1.0, [0.30, 0.015, 0.01]);
        q.needle(GROUND.0, GROUND.1 * 0.78, 0.009, sweep(self.agl), 1.0, blue);
        q.needle(ALTI.0, ALTI.1 * 0.50, 0.008, self.altitude / 10_000.0 * TAU, 1.7, blue);
        q.needle(ALTI.0, ALTI.1 * 0.84, 0.010, (self.altitude / 1000.0).rem_euclid(1.0) * TAU, 1.0, blue);

        // Brújula: gira la rosa; la marca roja de arriba es hacia donde va el trineo.
        let (c, r) = COMPASS;
        q.quad(c, Vec2::splat(r * 384.0 / 374.0), 0.0075, -self.heading, CARD, lit, glow * 1.15, 0.5);
        if d.bearing.is_some() {
            let a = self.bug - self.heading;
            q.quad(c + dir(a) * r * 0.80, Vec2::splat(0.020), 0.010, a, BUG, [0.02, 0.22, 0.10, 1.0], 0.5, 0.5);
        }
        q.quad(c + Vec2::new(0.0, r * 0.93), Vec2::splat(0.017), 0.013, 0.0, MARK, [0.75, 0.03, 0.02, 1.0], 0.5, 0.6);

        // Contador de regalos: cuatro rodillos.
        let digits = format!("{:04}", d.gifts % 10_000);
        let dw = GIFT_HALF.x / 4.0;
        for (k, ch) in digits.chars().enumerate() {
            let p = GIFTS + Vec2::new((k as f32 * 2.0 - 3.0) * dw, 0.0);
            q.quad(p, Vec2::new(dw - 0.0012, GIFT_HALF.y - 0.003), 0.0055, 0.0, PLAIN, [0.70, 0.58, 0.38, 1.0], glow, 0.3);
            q.text(p, 0.046, 0.006, ch.encode_utf8(&mut [0; 4]), [INK[0], INK[1], INK[2], 1.0], 0.0, 1.0, 0.0);
        }
        let mut label = |c: Vec2, size: f32, text: &str| {
            q.text(c, size * 1.25, 0.003, text, [0.86, 0.60, 0.22, 1.0], 0.30, 1.0, 0.0);
        };
        label(GIFTS - Vec2::new(0.0, GIFT_HALF.y + 0.017), 0.016, t("Regalos", "Gifts"));
        label(LAMPS[0] + Vec2::new(-0.060, 0.0), 0.0135, t("Piloto", "Pilot"));
        label(LAMPS[1] + Vec2::new(-0.060, 0.0), 0.0135, t("Música", "Music"));
        for (c, on, color) in [(LAMPS[0], d.auto, [0.15, 1.0, 0.30]), (LAMPS[1], d.music, [1.0, 0.45, 0.10])] {
            let k = if on { 1.0 } else { 0.16 };
            q.quad(c, Vec2::splat(0.0115), 0.006, 0.0, JEWEL, [color[0] * k, color[1] * k, color[2] * k, 1.0], if on { 1.3 } else { 0.1 }, 0.8);
        }
        for ((c, ..), cell) in KEYS.iter().zip(KEY_CELLS) {
            q.quad(*c + Vec2::new(0.002, -0.003), KEY_HALF, 0.002, 0.0, cell, [0.0, 0.0, 0.0, 0.6], 0.0, 0.0);
            q.quad(*c, KEY_HALF, 0.005, 0.0, cell, full, 0.24, 0.7);
        }
        q.quad(LEVER, LEVER_HALF, 0.0025, 0.0, LEVER_CELL, lit, glow * 1.1, 0.06);
        q.sign(SIGNS[0], &d.place, time);
        q.sign(SIGNS[1], &d.mode, time);
        q.quad(Vec2::new(0.400, -0.149), Vec2::new(0.120, 0.012), 0.002, 0.0, PLATE, full, 0.12, 0.6);
        // Al final: visto de atrás tapa el tablero.
        if let Some(figure) = d.santa {
            q.santa(figure);
        }
        q.verts.truncate(MAX_VERTS);
        q.verts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn botones_desde_el_asiento() {
        let eye = super::super::sleigh::EYE;
        let hit = |p: Vec2| pick(eye, (place(at(p, 0.008)) - eye).normalize());
        assert_eq!(hit(LAMPS[1]), Some(Button::Music));
        assert_eq!(hit(LAMPS[0]), Some(Button::Pilot));
        assert_eq!(hit(SIGNS[0]), Some(Button::Destinations));
        assert_eq!(hit(COMPASS.0), Some(Button::Destinations));
        assert_eq!(hit(SIGNS[1]), Some(Button::Routine));
        for k in KEYS {
            assert_eq!(hit(k.0), Some(k.2));
        }
        match hit(SPEED.0 + dir(sweep(speed_fraction(300.0))) * SPEED.1 * 0.7) {
            Some(Button::Speed(v)) => assert!((v - 300.0).abs() < 1.0, "{v}"),
            other => panic!("{other:?}"),
        }
        for f in [0.0, 0.4, 1.0] {
            let knob = place(at(Vec2::new(KNOB.0, LEVER.y + (f * 2.0 - 1.0) * THROW), KNOB.1));
            match pick(eye, (knob - eye).normalize()) {
                Some(Button::Lever(g)) => assert!((f - g).abs() < 0.01, "{f} {g}"),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(hit(Vec2::new(0.0, 0.5)), None);
        assert_eq!(pick(eye, Vec3::Y), None);
    }
}
