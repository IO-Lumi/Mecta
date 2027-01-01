fn ridge(x: f32, layer: f32) -> f32 {
    let n = fbm(vec2f(2.4*x,layer*5.7));
    return (abs(n-0.42)-0.25)*0.46 + sin(3.0*x+layer)*0.047;
}
// Distant ridgelines sit in denser haze, near ones move faster with the eye.
fn alps(p: vec2f,t: f32) -> vec3f {
    let sun = p - vec2f(-0.33+0.03*cos(t*0.1),-0.2+0.028*sin(t*0.2));
    let sky = 0.21+0.61*smoothstep(-0.48,0.12,p.y);
    var c = hue(sky)*sky + foam(0.13)*glow(length(sun)*6.0)*0.49;
    c += foam(0.78)*mask(length(sun)-0.064);
    for(var i=0;i<5;i++){
        let f = f32(i);
        let x = p.x + U.motion.x*0.024*f;
        let h = ridge(x, f+1.23) - 0.038 + f*0.099 + U.motion.y*0.007*f;
        let fog = 0.7*smoothstep(h,h+0.17,p.y);
        let slope = 0.92-f*0.18;
        let cliff = hue(slope*0.8-0.15) * (0.28+fog) * slope;
        c = mix(c,cliff+0.18*glow(x*3.0+1.0)*foam(0.37)*slope,mask(h-p.y));
    }
    let mist = noise(vec2f(p.x*3.0+t*0.085, p.y*35.0));
    return c + foam(0.2)*sq(mist)*0.14*glow((p.y-0.05)*8.0);
}
fn fjord(p: vec2f,t: f32) -> vec3f {
    let sea = p.y-0.19;
    let ripples = noise(vec2f(p.x*10.0, sea*173.0-t*0.9))-0.5;
    let wet = smoothstep(0.0,0.09,sea);
    let q = vec2f(p.x,0.19 - abs(sea) + ripples*0.075*wet);
    var c = U.shade.rgb*(0.14+0.42*glow((q.y-0.16)*5.0));
    c += lights(q+vec2f(0.0,0.13), t, 19.0, 0.018) * 0.72;
    for(var i=0; i<3; i++){
        let f = f32(i);
        let x = q.x+0.08*t+0.51*f;
        let bend = sin(x*4.6-f-t*0.34+0.45*cos(x*2.7));
        let z = x+q.y*0.11;
        let lum = noise(vec2f(z*47.0,4.0))*0.31 + noise(vec2f(z*12.0,3.8))*0.69;
        let d = q.y + 0.06 + f*0.11 + 0.075*bend+0.022*sin(x*22.0);
        let veil = exp(-abs(d)*8.0) * (1.0-smoothstep(-0.023,0.05,d));
        c += hue(0.3+0.75*lum+0.9*d) * veil * lum * 1.24;
    }
    let hills = ridge(q.x*0.71,2.4)*0.55+0.183-0.072*abs(q.x);
    c = mix(c,U.shade.rgb*0.1,mask(hills-q.y));
    return mix(c,c*0.45+U.light.rgb*0.12*sq(0.52+ripples),wet);
}
// Split sun-facing slopes from cold lee and modulate the falloff with ripples.
fn dunes(p: vec2f,t: f32) -> vec3f {
    var c = hue(0.32)*(0.26+0.52*smoothstep(-0.51,0.12,p.y));
    let sunlight = glow(length(p-vec2f(0.38,-0.23))*4.7);
    c += foam(0.6)*sunlight*0.48;
    for(var i=0;i<4;i++){
        let f = f32(i);
        let x = p.x + U.motion.x*0.03*f;
        let a = x*4.3 + f*2.75;
        let crest = -0.02 + 0.11*f + 0.106*sin(a) - 0.044*sin(2.0*a)-0.024*x;
        let d = p.y - crest;
        let side = sat(0.39+0.67*cos(a)-0.32*cos(2.0*a));
        let wind = 0.5+0.5*cos(134.0*d+3.0*sin(a*1.52)-t*0.87);
        let light = (0.3+0.71*side)*exp(-abs(d)*4.0);
        let sand = hue(0.07+light*0.93)*(0.18+light*0.9)*(1.0-f*0.115);
        c = mix(c,sand+foam(0.22)*side*sq(wind)*0.057*U.canvas.w,mask(-d));
        c += foam(0.30)*0.26*line(d,0.0007)*(1.0-side);
    }
    return c;
}
// Sun through shallow water. Two wave sets interfere, focusing light in seams.
fn lagoon(p: vec2f,t: f32) -> vec3f {
    var q = turn(p,-0.32)*5.1;
    var seams = 0.0;
    for(var i=0; i<3; i++){
        let f = f32(i);
        q += sin(q.yx*1.14 + vec2f(0.31,-0.43)*t + 0.67*f) * 0.57;
        let d = sin(q.x*1.4+t*0.24)+sin(q.y*1.5 - t*0.13);
        seams += (0.22*glow(d*5.4) + 0.20*glow(d*17.0))*smoothstep(-2.2,0.9,d);
        q = vec2f(1.11*q.x-0.63*q.y, 0.63*q.x+1.11*q.y)+0.4;
    }
    let light = glow(length(p-vec2f(-0.44,-0.38))*1.65);
    let sand = fbm(p*3.8 + q*0.05);
    return hue(sand+light-0.35)*(0.22+light*0.44) + foam(light*0.55)*seams*(light+0.24);
}
// Bokeh and a rainy pane. Each tile contributes a freely sliding droplet with
// a refracted image of the city lights, a narrow rim and a fading trail.
fn city(p: vec2f) -> vec3f {
    let a = sin(p.x*11.0+sin(p.y*8.0))+sin(p.y*7.0);
    return hue(0.46+0.32*a) * (0.35 + 0.33*glow((p.y-0.19)*4.1) + 0.12*a);
}
fn rain(p: vec2f,t: f32) -> vec3f {
    var c = city(p)*0.68;
    c += hue(0.25)*lights(p,t,5.1,0.27)+foam(0.8)*lights(p+0.22,t,7.4,0.19);
    for(var i=0;i<3;i++){
        let f = f32(i);
        var q = p*(6.1+f*7.5)*vec2f(1.0,0.53)+f*1.15;
        let s = hash(vec2f(floor(q.x),f+4.0));
        q.y += s*11.0-t*(0.092+s*s*0.38);
        let a = seed(floor(q));
        let z = (fract(q)-0.5+vec2f(0.56,0.33)*(a-0.5))*vec2f(1.0,1.59);
        let r = 0.048+0.086*s;
        let d = length(z)-r;
        let w = pixel()*(6.1+f*7.5);
        let glass = 1.0-smoothstep(-w,w,d);
        let edge = glow(d*38.0);
        let shine = glow(length(z+vec2f(r*0.29,r*0.59))*46.0);
        let trail = glow(z.x*49.0)*smoothstep(0.0,0.28,-z.y)*smoothstep(-0.7,-0.29,z.y);
        let refracted = city(p-z*(1.9+f))*0.84+foam(0.47)*shine*0.79;
        c = mix(c,refracted,glass);
        c += edge*foam(0.66)*0.18 + trail*foam(0.33)*0.09;
    }
    return c;
}
fn scene(p: vec2f,t: f32) -> vec3f {
    switch i32(U.motion.z) {
        case 0: { return alps(p,t); }
        case 1: { return fjord(p,t); }
        case 2: { return dunes(p,t); }
        case 3: { return lagoon(p,t); }
        default: { return rain(p,t); }
    }
}
