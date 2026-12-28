// Lamplight worked out at a vertex. Small GPUs run this instead of walking the
// engine's light lists in every pixel; `lamps.rs` fills the table each frame.

struct Lamplight {
    /// Every nearby lamp's light on a surface that squarely faces it, over pi.
    glow: vec3<f32>,
    /// Where that light comes from on average; shorter when lamps disagree.
    /// A pixel weighs the glow by the cosine between this and its own normal,
    /// which is exact for one lamp.
    toward: vec3<f32>,
}

// The first texel holds the number of lamps. Each lamp then has two: position,
// and color with its inverse square range.
fn lamplight(lamps: texture_2d<f32>, at: vec3<f32>) -> Lamplight {
    var out: Lamplight;
    let count = i32(textureLoad(lamps, vec2(0, 0), 0).x);
    var weight = 0.0;
    for (var i = 0; i < count; i = i + 1) {
        let to_light = textureLoad(lamps, vec2(1 + 2 * i, 0), 0).xyz - at;
        let colour = textureLoad(lamps, vec2(2 + 2 * i, 0), 0);
        let distance_square = max(dot(to_light, to_light), 0.0001);
        let factor = distance_square * colour.w;
        let fade = saturate(1.0 - factor * factor);
        let light = colour.rgb * (fade * fade / distance_square * 0.318309886);
        let bright = light.r + light.g + light.b;
        out.glow += light;
        out.toward += to_light * (inverseSqrt(distance_square) * bright);
        weight += bright;
    }
    out.toward /= max(weight, 0.000001);
    return out;
}
