// The remaster's output curve (openspec AS.3384; `shoulder.rs`): a pixel
// whose largest channel is at most the knee passes as it is; past it the
// pixel scales as a whole so that channel eases toward 1 without reaching
// it, keeping the hue. Alpha passes as it is.

// The frame before the curve.
@group(0) @binding(0) var source: texture_2d<f32>;

// `shoulder::KNEE`.
const KNEE: f32 = 0.8;

@fragment
fn shoulder(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = textureLoad(source, vec2<i32>(at.xy), 0);
    let c = max(texel.rgb, vec3<f32>(0.0));
    let m = max(c.r, max(c.g, c.b));
    if m <= KNEE {
        return vec4<f32>(c, texel.a);
    }
    let span = 1.0 - KNEE;
    let eased = KNEE + span * (1.0 - exp(-(m - KNEE) / span));
    return vec4<f32>(c * (eased / m), texel.a);
}
