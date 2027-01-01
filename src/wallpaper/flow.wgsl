// Parallel strands travelling along two interfering wavefronts.
fn silk(p: vec2f,t: f32) -> vec3f {
    var c = U.shade.rgb*(0.08+0.24*glow(length(p+0.22)*2.15));
    let strands = 8+i32(U.canvas.w*14.0);
    let pitch = 1.0/f32(strands);
    for(var i=0; i<strands; i++){
        let f = f32(i)*pitch;
        let y = 0.25*sin(p.x*3.74+f*2.77+0.31*sin(t*0.31)) - 0.07*cos(t*0.42+f*4.43+p.x*8.0);
        let d = p.y-y-0.66*f+0.38;
        let lit = 0.32+0.65*sq(sin(p.x*2.13+f*1.76-t*0.26));
        let halo = glow(d*22.4)*0.19 + glow(d*6.0)*0.034;
        c += hue(f)*(lit*halo*18.0*pitch + 0.52*lit*line(d,0.0013));
    }
    return c;
}
// Crossing wave trains change the reflection angle of a metallic bath.
fn ripple(p: vec2f,t: f32) -> vec3f {
    var q = vec2f(0.0);
    for(var i=0; i<3; i++){
        let f = f32(i);
        let v = p + turn(vec2f(0.43,0.0),0.32+2.17*f+t*0.062) + U.motion.xy*0.09*f;
        let d = length(v);
        let n = v/max(d,0.016);
        let angle = d*(23.0+f*4.7) - t*(0.9+f*0.4);
        q += sin(angle)*glow(d*1.6)*n;
    }
    let h = dot(q,vec2f(0.61,0.57));
    let wave = 0.33+0.24*cos(3.9*h);
    let highlight = glow((h-0.34)*16.0);
    return hue(0.42+0.54*q.x)*(wave + 0.15*q.y) + foam(0.54)*highlight*0.4;
}
// The gradient of a gyroid implicitly defines a normal, so the two studio
// strip lights slide around each lobe without a costly ray march.
fn chrome(p: vec2f,t: f32) -> vec3f {
    let v = vec3f(turn(p,0.31)*8.56+t*0.13,t*0.16+1.23);
    let a = sin(v);
    let b = cos(v);
    let k = dot(a,b.yzx);
    let n = normalize(b*b.yzx - a*a.zxy + vec3f(0.0001));
    let x = n.x*0.41 - 0.82*n.y + n.z*0.35;
    let glow1 = glow((x-0.5)*16.0);
    let glow2 = glow((x+0.5)*11.0);
    let edge = glow(k*16.0);
    let c = hue(n.z*0.56+0.44)*(0.12+0.44*sq(x)+0.29*glow2);
    return c*(0.54+0.46*sat(k+0.73)) + foam(0.79)*glow1*0.64 + hue(x)*0.45*edge;
}
// First two moving Voronoi sites approximate a meniscus between soap cells.
fn cells(p: vec2f,t: f32) -> vec3f {
    let q = p*4.24;
    let id = floor(q);
    var d = vec2f(4.0);
    var n = vec2f(0.0);
    for(var y=-1;y<2;y++){
        for(var x=-1;x<2;x++){
            let o = vec2f(f32(x),f32(y));
            let s = seed(id+o);
            let z = o + 0.5 + 0.36*sin(s*TAU+t*0.36)-fract(q);
            let r = dot(z,z);
            if(r < d.x){
                d = vec2f(r,d.x);
                n = z;
            }else{
                d.y = min(d.y,r);
            }
        }
    }
    let seam = sqrt(d.y) - sqrt(d.x);
    let sheen = sq(sat(0.47+n.y+0.29*n.x));
    let c = hue(sheen)*(0.12 + 0.81*d.x);
    return c + foam(sheen*0.56)*(0.16+0.84*sheen)*glow(seam*18.0) + hue(sheen)*glow(seam*4.8)*0.22;
}
fn whirl(p: vec2f,t: f32) -> vec3f {
    let q = p-vec2f(0.12,-0.055);
    let r = max(length(q),0.008);
    let x = turn(q,2.1*log(r+0.025)-0.125*t)/r;
    let a = atan2(x.y,x.x)*4.0/PI;
    let lip = fract(a+0.14*sin(9.0*r-t*0.4));
    let spec = pow(lip,8.0);
    let l = 0.5+0.48*sin(x.y*4.3+r*5.0+0.27*t);
    let threads = 0.5 + 0.5*cos(84.0*lip);
    let bands = hue(l)*(0.21+0.48*lip+0.12*threads*spec);
    let aa = smoothstep(0.01,0.18,r);
    return aa*(bands+foam(l)*spec*0.49*l);
}
fn scene(p: vec2f,t: f32) -> vec3f {
    switch i32(U.motion.z) {
        case 0: { return silk(p,t); }
        case 1: { return ripple(p,t); }
        case 2: { return chrome(p,t); }
        case 3: { return cells(p,t); }
        default: { return whirl(p,t); }
    }
}
