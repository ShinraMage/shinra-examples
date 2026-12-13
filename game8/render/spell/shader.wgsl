// Every sprite is a quad around its centre; `uv.x` picks what is cut out of it:
//   0 cat   1 ghost with its symbol above   2 heart   3 a symbol alone

@group(0) @binding(0) var<uniform> view: View;

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) tint: vec4<f32>,
    @location(1) p: vec2<f32>,
    @location(2) @interpolate(flat) shape: f32,
    @location(3) @interpolate(flat) symbol: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32, inst: SpriteInstance) -> VsOut {
    var corner = array<vec2<f32>, 6>(
        vec2<f32>(-0.5, -0.5), vec2<f32>( 0.5, -0.5), vec2<f32>( 0.5,  0.5),
        vec2<f32>(-0.5, -0.5), vec2<f32>( 0.5,  0.5), vec2<f32>(-0.5,  0.5),
    );
    let c = corner[vi];
    let world = inst.pos + c * inst.size;
    var o: VsOut;
    o.clip = vec4<f32>((world.x - view.cx) / max(view.half_w, 0.0001),
                       (world.y - view.cy) / max(view.half_h, 0.0001), 0.0, 1.0);
    o.tint = inst.tint;
    o.p = c;
    o.shape = inst.uv.x;
    o.symbol = inst.uv.y;
    return o;
}

fn segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0.0, 1.0));
}

// Distance to a symbol drawn in the box -0.5..0.5, y up.
fn symbol_distance(p: vec2<f32>, s: f32) -> f32 {
    if s < 1.5 { return segment(p, vec2<f32>(-0.4, 0.0), vec2<f32>(0.4, 0.0)); }
    if s < 2.5 { return segment(p, vec2<f32>(0.0, -0.4), vec2<f32>(0.0, 0.4)); }
    if s < 3.5 {
        return min(segment(p, vec2<f32>(-0.35, 0.3), vec2<f32>(0.0, -0.3)),
                   segment(p, vec2<f32>(0.0, -0.3), vec2<f32>(0.35, 0.3)));
    }
    if s < 4.5 {
        return min(segment(p, vec2<f32>(-0.35, -0.3), vec2<f32>(0.0, 0.3)),
                   segment(p, vec2<f32>(0.0, 0.3), vec2<f32>(0.35, -0.3)));
    }
    return min(min(segment(p, vec2<f32>(0.12, 0.42), vec2<f32>(-0.2, -0.02)),
                   segment(p, vec2<f32>(-0.2, -0.02), vec2<f32>(0.2, 0.02))),
               segment(p, vec2<f32>(0.2, 0.02), vec2<f32>(-0.12, -0.42)));
}

fn disc(p: vec2<f32>, at: vec2<f32>, r: f32) -> bool {
    return length(p - at) < r;
}

@fragment
fn fs_main(i: VsOut) -> @location(0) vec4<f32> {
    let p = i.p;
    var c = i.tint.rgb;
    var on = false;

    if i.shape < 0.5 {
        // Cat: a head, two ears, eyes.
        let ear = p.y > 0.05 && p.y < 0.45 && abs(abs(p.x) - 0.22) < (0.45 - p.y) * 0.45;
        on = disc(p, vec2<f32>(0.0, -0.08), 0.34) || ear;
        if disc(vec2<f32>(abs(p.x), p.y), vec2<f32>(0.13, -0.02), 0.06) { c = vec3<f32>(0.05, 0.05, 0.08); }
    } else if i.shape < 1.5 {
        // The quad is taller than wide: the symbol on top, the ghost below.
        let top = vec2<f32>(p.x, (p.y - 0.29) * 1.5);
        let body = vec2<f32>(p.x, (p.y + 0.17) * 1.5);
        let hem = -0.36 + 0.06 * sin(p.x * 30.0);
        let head = disc(body, vec2<f32>(0.0, 0.08), 0.34);
        let skirt = abs(body.x) < 0.34 && body.y <= 0.08 && body.y > hem;
        if head || skirt {
            on = true;
            c = vec3<f32>(0.86, 0.90, 1.0);
            if disc(vec2<f32>(abs(body.x), body.y), vec2<f32>(0.12, 0.10), 0.06) { c = vec3<f32>(0.08, 0.06, 0.16); }
        } else {
            on = symbol_distance(top, i.symbol) < 0.09;
        }
    } else if i.shape < 2.5 {
        let q = vec2<f32>(abs(p.x), p.y);
        on = disc(q, vec2<f32>(0.18, 0.12), 0.22) || (p.y < 0.12 && p.y > -0.38 && q.x < (p.y + 0.38) * 0.76);
    } else {
        on = symbol_distance(p, i.symbol) < 0.045;
    }

    if !on {
        discard;
    }
    return vec4<f32>(c, i.tint.a);
}
