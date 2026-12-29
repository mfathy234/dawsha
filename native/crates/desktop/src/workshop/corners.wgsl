// How much of the open room each spot sees: corners, and the places where things meet, get a soft shadow.

struct Page {
    size: vec4f,
    // Near, far, the height of the lens at one step away, and its width over its height.
    lens: vec4f,
}

@group(0) @binding(0) var depth: texture_depth_multisampled_2d;
@group(0) @binding(1) var<uniform> page: Page;

const TAPS: i32 = 14;
const REACH: f32 = 8.0;

@vertex
fn corner_vertex(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let at = vec2f(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    return vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
}

// The place before the eye that a pixel shows; its z is how far away it is.
fn place(pixel: vec2i) -> vec3f {
    let size = vec2i(textureDimensions(depth));
    let at = clamp(pixel, vec2i(0), size - 1);
    let deep = textureLoad(depth, at, 0);
    let away = page.lens.x * page.lens.y / (page.lens.y - deep * (page.lens.y - page.lens.x));
    let flat = (vec2f(at) + 0.5) / vec2f(size) * 2.0 - 1.0;
    return vec3f(flat.x * page.lens.z * page.lens.w * away, -flat.y * page.lens.z * away, away);
}

fn shorter(a: vec3f, b: vec3f) -> vec3f {
    return select(b, a, abs(a.z) < abs(b.z));
}

@fragment
fn corner_color(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(position.xy * 2.0);
    let here = place(pixel);
    if here.z > page.lens.y * 0.98 {
        return vec4f(1.0);
    }
    let across = shorter(place(pixel + vec2i(1, 0)) - here, here - place(pixel - vec2i(1, 0)));
    let down = shorter(place(pixel + vec2i(0, 1)) - here, here - place(pixel - vec2i(0, 1)));
    var normal = normalize(cross(across, down));
    if dot(normal, here) > 0.0 {
        normal = -normal;
    }
    let height = f32(textureDimensions(depth).y);
    let wide = clamp(REACH / (here.z * page.lens.z) * height * 0.5, 3.0, height * 0.16);
    let cell = vec2i(position.xy) & vec2i(3);
    let start = f32((cell.x * 5 + cell.y * 7) % 16) / 16.0;
    var shut = 0.0;
    for (var i = 0; i < TAPS; i++) {
        let part = (f32(i) + 0.5 + start * 0.5) / f32(TAPS);
        let angle = (f32(i) * 2.4) + start * 6.2832;
        let to = vec2f(cos(angle), sin(angle)) * wide * part;
        let way = place(pixel + vec2i(to)) - here;
        let far = length(way);
        shut += max(dot(normal, way) / max(far, 0.001) - 0.12, 0.0) * max(1.0 - far / REACH, 0.0);
    }
    return vec4f(clamp(1.0 - shut / f32(TAPS) * 2.6, 0.25, 1.0));
}
