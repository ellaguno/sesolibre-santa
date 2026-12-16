// LUT de transmitancia: u = coseno del ángulo cenital, v = sqrt(altura normalizada).
// No depende de la luz ni de la cámara; se calcula una sola vez.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = fullscreen(i);
    var o: VsOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let mu = in.uv.x * 2.0 - 1.0;
    let r = R_GROUND + in.uv.y * in.uv.y * (R_TOP - R_GROUND);
    let ro = vec3<f32>(0.0, r, 0.0);
    let rd = vec3<f32>(sqrt(max(1.0 - mu * mu, 0.0)), mu, 0.0);
    let tmax = ray_sphere(ro, rd, R_TOP, true);
    const N: i32 = 40;
    let dt = tmax / f32(N);
    var od = vec3<f32>(0.0);
    for (var i = 0; i < N; i++) {
        let p = ro + rd * (f32(i) + 0.5) * dt;
        od += medium(length(p) - R_GROUND).ext * dt;
    }
    return vec4<f32>(exp(-od), 1.0);
}
