// Estrellas del catálogo Yale como sprites instanciados en el infinito.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) color: vec3<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32,
      @location(0) equ: vec3<f32>, @location(1) mag: f32, @location(2) tint: vec3<f32>) -> VsOut {
    let corner = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u)) * 2.0 - 1.0;
    let dir = (G.equ_to_world * vec4<f32>(equ, 0.0)).xyz;
    let flux = pow(2.512, -mag);
    // Tamaño aparente: las brillantes crecen un poco, como en una foto real.
    let size = clamp(1.5 * pow(flux, 0.2), 1.15, 3.2) * G.resolution.y / 1080.0;

    let r = cam_radius();
    let airless = max(G.world.z, step(1.5, G.world.y));
    var ext = mix(transmittance(r, dir.y) * smoothstep(-0.02, 0.03, dir.y), vec3<f32>(1.0), airless);
    // Desde el espacio, la Tierra tapa las suyas.
    if (G.world.y > 1.5 && dir.y < 0.0 && length(dir.xz) * -G.planet.y < 1.0) { ext = vec3<f32>(0.0); }
    if (G.world.y < 1.5 && G.world.z > 0.0 && dot(dir, G.planet.xyz) > 0.0 && length(cross(dir, G.planet.xyz)) < 1.005) { ext *= 1.0 - G.world.z; }
    // Centelleo: más fuerte cerca del horizonte.
    let tw = sin(G.cam_pos.w * (7.0 + 9.0 * hash21(vec2<f32>(f32(ii), 1.0))) + f32(ii) * 3.1);
    let twinkle = 1.0 + (1.0 - airless) * tw * 0.35 * (1.0 - smoothstep(0.0, 0.7, dir.y));
    // La luna tapa las estrellas que tiene detrás.
    let behind_moon = step(length(cross(dir, G.orb.xyz)) * G.orb.w, 1.03) * step(0.0, dot(dir, G.orb.xyz));

    var o: VsOut;
    let clip = G.view_proj * vec4<f32>(dir, 0.0);
    o.pos = vec4<f32>(clip.xy + corner * size * 3.0 * 2.0 / G.resolution.xy * clip.w, 0.0, clip.w);
    o.local = corner * 3.0;
    // Ganancia artística: comprime el rango real para que las débiles se vean.
    let gain = 7.0 * pow(flux, 0.78) / (size * size);
    o.color = tint * ext * gain * twinkle * (1.0 - behind_moon);
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let d2 = dot(in.local, in.local);
    return vec4<f32>(in.color * exp(-d2), 1.0);
}
