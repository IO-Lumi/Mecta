// A continuous sheet of coloured light. Distance along each fold controls
// the rim, transmitted light, and broad reflected band independently.
fn fold(d: f32, width: f32, tint: vec3f, glint: f32) -> vec3f {
    let v = d / width;
    let a = abs(v);
    let inside = smoothstep(-0.02, 0.06, v);
    let body = exp2(-a * 2.7) * (0.18 + 0.68 * inside);
    let edge = exp2(-a * 88.0);
    let caustic = exp2(-abs(v - 0.11) * 11.0) * inside;
    let silk = (0.5 + 0.5 * cos(v * 59.0)) * exp2(-a * 7.0) * inside;
    let glow = mix(tint, vec3f(1.0), 0.61);
    return tint * (body + silk * 0.08) + glow * glint * (edge * 0.77 + caustic * 0.32);
}

fn ribbon(uv: vec2f, pixel: vec2f, params: vec4f, a: vec3f, b: vec3f) -> vec3f {
    let phase = params.x;
    let q = uv + params.zw;
    let x = q.x;
    let y = q.y - params.y;
    let arc = 0.185 * sin(x * 4.65 + 0.36 * sin(phase) - 0.24)
            - 0.17 * (x - 0.42) + 0.065 * sin(7.5 * x + phase * 0.8);
    let crest = arc + 0.10 * cos(4.0 * x - phase * 0.65);
    let tint = mix(a, b, smoothstep(0.06, 0.92, x + 0.14 * sin(phase)));
    let deep = vec3f(0.012, 0.017, 0.043) + (a + b) * 0.026;
    let light = 0.5 + 0.5 * cos(5.1 * x + phase);
    var c = deep + tint * (0.16 + 0.19 * light) * exp2(-abs(y - arc) * 3.5);
    // Opposing curves meet, fan out and cross behind the front sheet.
    let far = -0.19 + 0.22 * sin(4.65 * x - phase * 0.42 - 1.03) + 0.11 * x;
    c += fold(far - y, 0.26, mix(b, a, light), light) * 0.55;
    c += fold(y - crest, 0.31, tint, 1.0 - 0.7 * light) * 0.89;
    let seam = arc + 0.13 + 0.095 * sin(5.2 * x - phase);
    c *= 1.0 - 0.68 * smoothstep(seam - 0.065, seam + 0.055, y);
    c += fold(y - seam, 0.15 + 0.13 * light, mix(tint, a, 0.38), light) * 0.94;
    let front = 0.18 - 0.36 * (x - 0.4) + 0.16 * sin(5.5 * x + phase * 0.54 + 1.8);
    c *= 1.0 - 0.46 * smoothstep(front - 0.008, front + 0.018, y);
    c += fold(y - front, 0.24, b, 0.35 + light * 0.64) * 0.71;
    // Keep room for controls at both poles. Screen-stable grain prevents
    // banding on long gradients without causing temporal shimmer.
    let shade = smoothstep(0.0, 0.28, uv.y) * (1.0 - smoothstep(0.76, 1.08, uv.y));
    let grain = fract(52.982 * fract(dot(pixel, vec2f(0.06711056, 0.00583715)))) - 0.5;
    return mix(deep, 1.0 - exp(-c * 1.42), 0.21 + 0.79 * shade) + grain * 0.012;
}
