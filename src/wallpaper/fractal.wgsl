// Smooth escape potential and minimum distance to an orbit trap.
fn julia(p: vec2f,t: f32) -> vec3f {
    var z = turn(p,0.4 + t*0.042)*1.58 + vec2f(0.32,-0.18);
    let seed_point = vec2f(-0.787+0.028*sin(t*0.21),0.151+0.023*cos(t*0.14));
    var orbit = 4.0;
    var age = 0.0;
    let limit = 12+i32(31.0*U.canvas.w);
    for(var i=0;i<limit;i++){
        let r = dot(z,z);
        if(r>12.0){ break; }
        orbit = min(orbit,abs(r-0.36));
        z = vec2f(z.x*z.x-z.y*z.y, 2.0*z.x*z.y)+seed_point;
        age += 1.0;
    }
    let phase = age-log2(max(log2(max(dot(z,z),1.0)),1.0));
    let h = smoothstep(0.0,19.0,phase);
    let vein = glow(orbit*33.0);
    let ridge = 0.5+0.5*sin(phase*0.81);
    return hue(ridge)*(0.18+0.62*h)*(0.56+0.44*ridge)+foam(0.3)*vein*0.31;
}
// Recursive wedge folding through an animated mirrored hexagon.
fn crystal(p: vec2f,t: f32) -> vec3f {
    let v = turn(p,t*0.05);
    let theta = atan2(v.y,v.x+0.00001);
    let angle = abs(fract(3.0*theta/PI+0.5)-0.5)*PI/3.0;
    var q = vec2f(cos(angle),sin(angle))*length(p)*2.1;
    var c = U.shade.rgb*0.17;
    var weight = 0.56;
    let count = 3+i32(U.canvas.w*4.0);
    for(var i=0;i<count;i++){
        let f = f32(i);
        q = abs(turn(q,0.66+0.12*sin(t*0.18)))*1.44-vec2f(0.64,0.43);
        let b = abs(q);
        let d = max(b.x*0.866+b.y*0.5,b.y)-0.41;
        let faceted = sq(sat(0.52+q.y*0.8));
        c += weight*(hue(faceted)*(0.2+0.51*faceted)*glow(d*6.0) + foam(0.4)*glow(d*62.0));
        weight *= 0.73;
    }
    return c;
}
// Triangular subdivision by reflecting through barycentric midpoints.
fn delta(p: vec2f,t: f32) -> vec3f {
    let z = turn(p,0.13+0.042*sin(0.23*t))*0.85;
    let uv = vec2f(z.x + z.y*0.57735,z.y*1.1547)+vec2f(0.52,0.71);
    var q = fract(uv);
    if(q.x>q.y){q=vec2f(1.0)-q;}
    var w = vec3f(1.0-q.y,q.x,q.y-q.x);
    var c = hue(0.32)*0.18;
    var scale = 1.0;
    let count = 4+i32(U.canvas.w*4.0);
    for(var i=0;i<count;i++){
        let f = f32(i);
        let m = max(max(w.x,w.y),w.z);
        let near = min(min(w.x,w.y),w.z);
        let light = 0.47+0.49*sin(2.45*f-t*0.43+z.x*3.28);
        let facet = max(w.x-w.y,w.z-w.x);
        c += hue(light)*scale*(0.19+facet*0.56)+foam(0.38)*glow(near*49.0)*scale*0.41;
        if(m < 0.5){break;}
        w = w*2.0 - step(vec3f(0.5), w);
        scale *= 0.67;
    }
    return c;
}
fn atlas(p: vec2f,t: f32) -> vec3f {
    let q = turn(p,0.33)*1.52;
    let d = fbm(q + 0.32*fbm(q*2.8+0.062*t) - vec2f(4.73,0.04*t));
    let contour = d*(8.0+9.0*U.canvas.w);
    let f = fract(contour);
    let spec = glow((f-0.5)*19.0);
    let major = glow((fract((contour+1.5)/4.0)-0.5)*37.0);
    let l = hue(d*1.91-0.32);
    return l*(0.15+0.46*d + 0.12*f) + foam(0.34)*0.34*spec + l*0.33*major;
}
// Inversion in successively smaller circles. The accumulated scale converts
// signed distances back to screen space for the bevel.
fn pearl(p: vec2f,t: f32) -> vec3f {
    var z = turn(p,0.08*t)*1.68 + vec2f(0.43,0.08*sin(t*0.27));
    var s = 1.0;
    var color = U.shade.rgb*0.13;
    let count = 4+i32(U.canvas.w*3.0);
    for(var i=0;i<count;i++){
        z = fract(z+0.5)-0.5;
        let r = length(z);
        let d = r - 0.345;
        let x = sat(0.5+0.73*z.x-0.46*z.y);
        let col = hue(x);
        let gloss = sq(sat(0.5-1.42*z.y-0.45*z.x));
        let face = col*(0.12+0.48*x + gloss*0.38);
        color += 0.24*col*glow(d*18.0);
        color += foam(0.32)*gloss*0.57*glow(d*64.0);
        if(d<=0.0){
            color += face;
            break;
        }
        let k = 0.56/max(dot(z,z),0.01);
        z = z*k + vec2f(0.07*sin(t*0.21),0.2);
        s *= k;
        if(pixel()*s>0.38){break;}
    }
    return color;
}
fn scene(p: vec2f,t: f32) -> vec3f {
    switch i32(U.motion.z) {
        case 0: { return julia(p,t); }
        case 1: { return crystal(p,t); }
        case 2: { return delta(p,t); }
        case 3: { return atlas(p,t); }
        default: { return pearl(p,t); }
    }
}
