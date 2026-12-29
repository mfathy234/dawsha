// Puts the finished picture on the page.

struct Page {
    // The picture's width and height, the radius of its corners, and 1 when the window wants plain numbers.
    size: vec4f,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;
@group(0) @binding(2) var<uniform> page: Page;

struct Point {
    @builtin(position) position: vec4f,
    @location(0) at: vec2f,
}

@vertex
fn page_vertex(@builtin(vertex_index) vertex: u32) -> Point {
    let at = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    var point: Point;
    point.position = vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    point.at = at;
    return point;
}

fn plain(light: vec3f) -> vec3f {
    let low = light * 12.92;
    let high = 1.055 * pow(max(light, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055;
    return select(high, low, light <= vec3f(0.0031308));
}

@fragment
fn page_color(point: Point) -> @location(0) vec4f {
    var color = textureSampleLevel(picture, picture_sampler, point.at, 0.0);
    if page.size.w > 0.5 {
        let part = max(color.a, 0.004);
        color = select(vec4f(plain(color.rgb), color.a), vec4f(plain(color.rgb / part) * color.a, color.a), color.a > 0.004);
    }
    let half_size = page.size.xy * 0.5;
    let out = abs(point.at * page.size.xy - half_size) - half_size + page.size.z;
    let edge = length(max(out, vec2f(0.0))) + min(max(out.x, out.y), 0.0) - page.size.z;
    return color * select(1.0, clamp(0.5 - edge, 0.0, 1.0), page.size.z > 0.0);
}
