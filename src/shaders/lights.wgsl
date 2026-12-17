// Puntos de luz: farolas, ventanas lejanas y bombillas navideñas.
@group(1) @binding(0) var<uniform> T: TileU;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @location(0) pos: vec3<f32>, @location(1) color: vec4<f32>, @location(2) misc: vec4<u32>) -> VsOut {
    let corner = vec2<f32>(f32(vi & 1u), f32(vi >> 1u)) * 2.0 - 1.0;
    var rel = T.offset.xyz + pos;
    let d0 = length(rel);
    // De lejos el terreno es más tosco: se alzan un poco para no quedar enterradas.
    rel.y += min(d0 * 0.0035, 45.0) * step(T.params.y, 13.5);
    // Un paso hacia la cámara, para que no las tape su propio poste o muro.
    rel -= rel / d0 * min(0.5, d0 * 0.3);
    let d = length(rel);
    let kind = misc.x;
    let phase = f32(misc.z) / 255.0;
    let r_px = f32(misc.y) * 0.01 * G.wind.w / d;
    let glow = r_px * 7.0;
    let size = clamp(glow, 1.7, 70.0);
    // Lo que no cabe en un píxel conserva parte de su energía: así las
    // ciudades lejanas siguen brillando como constelaciones.
    var power = color.a * pow(clamp(glow / 1.7, 0.0, 1.0), 0.9) * exp(-d / 26000.0);
    var base = 26.0;
    if (kind == 1u) {
        base = 7.0;
        power *= smoothstep(180.0, 520.0, d); // de cerca manda la ventana dibujada
    } else if (kind == 2u) {
        base = 16.0;
        let blink = step(0.8, phase) * step(0.0, sin(G.cam_pos.w * 2.2 + phase * 90.0));
        power *= (0.7 + 0.3 * sin(G.cam_pos.w * (1.5 + phase * 3.0) + phase * 40.0)) * (1.0 - 0.8 * blink);
    } else if (kind == 3u) {
        // Semáforo: misma fórmula de ciclo que usan los coches.
        let t = fract(G.cam_pos.w / 40.0 + f32(misc.z) / 256.0);
        var state = 2u;
        if (t < 0.5) { state = 1u; }
        if (t < 0.42) { state = 0u; }
        base = 22.0;
        power *= select(0.015, 1.0, misc.w == 2u - state);
    } else if (kind == 4u) {
        base = 20.0;
    } else if (kind == 5u) {
        // Destello: sube de golpe y se apaga despacio.
        let t = fract(G.cam_pos.w / 6.0 - phase);
        base = 34.0;
        power *= smoothstep(0.0, 0.012, t) * exp(-t * 9.0);
    } else {
        power *= 0.96 + 0.04 * sin(G.cam_pos.w * 50.0 + phase * 20.0);
    }
    var o: VsOut;
    o.pos = G.view_proj * vec4<f32>(curve(rel), 1.0);
    o.pos = vec4<f32>(o.pos.xy + corner * size / G.resolution.xy * 2.0 * o.pos.w, o.pos.zw);
    o.uv = corner;
    o.color = color.rgb * color.rgb * base * power;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let r2 = dot(in.uv, in.uv);
    // Núcleo intenso y halo suave.
    let g = exp(-r2 * 22.0) + 0.09 * max(exp(-r2 * 3.5) - 0.03, 0.0);
    return vec4<f32>(in.color * g, 1.0);
}
