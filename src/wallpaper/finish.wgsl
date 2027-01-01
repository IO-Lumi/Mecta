fn paint(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * U.canvas.xy * pixel() - U.motion.xy * 0.034;
    let art = max(scene(p,U.canvas.z),vec3f(0.0));
    // Soft shoulder above display white. A tiny static dither avoids
    // quantization contours on long ramps without temporal noise.
    let top = max(art - 0.73,vec3f(0.0));
    let rgb = min(art,vec3f(0.73)) + 0.27 * top / (0.27 + top);
    let rim = dot(uv - 0.5,uv - 0.5);
    let dark = (rgb + vec3f(0.018,0.023,0.047)) * (1.0 - 0.64*rim);
    let light = vec3f(0.62,0.635,0.665) + 0.46*rgb + 0.14*rim;
    let dither = (hash(floor(uv*U.canvas.xy))-0.5) / 230.0;
    return mix(dark,light,U.motion.w) + dither;
}
