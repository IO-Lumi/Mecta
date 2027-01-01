// Reflected light in overlapping sheets of satin. The occlusion is asymmetric
// on opposite sides of the fold, like a crease catching light from behind.
fn satin(p: vec2f, t: f32) -> vec3f {
    let q = turn(p,-0.37 + 0.03*sin(t*0.3));
    var c = hue(0.32) * (0.10 + 0.4*glow(length(p+0.4)*2.1));
    for(var i=0; i<4; i++){
        let f = f32(i);
        let x = q.x+0.11*sin(t*0.36+f);
        let h = (0.18 + f*0.038)*sin(x*3.2 + 0.52*f + 0.22*sin(t*0.25));
        let d = q.y - h - 0.27*f + 0.41;
        let l = 0.5 + 0.5*cos(3.3*x+f*0.68);
        let col = hue(0.33+0.62*sin(x*2.7+f));
        c *= 1.0 - 0.50*glow(d*14.0);
        let fabric = col * (0.18 + (0.78 - 0.5*l)*glow(d*7.0) + 0.39*l*glow((d-0.18)*9.0));
        c = mix(c,fabric,0.92*mask(-d));
        c += foam(l*0.6) * ((0.04+0.32*l)*line(d,0.0007) + 0.12*l*glow(d*65.0));
    }
    return c;
}
// Circular cut-outs in vellum, pivoting in opposite directions.
fn eclipse(p: vec2f,t: f32) -> vec3f {
    let q = p - vec2f(0.24,-0.08);
    let axis = turn(vec2f(0.11,0),t*0.18-0.9);
    var c = hue(0.08)*(0.08+0.42*glow(length(p+0.32)*1.8));
    for(var i=0; i<5; i++){
        let f = f32(i);
        let z = q + turn(axis,0.68*f) + U.motion.xy * f*0.012;
        let r = length(z);
        let d = r - (0.66 - f*0.115);
        let lit = sat(0.42-dot(z,vec2f(0.65,0.35))/max(r,0.01));
        let color = hue(lit*0.65+0.045*f);
        c += color*0.10*glow(d*15.0);
        c = mix(c,color*(0.14+0.6*lit),mask(d)*0.82);
        c *= 1.0 - 0.58*glow((d+0.05)*10.0);
        c += (0.1+0.42*lit)*foam(lit)*line(d,0.001) + color*0.11*glow(d*37.0);
    }
    return c;
}
// Dye submerged in water. Nested turbulence steers three soft concentrations.
fn haze(p: vec2f,t: f32) -> vec3f {
    let h = fbm(p*1.7 + vec2f(t*0.052,42.4));
    let s = fbm(p*2.25 + vec2f(h,t*0.039));
    let q = p + vec2f(h-0.5,s-0.5)*0.75;
    let a = glow(length(q+vec2f(0.4,0.16))*2.4);
    let b = glow(length(q-vec2f(0.43,0.18))*2.6);
    let c = glow((s-0.5+q.y*0.7)*5.0);
    return (U.light.rgb*a + U.shade.rgb*b)*s*1.52 + hue(h)*c*a*0.34;
}
// Pleated glass with a moving stripe of sunlight.
fn prism(p: vec2f,t: f32) -> vec3f {
    let z = turn(p,0.57+0.075*cos(t*0.23));
    let w = 4.9+0.66*sin(t*0.26);
    let u = (z.x+0.05)*w;
    let f = fract(u);
    let d = abs(f-0.5);
    let x = floor(u) + 0.50 + sin(f*PI + 1.2)*0.9;
    let y = z.y - 0.07*x + 0.12*sin(t*0.26);
    let a = glow(y*4.4);
    let b = glow((y+0.22)*6.8);
    let base = hue(0.5+0.42*sin(x*0.65+1.3));
    let c = base*(0.15+0.52*a+0.2*b) + foam(0.63)*0.32*glow((abs(y)-0.07)*52.0);
    return c * (0.37+0.71*sq(f)) + base*0.24*glow((d-0.5)*21.0);
}
// Defocused carmine, frosted discs and an ellipse like a hand-blown glass edge.
fn opal(p: vec2f,t: f32) -> vec3f {
    var c = U.shade.rgb * (0.16 + 0.45*glow(length(p-vec2f(-0.2,0.3))*2.3));
    for(var i=0;i<3;i++){
        let f = f32(i);
        let axis = t*0.22 + f*2.17;
        let center = vec2f(cos(axis),sin(axis))*0.075+vec2f(-0.51+0.48*f,-0.24+0.22*f);
        let q = turn(p-center-U.motion.xy*(0.07*f),0.74);
        let z = q*vec2f(1.84,3.8);
        let d = length(z) - 1.0;
        let spec = sat(-z.y + z.x*0.2);
        let l = sat(0.6-q.x + 0.47*sin(t*0.32+f));
        c *= 1.0 - 0.38*glow((d-0.13)*6.4);
        c = mix(c,hue(l)*(0.18 + 0.61*l),0.66*mask(d*0.29));
        c += hue(l)*(glow((d+0.13)*3.2)*0.34);
        c += foam(spec)*sq(spec)*(0.43*glow(d*22.0) + 0.19*line(d*0.3,0.0008));
    }
    return c;
}
fn scene(p: vec2f,t: f32) -> vec3f {
    switch i32(U.motion.z) {
        case 0: { return satin(p,t); }
        case 1: { return eclipse(p,t); }
        case 2: { return haze(p,t); }
        case 3: { return prism(p,t); }
        default: { return opal(p,t); }
    }
}
