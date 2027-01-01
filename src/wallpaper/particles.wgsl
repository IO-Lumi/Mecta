// Each layer owns a grid in world space. A jittered site remains inside its
// cell to avoid double-emission and hard cuts during a long drift.
fn meadow(p: vec2f,t: f32) -> vec3f {
    let a = fbm(p*2.7 + vec2f(t*0.05, 0.13));
    var c = U.shade.rgb*(0.14+sq(a)) + hue(0.52)*glow((p.y+0.32)*5.8)*a*0.63;
    let count = 2+i32(3.0*U.canvas.w);
    for(var i=0;i<count;i++){
        let f = f32(i);
        let z = (p+U.motion.xy*0.031*f)*(3.1+f*2.17)+vec2f(0.13*t,5.68*f+0.055*t);
        let s = seed(floor(z));
        let phase = s*TAU + t*vec2f(0.55,0.83);
        let d = length(fract(z)-0.5-0.26*sin(phase));
        let pulse = sq(0.46+0.54*cos(phase.y*2.0));
        let r = 0.012+0.052*s.x;
        let fly = glow(d/r) + 0.21*glow(d*5.0);
        let light = glow(d*38.0)*pulse;
        c += U.light.rgb*fly*(0.23+0.96*pulse) + foam(0.74)*light;
    }
    return c;
}
fn cherry(p: vec2f,t: f32) -> vec3f {
    let b = fbm(p*2.3 - vec2f(t*0.034,0.1));
    var c = U.shade.rgb*(0.16+0.73*sq(b)) + hue(0.68)*lights(p,t,5.4,0.24);
    let count = 2+i32(2.0*U.canvas.w);
    for(var i=0;i<count;i++){
        let f = f32(i);
        let z = (p+U.motion.xy*f*0.019)*(3.25+2.18*f)+vec2f(0.25*t,10.8*f-0.26*t);
        let s = seed(floor(z));
        let spin = t*0.73+s.y*17.0;
        let drift = vec2f(0.22*sin(spin), 0.24*(s.x-0.5));
        let q = turn(fract(z)-0.5-drift,spin*0.72+f)*vec2f(0.82,1.22+1.66*abs(cos(spin)));
        let radius = 0.081 + 0.084*s.x;
        let d = length(q) + 0.29*q.x + 0.029*glow(q.y*49.0)*smoothstep(0.0,0.11,q.x)-radius;
        let edge = (3.4+f*2.7)*pixel();
        let petal = 1.0-smoothstep(-edge,edge,d);
        let l = sat(0.65+q.x*2.6-1.6*abs(q.y));
        c = mix(c,foam(0.6*l)*(0.47+0.51*l),petal*(0.44+0.44*s.y));
    }
    return c;
}
fn sparks(p: vec2f,t: f32) -> vec3f {
    let q = p+vec2f(0.24*sin(4.0*p.y-0.31*t),0.41*t);
    let n = fbm(q*vec2f(2.9,1.7));
    let heat = sat(0.42+0.84*p.y);
    var c = U.shade.rgb*(0.08+heat*0.56) + hue(0.85)*heat*sq(n)*0.45;
    let count = 3+i32(4.0*U.canvas.w);
    for(var i=0;i<count;i++){
        let f = f32(i);
        let z = (p+U.motion.xy*f*0.012)*(5.2+f*4.68)+vec2f(-t*0.51,f*14.1+t*(0.24*f+0.42));
        let s = seed(floor(z));
        let phase = t*1.22+s.x*TAU;
        let offset = vec2f(0.52*(s.x-0.5)+0.084*sin(phase),0.59*(s.y-0.5));
        let v = turn(fract(z)-0.5-offset,-0.36+0.21*sin(phase));
        let d = length(v*vec2f(1.47,0.67));
        let r = 0.016+0.036*s.y;
        let lum = sq(s.y)*(0.61+0.39*cos(phase+f));
        c += foam(0.34)*lum*(glow(d/r)+0.25*sq(glow(d*6.6)))*(0.39+heat);
    }
    return c;
}
// Air escaping through broken shafts of underwater light.
fn blue(p: vec2f,t: f32) -> vec3f {
    let x = (p.x-0.4)/max(0.52,1.64+p.y)-0.018*t;
    let rays = noise(vec2f(31.8*x,0.11*t))*0.43 + noise(vec2f(11.9*x,0.08*t))*0.58;
    let sun = glow(length(p-vec2f(0.36,-0.54))*1.74);
    var c = U.shade.rgb*0.31 + hue(rays)*sun*(0.42+rays);
    let count = 2+i32(2.0*U.canvas.w);
    for(var i=0;i<count;i++){
        let f = f32(i);
        let z = (p+U.motion.xy*f*0.019)*(3.41+4.07*f)+vec2f(0.06*t,21.21*f+0.33*t);
        let s = seed(floor(z));
        let q = fract(z)-0.5-(s-0.5)*0.49-vec2f(0.05*sin(t+s.y*9.0),0.0);
        let r = 0.033+0.128*sq(s.x);
        let d = length(q)-r;
        let lum = sat(0.51-q.y/(r+0.03));
        let w = max(0.008,pixel()*(3.46+f*4.07));
        let spec = glow(length(q+vec2f(r*0.49,r*0.61))*58.2);
        c += foam(0.42)*(0.58*sq(lum)*glow(d/w)+spec)*s.y;
    }
    return c;
}
fn winter(p: vec2f,t: f32) -> vec3f {
    let moon = length(p+vec2f(0.26,0.21));
    var c = hue(0.26)*(0.31+0.62*glow(p.y*3.1));
    c += foam(0.61)*(0.67*mask(moon-0.094)+0.44*glow(moon*5.1));
    for(var i=0;i<4;i++){
        let f = f32(i);
        let u = (p.x+U.motion.x*f*0.02)*(22.1-3.4*f)+2.71*f;
        let seedling = hash(vec2f(floor(u),f));
        let ground = 0.12 + f*0.101 + 0.08*sin(u*0.53+f*2.66);
        let depth = (p.y-ground)/(0.042+0.14*seedling+0.032*f) + 1.0;
        let branch = 0.18*fract(depth*4.6) + depth*0.21;
        let tree = mask(-depth*0.08)*mask((abs(fract(u)-0.5)-branch)*0.052);
        c = mix(c,hue(0.26)*(0.47-0.14*f),max(mask(ground-p.y),tree));
    }
    let count = 2+i32(3.0*U.canvas.w);
    for(var i=0;i<count;i++){
        let f = f32(i);
        let z = (p+U.motion.xy*f*0.012)*(6.41+5.73*f)+vec2f(0.16*t,8.35*f-0.41*t);
        let s = seed(floor(z));
        let q = fract(z)-0.5-(s-0.5)*0.43-vec2f(0.14*sin(t+s.y*6.0),0.0);
        c += foam(0.8)*sq(glow(length(q)/(0.024+0.052*s.x)))*s.y;
    }
    return c;
}
fn scene(p: vec2f,t: f32) -> vec3f {
    switch i32(U.motion.z) {
        case 0: { return meadow(p,t); }
        case 1: { return cherry(p,t); }
        case 2: { return sparks(p,t); }
        case 3: { return blue(p,t); }
        default: { return winter(p,t); }
    }
}
