// The last touch on the finished picture: hard hits split its colors for a
// moment, the corners are a little darker, bright light is tamed so that it fits
// on a screen, and a little grain keeps soft light free of stripes.

struct Finish {
    // How far red and blue slide apart.
    split: f32,
    corners: f32,
    time: f32,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var<uniform> finish: Finish;

// The curve that film uses: the brighter a light, the closer to white. It's the
// one Bevy calls AcesFitted, by Stephen Hill. Bevy's own takes away any color
// below zero first, and `Ink::pure` needs those for clean greens and blues.
fn tame(light: vec3<f32>) -> vec3<f32> {
    let film = max(vec3(
        dot(light, vec3(0.59719, 0.35458, 0.04823)),
        dot(light, vec3(0.07600, 0.90834, 0.01566)),
        dot(light, vec3(0.02840, 0.13383, 0.83777)),
    ), vec3(0.0));
    let a = film * (film + 0.0245786) - 0.000090537;
    let b = film * (0.983729 * film + 0.4329510) + 0.238081;
    let c = a / b;
    return saturate(vec3(
        dot(c, vec3(1.60475, -0.53108, -0.07367)),
        dot(c, vec3(-0.10208, 1.10813, -0.00605)),
        dot(c, vec3(-0.00327, -0.07276, 1.07602)),
    ));
}

// A number from 0 to 1 for each dot of the screen, spread out evenly.
fn grain(dot_at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(dot_at, vec2(0.06711056, 0.00583715))));
}

@fragment
fn fragment(@builtin(position) dot_at: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let middle = uv - 0.5;
    let far = dot(middle, middle);
    let apart = middle * finish.split * far * 4.0;
    let red = textureSampleLevel(screen, screen_sampler, uv + apart, 0.0).r;
    let green = textureSampleLevel(screen, screen_sampler, uv, 0.0).g;
    let blue = textureSampleLevel(screen, screen_sampler, uv - apart, 0.0).b;
    let shade = 1.0 - finish.corners * smoothstep(0.12, 0.62, far);
    let color = tame(vec3(red, green, blue) * shade);
    // A screen only has 256 steps from black to white, and in the dark you'd see
    // each of them as a stripe. Half a step up or down blurs them. The steps are
    // even for the eye and not for the light, hence the way there and back.
    let steps = pow(color, vec3(1.0 / 2.2)) + (grain(dot_at.xy) - 0.5) / 255.0;
    return vec4(pow(max(steps, vec3(0.0)), vec3(2.2)), 1.0);
}
