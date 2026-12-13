precision highp float;

varying vec2 v_coords;
uniform vec2 size;
uniform vec2 u_camera;
uniform float u_zoom;

float ridge(vec2 p, vec2 center, vec2 stretch) {
    vec2 q = (p - center) * stretch;
    return exp(-dot(q, q));
}

float gridline(float value, float period) {
    return 1.0 - smoothstep(0.0, 0.011, abs(fract(value / period + 0.5) - 0.5));
}

void main() {
    float unit = min(size.x, size.y);
    vec2 point = (v_coords * size - size * 0.5) / unit;
    vec2 chart = point / max(u_zoom, 0.01) + u_camera * 0.00024;
    vec2 bend = vec2(sin(chart.y * 8.0 + chart.x * 3.0), cos(chart.x * 7.0));
    vec2 sea = chart + bend * 0.055;

    float depth = ridge(sea, vec2(0.24, 0.14), vec2(2.9, 2.25));
    depth += 0.64 * ridge(sea, vec2(0.55, -0.23), vec2(4.4, 3.0));
    depth += 0.49 * ridge(sea, vec2(-0.46, 0.36), vec2(3.2, 2.8));

    vec3 ink = mix(vec3(0.046, 0.086, 0.108), vec3(0.124, 0.240, 0.242),
                   smoothstep(0.0, 1.07, depth));
    vec2 minor = fract(chart * 14.0) - 0.5;
    float points = 1.0 - smoothstep(0.009, 0.024, length(minor));
    float grid = max(gridline(chart.x, 0.36), gridline(chart.y, 0.36));
    ink += vec3(0.016, 0.029, 0.031) * grid;
    ink += vec3(0.095, 0.153, 0.146) * points;

    float isobath = abs(fract(depth * 22.0) - 0.5);
    float lines = (1.0 - smoothstep(0.025, 0.083, isobath)) * smoothstep(0.13, 0.33, depth);
    vec3 line_color = mix(vec3(0.124, 0.280, 0.263), vec3(0.326, 0.466, 0.412), depth * 0.63);
    ink = mix(ink, line_color, lines * 0.58);

    float longitude = abs(point.x - 0.23);
    float marker = (1.0 - smoothstep(0.00035, 0.00110, longitude))
                   * smoothstep(-0.32, -0.08, point.y)
                   * (1.0 - smoothstep(0.37, 0.55, point.y));
    ink = mix(ink, vec3(0.72, 0.47, 0.42), marker * 0.34);
    gl_FragColor = vec4(ink, 1.0);
}
