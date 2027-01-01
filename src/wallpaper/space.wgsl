fn sky(p: vec2f,t: f32) -> vec3f {
    let a = lights(p,t,16.3,0.023);
    let b = lights(p-0.31-U.motion.xy*0.02,t,32.0,0.031);
    return foam(0.74)*(a+0.51*b*U.canvas.w) + U.shade.rgb*0.094;
}
// Ringed gas planet with the rear half of its orbital plane occulted by the
// sphere. Rotating light source, banding in local spherical coordinates.
fn orbit(p: vec2f,t: f32) -> vec3f {
    let q = turn(p-vec2f(0.16,0.08),0.38+0.027*sin(t*0.19));
    let radius = 0.294;
    let d = length(q)-radius;
    let z = sqrt(max(0.0,1.0-dot(q,q)/sq(radius)));
    let n = vec3f(q/radius,z);
    let star = normalize(vec3f(-0.74,-0.52+0.12*sin(t*0.27),-0.12));
    let lit = sat(dot(n,star));
    let gas = fbm(vec2f(n.x*1.7+t*0.074,n.y*16.0));
    let body = hue(0.2+0.78*gas)*((0.8+0.3*gas)*sqrt(lit)+0.097);
    let horizon = sat(dot(star.xy,q)*3.3+0.25);
    let light = hue(horizon)*horizon;
    var c = sky(p,t) + light*glow(d*8.6)*0.46;
    c = mix(c,body,mask(d));
    c += foam(0.48)*horizon*(glow(d*144.0)*0.62+glow(d*42.0)*0.33);
    let r = length(q*vec2f(1.0,3.98));
    let rings = smoothstep(0.35,0.39,r)*(1.0-smoothstep(0.58,0.596,r));
    let shadow = smoothstep(-0.35,0.29,-q.x);
    let fiber = 0.47+0.22*sin(91.0*r)+0.16*sin(438.2*r)*U.canvas.w;
    let visible_ring = max(mask(d*-1.0),smoothstep(-0.008,0.008,q.y));
    let shine = fiber*(0.39+0.51*shadow)+0.24*line(r-0.61,0.001);
    return mix(c,foam(0.22)*shine,rings*visible_ring);
}
fn galaxy(p: vec2f,t: f32) -> vec3f {
    let q = turn(p-vec2f(-0.08,0.04),0.47)*vec2f(1.0,1.97);
    let r = length(q);
    let x = turn(q,4.7*log(max(r,0.088)+0.2)-t*0.069);
    let gas = fbm(x*6.3+vec2f(1.22));
    let arm = glow((x.y+0.025*(gas-0.5))*7.5/(0.44+r));
    let disk = glow(r*2.35);
    let dust = lights(q,t,39.8,0.098);
    let center = foam(0.76)*glow(r*13.9);
    let c = hue(arm*0.48+gas*0.85)*sq(gas+0.28)*(0.47+arm)*disk;
    return sky(p,t) + c + center + foam(0.4)*dust*(arm+0.72)*disk*1.26;
}
// Coronal streamers are sampled along the angle's unit vector. Unlike polar
// textures there is no seam where the angle wraps back from pi.
fn corona(p: vec2f,t: f32) -> vec3f {
    let q = p+vec2f(0.21,-0.05);
    let r = max(length(q),0.0001);
    let d = r - 0.246;
    let u = q/r;
    let flare = turn(vec2f(0.28,-0.96),0.38*sin(t*0.15));
    let v = sq(sat(dot(u,flare)));
    let ray = fbm(turn(u,t*0.042)*7.0 + 2.4*r);
    let sun = glow(d*(7.7-2.7*ray));
    let fire = hue(ray+0.35*v)*(0.45+sq(ray))*sun;
    let ring = foam(0.47)*glow(d*114.0)*(0.28+0.94*v);
    let core = U.shade.rgb*(0.028+0.11*glow((d+0.02)*33.0));
    let b = mix(sky(p,t)+fire,core,mask(d));
    let flash = glow(length(q-0.249*flare)*19.0);
    return b+ring+foam(0.48)*flash*1.21;
}
fn nebula(p: vec2f,t: f32) -> vec3f {
    let q = turn(p,0.44)*2.1;
    let dust = fbm(q*1.34+t*0.023);
    let n = vec2f(dust, fbm(q + 3.17 + dust*0.42 - t*0.03));
    let clouds = fbm(q + n*1.47);
    let seam = 0.21*q.y + clouds - 0.45;
    let haze = glow(seam*5.96);
    let carbon = hue(dust)*haze*(0.1+0.74*dust);
    let mist = foam(0.38)*glow((seam-0.12)*22.0)*sq(n.y)*0.79;
    return sky(p,t) + carbon + mist + hue(1.0-n.y)*sq(haze)*lights(p,t,5.4,0.068)*1.43;
}
fn meteors(p: vec2f,t: f32) -> vec3f {
    let q = turn(p,0.63);
    var c = sky(p,t) + hue(0.16)*glow((q.y+0.2)*2.76)*0.36;
    for(var i=0;i<3;i++){
        let f = f32(i);
        let z = q*vec2f(0.74+f*0.54,4.1+3.4*f)+vec2f(t*(0.21+0.12*f),f*3.47);
        let rnd = seed(floor(z));
        let local = fract(z) - vec2f(0.23+rnd.x*0.25,0.18+0.62*rnd.y);
        let w = max(0.006+0.003*rnd.x,pixel()*(3.4+3.1*f));
        let tail = glow(local.y/w)*exp(-abs(local.x)*8.0)*smoothstep(-0.008,0.012,local.x);
        let spark = glow(length(local*vec2f(5.2,1.0))*37.0);
        let dust = glow(local.y*16.0)*glow(local.x*7.0);
        c += hue(rnd.x)*(0.15*dust+tail)*rnd.y+foam(0.84)*spark;
    }
    return c;
}
fn scene(p: vec2f,t: f32) -> vec3f {
    switch i32(U.motion.z) {
        case 0: { return orbit(p,t); }
        case 1: { return galaxy(p,t); }
        case 2: { return corona(p,t); }
        case 3: { return nebula(p,t); }
        default: { return meteors(p,t); }
    }
}
