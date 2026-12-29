// The last touch on the finished picture: shockwaves bend it, hard hits split
// its colors for a moment, the corners are a little darker, and bright light is
// tamed so that it fits on a screen.

struct Finish {
    // Middle on screen, radius and strength of each shockwave.
    shocks: array<vec4<f32>, 4>,
    aspect: f32,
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

@fragment
fn fragment(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    var at = uv;
    var bent = 0.0;
    for (var i = 0; i < 4; i++) {
        let shock = finish.shocks[i];
        if shock.w > 0.0 {
            let apart = (uv - shock.xy) * vec2(finish.aspect, 1.0);
            let far = length(apart);
            // A lens in the shape of a ring, thin and steep.
            let near = (far - shock.z) / 0.055;
            let push = shock.w * near * exp(-near * near);
            at -= apart / max(far, 0.0001) * vec2(1.0 / finish.aspect, 1.0) * push;
            bent += abs(push);
        }
    }
    let middle = at - 0.5;
    let apart = middle * (finish.split * dot(middle, middle) * 4.0 + bent * 0.35);
    let red = textureSampleLevel(screen, screen_sampler, at + apart, 0.0).r;
    let green = textureSampleLevel(screen, screen_sampler, at, 0.0).g;
    let blue = textureSampleLevel(screen, screen_sampler, at - apart, 0.0).b;
    let edge = dot(uv - 0.5, uv - 0.5);
    let shade = 1.0 - finish.corners * smoothstep(0.12, 0.62, edge);
    return vec4(tame(vec3(red, green, blue) * shade), 1.0);
}
