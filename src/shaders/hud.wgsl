// Letrero: rectángulos de color sobre la imagen final.
struct V {
    @builtin(position) pos: vec4f,
    @location(0) color: vec4f,
}

@vertex
fn vs(@location(0) pos: vec2f, @location(1) color: vec4f) -> V {
    return V(vec4f(pos, 0.0, 1.0), color);
}

@fragment
fn fs(v: V) -> @location(0) vec4f {
    return v.color;
}
