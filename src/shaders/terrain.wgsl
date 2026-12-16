@group(1) @binding(0) var<uniform> T: TileU;
@group(1) @binding(1) var tile_tex: texture_2d<f32>; // normal xz, bosque, oclusión
@group(1) @binding(2) var tile_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,   // relativo a la cámara, sin curvatura
    @location(1) uv: vec2<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) uv: vec2<f32>) -> VsOut {
    var o: VsOut;
    o.rel = T.offset.xyz + pos;
    o.pos = G.view_proj * vec4<f32>(curve(o.rel), 1.0);
    o.uv = uv;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let t = textureSampleLevel(tile_tex, tile_samp, in.uv, 0.0);
    let nxz = t.xy * 2.0 - 1.0;
    var n = vec3<f32>(nxz.x, sqrt(max(1.0 - dot(nxz, nxz), 0.0)), nxz.y);
    let forest = t.z;
    let water = 1.0 - smoothstep(0.08, 0.22, t.w);
    let ao = max(t.w, 0.3);

    let world = in.rel + G.cam_pos.xyz;
    let dist = length(in.rel);
    let h = world.y;

    // Ruido en varias escalas; el fino se apaga con la distancia para no centellear.
    let n_big = textureSampleLevel(noise_tex, rep_samp, world.xz / 2300.0, 0.0);
    let n_mid = textureSampleLevel(noise_tex, rep_samp, world.xz / 310.0, 0.0);
    let n_fine = textureSampleLevel(noise_tex, rep_samp, world.xz / 37.0, 0.0);
    let near = 1.0 - smoothstep(150.0, 1400.0, dist);
    let mid = 1.0 - smoothstep(2000.0, 12000.0, dist);

    // Microrrelieve: ventisqueros y rugosidad que la elevación no trae.
    let bump = (n_mid.gb - 0.5) * 0.22 * mid + (n_fine.rg - 0.5) * 0.30 * near;
    n = normalize(n + vec3<f32>(bump.x, 0.0, bump.y));
    let slope = 1.0 - n.y;

    // Roca en lo empinado, pasto y tierra abajo, nieve según altitud.
    let rock_amt = smoothstep(0.26, 0.44, slope + (n_mid.r - 0.5) * 0.16);
    let rock = mix(vec3<f32>(0.085, 0.08, 0.078), vec3<f32>(0.15, 0.135, 0.12), n_mid.a);
    // Donde no nieva el campo está más claro: pasto y tierra secos.
    let bare = smoothstep(300.0, 900.0, G.cloud.z);
    let soil = mix(vec3<f32>(0.045, 0.055, 0.022), vec3<f32>(0.085, 0.07, 0.04), n_big.g) * (1.0 + 0.7 * bare);
    var ground = mix(soil, rock, rock_amt);
    var snow = snow_amount(h, (n_big.r - 0.5) * 0.5 + (n_mid.g - 0.5) * 0.45 * mid);
    snow *= 1.0 - smoothstep(0.42, 0.66, slope);
    let snow_col = vec3<f32>(0.86, 0.88, 0.93);
    var albedo = mix(ground, snow_col, smoothstep(0.35, 0.65, snow));

    // Bosque: de lejos, el dosel pintado; de cerca lo cubren los árboles reales
    // y aquí solo queda el suelo sombreado.
    let range = T.params.x;
    let has_trees = step(12.5, T.params.y);
    let painted = mix(1.0, smoothstep(range * 0.72, range * 0.98, dist), has_trees);
    let decid = (1.0 - smoothstep(750.0, 1250.0, h)) * 0.6 + (n_mid.b - 0.5) * 0.5;
    let larch = smoothstep(1300.0, 1750.0, h) * 0.4 + (n_mid.a - 0.5) * 0.3;
    var canopy = vec3<f32>(0.04, 0.076, 0.042);
    canopy = mix(canopy, vec3<f32>(0.13, 0.075, 0.024), smoothstep(0.3, 0.7, decid + (n_fine.b - 0.5) * 0.5 * mid) * (1.0 - 0.85 * G.cloud.w));
    canopy = mix(canopy, vec3<f32>(0.16, 0.105, 0.025), clamp(larch * 1.6, 0.0, 1.0) * 0.6 * (1.0 - G.cloud.w));
    // Copas moteadas: sombra entre árboles y nieve posada en las ramas. El
    // detalle fino se apaga con la distancia y queda la variación gruesa.
    let mottle = mix(n_big.b, n_fine.a * 0.55 + n_mid.r * 0.45, mid);
    let laden = (0.3 + 0.22 * smoothstep(900.0, 1700.0, h)) * smoothstep(0.35, 0.65, snow_amount(h, (n_big.r - 0.5) * 0.5));
    canopy = mix(canopy * 0.6, mix(canopy, snow_col, laden * 1.5), smoothstep(0.32, 0.68, mottle));
    canopy = mix(canopy, mix(canopy, snow_col, laden), 1.0 - mid);
    let cover = smoothstep(0.12, 0.7, forest);
    albedo = mix(albedo, canopy, cover * painted);
    albedo *= 1.0 - cover * (1.0 - painted) * 0.5;

    let ndl = max(dot(n, G.moon_dir.xyz), 0.0);
    let ambient = sample_sky(normalize(n + vec3<f32>(0.0, 1.2, 0.0))) * ao;
    var col = albedo * (moon_light(h) * ndl / PI + ambient);
    if (water > 0.0) {
        // Agua oscura: refleja el cielo y rompe el reflejo de la luna en destellos.
        let v = normalize(in.rel);
        let r1 = textureSampleLevel(noise_tex, rep_samp, world.xz / 23.0 + G.cam_pos.w * vec2<f32>(0.013, 0.006), 0.0).rg - 0.5;
        let r2 = textureSampleLevel(noise_tex, rep_samp, world.xz / 5.3 - G.cam_pos.w * vec2<f32>(0.02, 0.011), 0.0).ba - 0.5;
        let wn = normalize(vec3<f32>((r1.x + r2.x * near) * 0.16, 1.0, (r1.y + r2.y * near) * 0.16));
        let refl = reflect(v, wn);
        let fres = 0.03 + 0.97 * pow(1.0 - max(dot(wn, -v), 0.0), 5.0);
        let glint = pow(max(dot(refl, G.moon_dir.xyz), 0.0), 350.0) * 40.0;
        let wcol = vec3<f32>(0.004, 0.007, 0.01) * moon_light(h) + sample_sky(vec3<f32>(refl.x, abs(refl.y), refl.z)) * fres + moon_light(h) * glint * fres;
        col = mix(col, wcol, water);
    }
    return vec4<f32>(aerial(col, in.rel), 1.0);
}
