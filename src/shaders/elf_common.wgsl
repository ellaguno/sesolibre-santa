// Elfos: figuras planas con cinco vistas (y sus espejos) según el ángulo.
@group(1) @binding(0) var<uniform> T: TileU;
@group(2) @binding(0) var strip: texture_2d<f32>;
@group(2) @binding(1) var strip_samp: sampler;

// Celda de 288x720 con una figura de 690; los pies en la fila 704.
const CELL_H: f32 = 720.0 / 690.0;
const CELL_W: f32 = 288.0 / 690.0;
const FEET: f32 = 704.0 / 720.0;

struct Elf {
    feet: vec3<f32>,  // relativo a la cámara
    face: f32,
    tall: f32,
    phase: f32,
    glide: f32,       // 1 si patina
    mirror: f32,      // ±1
    who: f32,
};

fn read_elf(pos: vec3<f32>, look: vec4<f32>, cloth: vec4<f32>) -> Elf {
    var e: Elf;
    let code = u32(cloth.a * 255.0 + 0.5);
    e.feet = T.offset.xyz + pos;
    e.face = look.x;
    e.tall = look.y;
    e.phase = look.w;
    e.glide = step(0.01, look.z);
    e.mirror = f32(code & 1u) * 2.0 - 1.0;
    e.who = f32(code >> 1u);
    if (e.glide > 0.5) {
        // Vuelta sobre el hielo, unos 1.4 m/s con su empuje.
        let t = G.cam_pos.w + e.phase * 60.0;
        let a = look.x + (1.4 * t + 0.22 * sin(t * 2.1)) / look.z;
        e.feet += vec3<f32>(cos(a), 0.0, sin(a)) * look.z;
        e.face = a + PI * 0.5;
    }
    return e;
}

struct View {
    a: vec2<f32>,  // celda y sentido (±1)
    b: vec2<f32>,
    mix: f32,
};

fn cell_of(ring: f32) -> vec2<f32> {
    let r = ring - 8.0 * floor(ring / 8.0);
    return select(vec2<f32>(8.0 - r, -1.0), vec2<f32>(r, 1.0), r < 4.5);
}

// Vista que ofrece el elfo a quien lo mira desde la dirección `to` (xz).
fn view_from(e: Elf, to: vec2<f32>) -> View {
    let f = vec2<f32>(cos(e.face), sin(e.face));
    // Positivo: se le ve mirando hacia la derecha de la imagen.
    let right = vec2<f32>(to.y, -to.x);
    let s = atan2(dot(f, right), dot(f, to)) * e.mirror;
    let ring = s * 4.0 / PI;
    let k = floor(ring);
    var v: View;
    v.a = cell_of(k);
    v.b = cell_of(k + 1.0);
    v.mix = smoothstep(0.44, 0.56, ring - k);
    v.a.y *= e.mirror;
    v.b.y *= e.mirror;
    return v;
}

fn strip_uv(cell: vec2<f32>, who: f32, p: vec2<f32>) -> vec2<f32> {
    let u = clamp(p.x * cell.y, -0.495, 0.495) + 0.5;
    return vec2<f32>((cell.x + u) / 5.0, (who + clamp(p.y, 0.004, 0.996)) / f32(textureDimensions(strip).y / 720u));
}

fn corner(i: u32) -> vec2<f32> {
    let q = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
    return q[i];
}
