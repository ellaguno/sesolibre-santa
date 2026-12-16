// Árboles instanciados: malla de revolución cuyo perfil depende de la especie.
@group(1) @binding(0) var<uniform> T: TileU;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) info: vec2<f32>, // x altura relativa en el árbol, y cantidad de nieve
};

@vertex
fn vs(@location(0) prof: vec4<f32>, @location(1) cs: vec2<f32>,
      @location(2) ipos: vec3<f32>, @location(3) packed: u32) -> VsOut {
    let tall = f32(packed & 255u) / 8.0;
    let species = (packed >> 8u) & 3u;
    let hue = f32((packed >> 16u) & 255u) / 255.0;
    let rot = f32(packed >> 24u) / 255.0 * 2.0 * PI;
    let conifer = species != 1u;

    var y = prof.x;
    var r = prof.y * select(0.55, 0.43, species == 2u);
    if (!conifer) { y = prof.z; r = prof.w * (0.7 + 0.35 * hue); }
    let c = cs.x * cos(rot) - cs.y * sin(rot);
    let s = cs.x * sin(rot) + cs.y * cos(rot);
    // Copa irregular: cada árbol se abulta distinto según el ángulo y la altura.
    let ang = atan2(s, c);
    r *= 1.0 + select(0.3, 0.14, conifer) * sin(ang * 3.0 + hue * 40.0 + y * 9.0) * step(0.05, r);

    let base = T.offset.xyz + ipos;
    // Los árboles se encogen al llegar al límite de dibujo: ahí toma el relevo
    // el dosel pintado del terreno.
    let fade = 1.0 - smoothstep(0.74, 0.97, length(base) / T.params.x);
    let local = vec3<f32>(c * r, y, s * r) * tall * fade;

    var o: VsOut;
    o.rel = base + local;
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    o.normal = normalize(select(vec3<f32>(c, (y - 0.6) * 2.6, s), vec3<f32>(c, 0.55, s), conifer));
    var col = vec3<f32>(0.034, 0.072, 0.036) * (0.7 + 0.6 * hue);                      // picea
    if (species == 1u) {                                                                // frondosa en otoño
        col = mix(vec3<f32>(0.105, 0.045, 0.016), vec3<f32>(0.17, 0.12, 0.025), hue);
        col = mix(col, vec3<f32>(0.06, 0.04, 0.024), step(0.7, fract(hue * 7.3)));
    } else if (species == 2u) {                                                         // alerce dorado
        col = vec3<f32>(0.17, 0.11, 0.024) * (0.8 + 0.4 * hue);
    }
    // En clima cálido el follaje sigue verde.
    col = mix(col, vec3<f32>(0.045, 0.078, 0.028) * (0.7 + 0.6 * hue), G.cloud.w * select(0.85, 0.0, species == 0u));
    o.color = col;
    o.info = vec2<f32>(y, select(0.16, select(0.22, 0.42, species == 0u), conifer));
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let world = in.rel + G.cam_pos.xyz;
    let noise = textureSampleLevel(noise_tex, rep_samp, world.xz / 9.0 + world.y * 0.13, 0.0);
    // Nieve posada en las ramas, más en lo alto y en lo que mira hacia arriba.
    let snow = smoothstep(0.45, 0.95, n.y * 0.5 + in.info.x * 0.35 + noise.a * 0.7) * in.info.y * smoothstep(0.35, 0.65, snow_amount(world.y, 0.0));
    var albedo = mix(in.color * (0.6 + 0.8 * noise.g), vec3<f32>(0.86, 0.88, 0.93), snow);
    albedo *= mix(0.4, 1.0, smoothstep(0.0, 0.8, in.info.x)); // la copa se sombrea a sí misma

    let ndl = max(dot(n, G.moon_dir.xyz) * 0.6 + 0.4, 0.0);
    let ambient = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * 0.8;
    let col = albedo * (moon_light(world.y) * ndl / PI + ambient);
    return vec4<f32>(aerial(col, in.rel), 1.0);
}
