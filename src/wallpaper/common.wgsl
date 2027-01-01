// Inputs are in display space, as are the image batches sampling the output.
// Span is measured in units of the shorter edge for portrait-safe circles.
const TAU = 6.28318530718;
const PI = 3.14159265359;
fn pixel() -> f32 { return 1.0 / min(U.canvas.x, U.canvas.y); }
fn turn(p: vec2f, a: f32) -> vec2f {
    let v = vec2f(cos(a), sin(a));
    return vec2f(dot(p, vec2f(v.x,-v.y)), dot(p, v.yx));
}
fn sq(x: f32) -> f32 { return x * x; }
fn glow(x: f32) -> f32 { return 1.0 / (1.0 + x * x); }
fn sat(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn mask(d: f32) -> f32 { return 1.0 - smoothstep(-pixel(), pixel(), d); }
fn line(d: f32, w: f32) -> f32 { return mask(abs(d) - w); }
fn hue(x: f32) -> vec3f { return mix(U.shade.rgb, U.light.rgb, sat(x)); }
fn foam(x: f32) -> vec3f { return mix(U.light.rgb, vec3f(1.0), sat(x)); }
fn hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.11369, 0.13787));
    q += dot(q, q.yzx + vec3f(19.19));
    return fract((q.x + q.y) * q.z);
}
fn seed(p: vec2f) -> vec2f { return vec2f(hash(p), hash(p + vec2f(11.13,61.17))); }
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let r = fract(p);
    let f = r * r * (3.0 - 2.0 * r);
    let a = mix(hash(i), hash(i + vec2f(1,0)), f.x);
    let b = mix(hash(i + vec2f(0,1)), hash(i + vec2f(1,1)), f.x);
    return mix(a,b,f.y);
}
fn fbm(p: vec2f) -> f32 {
    var q = p;
    var c = 0.0;
    var a = 0.5;
    let count = 3 + i32(3.0 * U.canvas.w);
    for(var i=0; i<count; i++){
        c += noise(q) * a;
        a *= 0.51;
        q = vec2f(1.58*q.x + 1.24*q.y, 1.58*q.y - 1.24*q.x) + 2.7;
    }
    return c;
}
// Stratified pinlights. Fractional coverage prevents undersized stars from
// blinking out or turning into flecks when the preview is downsampled.
fn lights(p: vec2f, t: f32, scale: f32, radius: f32) -> f32 {
    let cell = floor(p * scale);
    let s = seed(cell);
    let local = fract(p * scale) - (0.18 + s * 0.64);
    let lum = sq(s.x) * (0.71 + 0.29 * sin(t*1.1 + s.y*39.0));
    let r = radius * (0.32 + s.x*0.68);
    let w = max(r, pixel() * scale * 0.66);
    return lum * sq(glow(length(local)/w)) * (r/w);
}
