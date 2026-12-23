struct Line {
    @builtin(position) clip: vec4f,
    @location(0) color: vec4f,
}

@vertex
fn vs(@location(0) position: vec3f, @location(1) color: vec4f) -> Line {
    return Line(view.clean_view_proj * vec4f(position, 1.0), color);
}

@fragment
fn fs(l: Line) -> @location(0) vec4f {
    return vec4f(pow(l.color.rgb, vec3f(1.0 / 2.2)), l.color.a);
}
