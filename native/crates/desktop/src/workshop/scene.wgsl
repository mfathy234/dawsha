// The workshop's blocks: each one is a cube made here from its number, coloured, lit by the sky, the sun and the
// lamps, and shaded where the sun does not reach.

struct Scene {
    lens: mat4x4f,
    sun_lens: mat4x4f,
    sky: vec4f,
    ground: vec4f,
    sun: vec4f,
    // Towards the sun; w is how many lamps there are.
    sun_from: vec4f,
    // Where each lamp is and how far it reaches, then its colour.
    lamps: array<vec4f, 48>,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(1) @binding(0) var shade: texture_depth_2d;
@group(1) @binding(1) var shade_sampler: sampler_comparison;

struct Block {
    @location(0) x: vec4f,
    @location(1) y: vec4f,
    @location(2) z: vec4f,
    @location(3) color: vec4f,
    // How much of the top is left across and deep, and how far it is pushed along each.
    @location(4) top: vec4f,
}

struct Point {
    @builtin(position) position: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) @interpolate(flat) color: vec4f,
    @location(3) in_sun: vec3f,
    @location(4) face: vec2f,
    // Where on its side of the block a spot is, from the middle, and how far the side goes.
    @location(5) spot: vec2f,
    @location(6) @interpolate(flat) half_side: vec2f,
    @location(7) @interpolate(flat) along: vec3f,
    @location(8) @interpolate(flat) up: vec3f,
}

var<private> CORNERS: array<vec3f, 24> = array<vec3f, 24>(
    vec3f(1, 0, 1), vec3f(1, 0, 0), vec3f(1, 1, 0), vec3f(1, 1, 1),
    vec3f(0, 0, 0), vec3f(0, 0, 1), vec3f(0, 1, 1), vec3f(0, 1, 0),
    vec3f(0, 1, 1), vec3f(1, 1, 1), vec3f(1, 1, 0), vec3f(0, 1, 0),
    vec3f(0, 0, 0), vec3f(1, 0, 0), vec3f(1, 0, 1), vec3f(0, 0, 1),
    vec3f(0, 0, 1), vec3f(1, 0, 1), vec3f(1, 1, 1), vec3f(0, 1, 1),
    vec3f(1, 0, 0), vec3f(0, 0, 0), vec3f(0, 1, 0), vec3f(1, 1, 0),
);
var<private> ORDER: array<u32, 6> = array<u32, 6>(0u, 1u, 2u, 0u, 2u, 3u);

fn corner(vertex: u32) -> vec3f {
    return CORNERS[vertex / 6u * 4u + ORDER[vertex % 6u]];
}

fn stand(block: Block, at: vec3f) -> vec3f {
    return vec3f(block.x.w, block.y.w, block.z.w)
        + vec3f(block.x.x, block.y.x, block.z.x) * at.x
        + vec3f(block.x.y, block.y.y, block.z.y) * at.y
        + vec3f(block.x.z, block.y.z, block.z.z) * at.z;
}

// A corner of the block, with the top narrowed or pushed aside as the block asks.
fn shaped(block: Block, at: vec3f) -> vec3f {
    let top = vec2f(0.5) + (at.xz - vec2f(0.5)) * block.top.xy + block.top.zw;
    let moved = select(at.xz, top, at.y > 0.5);
    return vec3f(moved.x, at.y, moved.y);
}

// Which way a side of a narrowed block looks: across three of its corners, turned to the side `plain` is on.
fn slanted(block: Block, side: u32, plain: vec3f) -> vec3f {
    let a = stand(block, shaped(block, CORNERS[side * 4u]));
    let b = stand(block, shaped(block, CORNERS[side * 4u + 1u]));
    let c = stand(block, shaped(block, CORNERS[side * 4u + 2u]));
    let across = cross(b - a, c - a);
    if dot(across, across) < 0.0000001 {
        return plain;
    }
    let way = normalize(across);
    return select(way, -way, dot(way, plain) < 0.0);
}

@vertex
fn block_vertex(@builtin(vertex_index) vertex: u32, block: Block) -> Point {
    let at = corner(vertex);
    let world = stand(block, shaped(block, at));
    let side = vertex / 6u;
    let wide = vec3f(block.x.x, block.y.x, block.z.x);
    let high = vec3f(block.x.y, block.y.y, block.z.y);
    let deep = vec3f(block.x.z, block.y.z, block.z.z);
    var axis = wide;
    var along = deep;
    var up = high;
    var spot = at.zy;
    if side / 2u == 1u {
        axis = high;
        along = wide;
        up = deep;
        spot = at.xz;
    } else if side / 2u == 2u {
        axis = deep;
        along = wide;
        spot = at.xy;
    }
    let away = select(1.0, -1.0, side % 2u == 1u);
    var point: Point;
    point.position = scene.lens * vec4f(world, 1.0);
    point.world = world;
    point.normal = axis / max(length(axis), 0.00001) * away;
    if any(block.top != vec4f(1.0, 1.0, 0.0, 0.0)) {
        point.normal = slanted(block, side, point.normal);
    }
    point.color = block.color;
    let sun = scene.sun_lens * vec4f(world, 1.0);
    point.in_sun = vec3f(sun.x * 0.5 + 0.5, 0.5 - sun.y * 0.5, sun.z);
    point.face = at.xy * 2.0 - 1.0;
    point.half_side = vec2f(length(along), length(up)) * 0.5;
    point.spot = (spot * 2.0 - 1.0) * point.half_side;
    point.along = along / max(length(along), 0.00001);
    point.up = up / max(length(up), 0.00001);
    return point;
}

