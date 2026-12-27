// What a camera does to the light, before the film (the tone curve) sees it: see lens.rs.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct Lens {
    sun: vec4<f32>,   // where it is on the screen (0 to 1), 1 when before the camera, time
    glare: vec4<f32>, // its colour, how strongly it veils the picture
    look: vec4<f32>,  // darkening of the corners, colour fringe, grain, sharpening
}
@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> lens: Lens;

fn seen(uv: vec2<f32>) -> vec3<f32> { return textureSampleLevel(screen, samp, uv, 0.0).rgb; }
fn weight(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(screen));
    let wide = vec2<f32>(size.x / size.y, 1.0);
    let off = in.uv - 0.5;
    let r2 = dot(off * wide, off * wide);
    // glass bends the colours apart toward the corners
    let split = off * r2 * lens.look.y;
    let here = seen(in.uv);
    var col = vec3<f32>(seen(in.uv + split).r, here.g, seen(in.uv - split).b);
    // sharpen by what differs from the neighbours, in proportion, so glints do not ring
    let px = 1.0 / size;
    let around = 0.25 * (weight(seen(in.uv + vec2<f32>(px.x, 0.0))) + weight(seen(in.uv - vec2<f32>(px.x, 0.0))) + weight(seen(in.uv + vec2<f32>(0.0, px.y))) + weight(seen(in.uv - vec2<f32>(0.0, px.y))));
    let mine = weight(here);
    col *= 1.0 + clamp(lens.look.w * (mine - around) / (mine + around + 0.02), -0.12, 0.12);
    // light of the sun strays about in the lens, as much of it as is not hidden
    if lens.sun.z > 0.0 {
        var open = 0.0;
        for (var i = 0; i < 8; i++) {
            let a = f32(i) * 2.399963;
            let at = lens.sun.xy + vec2<f32>(cos(a), sin(a)) * 0.0045 * sqrt((f32(i) + 0.5) / 8.0) / wide;
            // it still shines in from just outside the picture
            open += smoothstep(4.0, 20.0, weight(seen(clamp(at, px, 1.0 - px)))) + step(0.5, max(abs(at.x - 0.5), abs(at.y - 0.5))) * 0.6;
        }
        let d = length((in.uv - lens.sun.xy) * wide);
        let past = length(max(abs(lens.sun.xy - 0.5) - 0.5, vec2<f32>(0.0)) * wide);
        let veil = 0.05 / (0.05 + d * d * 3.0) + 0.03;
        col += lens.glare.rgb * lens.glare.w * veil * min(open / 8.0, 1.0) * (1.0 - smoothstep(0.0, 0.45, past));
    }
    // corners get less light
    let dark = 1.0 + r2 * lens.look.x;
    col /= dark * dark;
    // grain, finest where it is brightest
    let g = hash(in.position.xy + fract(lens.sun.w * 7.13) * 511.0) + hash(in.position.yx + fract(lens.sun.w * 3.71) * 733.0) - 1.0;
    col *= 1.0 + g * lens.look.z / sqrt(0.15 + weight(col));
    return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
}
