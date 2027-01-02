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

// A number from 0 to 1 for each corner of a grid, always the same one.
fn chance(at: vec2<f32>) -> f32 {
    let grid = vec2<u32>(vec2<i32>(at));
    var x = grid.x * 0x9e3779b9u ^ grid.y * 0x85ebca6bu;
    x = (x ^ (x >> 15u)) * 0xc2b2ae35u;
    x = (x ^ (x >> 13u)) * 0x27d4eb2fu;
    return f32((x ^ (x >> 16u)) >> 8u) / 16777215.0;
}

// Soft hills between those numbers, from -1 to 1.
fn hills(at: vec2<f32>) -> f32 {
    let grid = floor(at);
    let share = at - grid;
    let ease = share * share * (3.0 - 2.0 * share);
    let low = mix(chance(grid), chance(grid + vec2(1.0, 0.0)), ease.x);
    let high = mix(chance(grid + vec2(0.0, 1.0)), chance(grid + vec2(1.0, 1.0)), ease.x);
    return 2.0 * mix(low, high, ease.y) - 1.0;
}

// How far this place is inside of a patch of paint. `place` is where it is in the patch,
// with 1 about as far as it gets. Big lumps, and holes that get more towards the edge,
// like paint that hit a wall hard. It never gets further than 1.4, which is `TORN` in
// `splatter.rs`.
fn inside(place: vec2<f32>, world: vec2<f32>, pattern: f32) -> f32 {
    let at = world + 61.7 * pattern;
    let far = length(place);
    // Turned a little against each other, so that no grid shows.
    let lumps = hills(vec2(at.x * 1.9 + at.y * 0.5, at.y * 1.9 - at.x * 0.5));
    let holes = hills(vec2(at.x * 6.9 - at.y * 3.1, at.y * 6.9 + at.x * 3.1));
    let teeth = hills(vec2(at.x * 11.0 + at.y * 13.0, at.y * 11.0 - at.x * 13.0));
    let torn = smoothstep(0.25, 0.9, far);
    return 1.0 - far + 0.13 * lumps + torn * (0.19 * holes + 0.08 * teeth);
}

@fragment
fn fragment(in: Corner) -> @location(0) vec4<f32> {
    // What one dot of the screen further to the right and one further down is.
    let world_right = dpdx(in.world.xy);
    let world_down = dpdy(in.world.xy);
    let place_right = dpdx(in.lit);
    let place_down = dpdy(in.lit);
    // Paint on a wall: one flat color. Its edge is as sharp as the screen can show it.
    if in.color.a < -1.5 {
        let pattern = -2.0 - in.color.a;
        let here = inside(in.lit, in.world.xy, pattern);
        let steep = abs(inside(in.lit + place_right, in.world.xy + world_right, pattern) - here)
            + abs(inside(in.lit + place_down, in.world.xy + world_down, pattern) - here);
        let cover = clamp(here / max(steep, 0.02) + 0.5, 0.0, 1.0);
        return vec4(in.color.rgb * cover, cover);
    }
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
