// Mallas sin textura del tiro: arneses, trineo y correas.
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) rel: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) mat: vec2<f32>,      // brillo, emisión
    @location(4) @interpolate(flat) bounce: f32,
};

@vertex
fn vs(@builtin(instance_index) body: u32, @location(0) pos: vec3<f32>, @location(1) normal: vec4<f32>,
      @location(2) bones: vec4<u32>, @location(3) weights: vec4<f32>,
      @location(4) color: vec4<f32>, @location(5) mat: vec4<f32>) -> VsOut {
    let base = body * BONES;
    let m = U.bones[base + bones.x] * weights.x + U.bones[base + bones.y] * weights.y
          + U.bones[base + bones.z] * weights.z + U.bones[base + bones.w] * weights.w;
    var o: VsOut;
    o.rel = (m * vec4<f32>(pos, 1.0)).xyz;
    o.pos = G.view_proj * vec4<f32>(o.rel, 1.0);
    o.normal = normalize((m * vec4<f32>(normal.xyz, 0.0)).xyz);
    o.color = color.rgb * color.rgb; // se guardó con raíz cuadrada
    o.mat = vec2<f32>(mat.x, mat.y * 8.0);
    o.bounce = U.info[body].w;
    return o;
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(-in.rel);
    let lit = team_light(in.rel, n, v, 0.0);
    // Reflejo del cielo en lo lustroso (laca, cascabeles).
    let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    let spec = lit.spec + sample_sky(reflect(-v, n)) * fres * 1.5;
    return vec4<f32>(in.color * (lit.light + snow_bounce(in.rel, n, in.bounce)) + spec * in.mat.x + in.color * in.mat.y, 1.0);
}