@vertex
fn shade_vertex(@builtin(vertex_index) vertex: u32, block: Block) -> @builtin(position) vec4f {
    // A block that shines throws no shadow, nor does the ceiling: it is folded away.
    if block.color.w > 0.35 {
        return vec4f(2.0, 2.0, 2.0, 1.0);
    }
    return scene.sun_lens * vec4f(stand(block, shaped(block, corner(vertex))), 1.0);
}

fn sunlit(point: Point) -> f32 {
    let step = 1.0 / f32(textureDimensions(shade).x);
    var sum = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let at = point.in_sun.xy + vec2f(f32(x), f32(y)) * step;
            sum += textureSampleCompareLevel(shade, shade_sampler, at, point.in_sun.z - 0.0012);
        }
    }
    return sum / 9.0;
}

// Bright colours roll off softly, as film does.
fn film(light: vec3f) -> vec3f {
    let into = mat3x3f(0.59719, 0.076, 0.0284, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777);
    let back = mat3x3f(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602);
    let v = into * (light / 0.6);
    let a = v * (v + 0.0245786) - 0.000090537;
    let b = v * (0.983729 * v + 0.432951) + 0.238081;
    return clamp(back * (a / b), vec3f(0.0), vec3f(1.0));
}

fn chance(at: vec2f) -> f32 {
    return fract(sin(dot(at, vec2f(127.1, 311.7))) * 43758.547);
}

fn cloud(at: vec2f) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2f(0.0), vec2f(1.0), fract(at));
    let low = mix(chance(cell), chance(cell + vec2f(1.0, 0.0)), part.x);
    let high = mix(chance(cell + vec2f(0.0, 1.0)), chance(cell + vec2f(1.0, 1.0)), part.x);
    return mix(low, high, part.y);
}

// The grain of wood: long streaks along the longer way of the board, other ones on each.
fn grain(point: Point, pixel: f32) -> f32 {
    let lies = point.half_side.x > point.half_side.y;
    let spot = select(point.spot.yx, point.spot, lies);
    let board = dot(floor(point.world - point.along * point.spot.x - point.up * point.spot.y), vec3f(1.7, 9.2, 4.1));
    let streaks = cloud(vec2f(spot.x * 0.12, spot.y * 2.4) + board) * 0.6
        + cloud(vec2f(spot.x * 0.35, spot.y * 6.0) + board) * 0.4;
    return 1.0 + (streaks - 0.5) * 0.42 * clamp(0.35 / pixel, 0.0, 1.0);
}

// The edges of a block are a little round: there the light meets it from both sides.
fn rounded(point: Point, normal: vec3f, pixel: f32) -> vec3f {
    let least = min(point.half_side.x, point.half_side.y) * 2.0;
    let edge = min(0.55, least * 0.18);
    let shown = clamp(edge / pixel, 0.0, 1.0);
    let bend = clamp(1.0 - (point.half_side - abs(point.spot)) / max(edge, 0.0001), vec2f(0.0), vec2f(1.0));
    let to = sign(point.spot) * bend * bend * 0.75 * shown;
    return normalize(normal + point.along * to.x + point.up * to.y);
}

@fragment
fn block_color(point: Point) -> @location(0) vec4f {
    let pixel = max(max(fwidth(point.spot.x), fwidth(point.spot.y)), 0.0001);
    if point.color.w > 0.5 {
        return vec4f(point.color.rgb, 1.0);
    }
    // What it is made of: 0 plain, 0.1 wood, 0.2 one of many that make a figure, 0.4 the ceiling.
    let made = point.color.w;
    var normal = normalize(point.normal);
    var paint = point.color.rgb;
    if made < 0.15 {
        normal = rounded(point, normal, pixel);
    }
    if made > 0.05 && made < 0.15 {
        paint *= grain(point, pixel);
    }
    var light = mix(scene.ground.rgb, scene.sky.rgb, normal.y * 0.5 + 0.5);
    let facing = max(dot(normal, scene.sun_from.xyz), 0.0);
    if facing > 0.0 {
        light += scene.sun.rgb * facing * sunlit(point);
    }
    for (var i = 0u; i < u32(scene.sun_from.w); i++) {
        let lamp = scene.lamps[i * 2u];
        let to = lamp.xyz - point.world;
        let far = length(to);
        let left = clamp(1.0 - far / lamp.w, 0.0, 1.0);
        light += scene.lamps[i * 2u + 1u].rgb * pow(left, 1.7) * max(dot(normal, to / far), 0.0);
    }
    return vec4f(film(paint * light), 1.0);
}

@fragment
fn clear_color(point: Point) -> @location(0) vec4f {
    if point.color.w > 1.0 {
        let near = clamp(1.0 - length(point.face), 0.0, 1.0);
        return vec4f(point.color.rgb * near * near * (point.color.w - 1.0), 0.0);
    }
    return vec4f(point.color.rgb * point.color.w, point.color.w);
}
