// Smooths edges and maps light to the screen in one pass for slow graphics
// chips. The engine takes a pass for each, and a tile-based chip has to move the
// whole picture out to memory and back for every pass.
import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var tony: texture_3d<f32>;
@group(0) @binding(2) var tony_sampler: sampler;

// Least contrast that counts as an edge, as in the engine's pass.
const LEAST: f32 = 0.0312;
const RELATIVE: f32 = 0.125;

// The table's own coordinates. Averaging here instead of in light keeps one
// bright highlight from swallowing its whole edge.
fn compressed(at: vec2<i32>) -> vec3<f32> {
    let light = textureLoad(picture, at, 0).rgb;
    return light / (light + 1.0);
}

fn brightness(color: vec3<f32>) -> f32 {
    return sqrt(dot(color, vec3(0.299, 0.587, 0.114)));
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let at = vec2<i32>(in.position.xy);
    let color = smoothed(at, in.position.xy);
    let size = f32(textureDimensions(tony).x);
    let mapped = textureSampleLevel(tony, tony_sampler, color * ((size - 1.0) / size) + 0.5 / size, 0.0).rgb;
    // Half a screen step of noise hides bands. The screen's curve is close to a
    // square root, so scale the step by its slope.
    let noise = fract(dot(vec2(171.0, 231.0), in.position.xy) / vec3(103.0, 71.0, 97.0)) - 0.5;
    return vec4(max(mapped + noise * sqrt(mapped) * (2.2 / 255.0), vec3(0.0)), 1.0);
}

fn smoothed(at: vec2<i32>, center: vec2<f32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(picture)) - 1;
    let middle = compressed(at);
    // Smooth the picture's rim too little rather than read outside it.
    if (any(at < vec2(1)) || any(at >= size)) {
        return middle;
    }
    let corners = vec4(
        brightness(compressed(at + vec2(-1, -1))),
        brightness(compressed(at + vec2(1, -1))),
        brightness(compressed(at + vec2(-1, 1))),
        brightness(compressed(at + vec2(1, 1))),
    );
    let m = brightness(middle);
    let least = min(m, min(min(corners.x, corners.y), min(corners.z, corners.w)));
    let most = max(m, max(max(corners.x, corners.y), max(corners.z, corners.w)));
    if (most - least < max(LEAST, most * RELATIVE)) {
        return middle;
    }
    // Across the brightness gradient, so along the edge.
    var along = vec2(
        (corners.z + corners.w) - (corners.x + corners.y),
        (corners.x + corners.z) - (corners.y + corners.w),
    );
    let level = max(dot(corners, vec4(0.03125)), 0.0078125);
    along = clamp(along / (min(abs(along.x), abs(along.y)) + level), vec2(-8.0), vec2(8.0));
    let near = pair(center, along * 0.1666667, size);
    let wide = near * 0.5 + pair(center, along * 0.5, size) * 0.5;
    let result = brightness(wide);
    // The far pair crossed into something else.
    return select(wide, near, result < least || result > most);
}

fn pair(at: vec2<f32>, offset: vec2<f32>, size: vec2<i32>) -> vec3<f32> {
    return (blended(at + offset, size) + blended(at - offset, size)) * 0.5;
}

fn blended(at: vec2<f32>, size: vec2<i32>) -> vec3<f32> {
    let corner = at - 0.5;
    let first = floor(corner);
    let part = corner - first;
    let low = clamp(vec2<i32>(first), vec2(0), size);
    let high = min(low + 1, size);
    return mix(
        mix(compressed(low), compressed(vec2(high.x, low.y)), part.x),
        mix(compressed(vec2(low.x, high.y)), compressed(high), part.x),
        part.y,
    );
}
