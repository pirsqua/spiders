// Smoke in the air. The game works out a coarse picture of where it drifts, and
// this adds fine wisps and lets the light fall on it.

struct Haze {
    center: vec2<f32>,
    size: vec2<f32>,
    room: vec2<f32>,
    time: f32,
    strength: f32,
}

@group(2) @binding(0) var<uniform> haze: Haze;
@group(2) @binding(1) var light: texture_2d<f32>;
@group(2) @binding(2) var light_sampler: sampler;
@group(2) @binding(3) var smoke: texture_2d<f32>;
@group(2) @binding(4) var smoke_sampler: sampler;

struct Corner {
    @location(0) world: vec4<f32>,
}

fn scatter(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn cloud(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(scatter(i), scatter(i + vec2(1.0, 0.0)), s.x);
    let high = mix(scatter(i + vec2(0.0, 1.0)), scatter(i + vec2(1.0, 1.0)), s.x);
    return mix(low, high, s.y);
}

@fragment
fn fragment(in: Corner) -> @location(0) vec4<f32> {
    let at = in.world.xy;
    let drift = vec2(haze.time * 0.11, haze.time * -0.05);
    // Bending the coarse picture with noise hides its grid and makes wisps.
    let bend = vec2(cloud(at * 0.9 + drift), cloud(at * 0.9 + 17.0 - drift)) - 0.5;
    let source = (at + bend * 0.9) / haze.room;
    let packed = textureSampleLevel(smoke, smoke_sampler, vec2(source.x + 0.5, 0.5 - source.y), 0.0);
    // Stored as a square root, to keep the thin parts smooth.
    let thick = packed.a * packed.a * 4.0;
    let glow = packed.rgb * packed.rgb * 4.0;
    let wisps = 0.35 + 0.8 * cloud(at * 0.55 + bend * 2.0 + drift) + 0.45 * cloud(at * 1.6 + bend * 3.0 - drift);
    let place = (at - haze.center) / haze.size;
    let falling = textureSampleLevel(light, light_sampler, vec2(place.x + 0.5, 0.5 - place.y), 0.0).rgb;
    // The air shows a weak light well and doesn't turn a strong one into fog. So the
    // background glows around every spider, and an explosion hides nobody.
    let most = max(falling.r, max(falling.g, falling.b));
    let tamed = falling / (1.0 + 0.25 * most);
    // Light in the air is mostly even, and smoke only shows a little in it.
    let lit = tamed * thick * haze.strength * mix(1.0, wisps, 0.45);
    return vec4(lit + glow * wisps, 0.0);
}
