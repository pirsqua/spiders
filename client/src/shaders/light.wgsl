// One light: strong next to it, and gone at the end of its reach. The shape it
// is drawn with already stops at walls, so that's where the shadows come from.

struct Corner {
    // Distance from the light, as a share of its reach.
    @location(2) away: vec2<f32>,
    @location(4) color: vec4<f32>,
}

@fragment
fn fragment(in: Corner) -> @location(0) vec4<f32> {
    let far = min(dot(in.away, in.away), 1.0);
    let strength = (1.0 - far) * (1.0 - far) / (1.0 + 9.0 * far);
    return vec4(in.color.rgb * strength, 0.0);
}
