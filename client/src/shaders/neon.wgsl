// Draws the scene. A corner's color is either light of its own, or paint that
// only shows as far as light falls on it.

// The part of the world that the light picture covers.
struct Shine {
    center: vec2<f32>,
    size: vec2<f32>,
}

@group(2) @binding(0) var<uniform> shine: Shine;
@group(2) @binding(1) var light: texture_2d<f32>;
@group(2) @binding(2) var light_sampler: sampler;

struct Corner {
    @location(0) world: vec4<f32>,
    // x: how much it needs light from outside, 0 for a neon tube and 1 for wood.
    // y: which way it faces, as an angle, or 9 for no direction.
    @location(2) lit: vec2<f32>,
    @location(4) color: vec4<f32>,
}

// How far in front of a surface we look for light, in meters. Sides that face
// a light find more of it there than sides that face away.
const AHEAD: f32 = 0.42;

@fragment
fn fragment(in: Corner) -> @location(0) vec4<f32> {
    // Air that a lamp fills with its color: `lit` is the distance from the lamp, as a
    // share of its reach.
    if in.color.a < 0.0 {
        let left = 1.0 - min(dot(in.lit, in.lit), 1.0);
        return vec4(in.color.rgb * left * left, 0.0);
    }
    var at = in.world.xy;
    if in.lit.y < 8.0 {
        at += AHEAD * vec2(cos(in.lit.y), sin(in.lit.y));
    }
    let place = (at - shine.center) / shine.size;
    let falling = textureSampleLevel(light, light_sampler, vec2(place.x + 0.5, 0.5 - place.y), 0.0).rgb;
    // Strong light gets tamed here, and the strongest color wins, or a wall next to
    // a blade would be white and not in the color of the blade.
    let most = max(falling.r, max(falling.g, falling.b));
    let tamed = falling / (1.0 + 0.7 * most);
    let soft = tamed * (0.12 + 0.88 * falling / max(most, 0.0001));
    // Paint covers what's behind it only as far as it's lit. So the edge of a wall
    // keeps its own pale shine in the dark, and next to a lamp it has the color of
    // the lamp and not a mix of both.
    let seen = min(most * 1.6, 1.0);
    let lit = in.lit.x;
    return vec4(in.color.rgb * mix(vec3(1.0), soft, lit), in.color.a * mix(1.0, seen, lit));
}
