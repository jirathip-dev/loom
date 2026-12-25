@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var sky: texture_2d<f32>;
@group(0) @binding(2) var front: texture_2d<f32>;
@group(0) @binding(3) var depth: texture_depth_2d;
@group(0) @binding(4) var soft: texture_2d<f32>;
@group(0) @binding(5) var soft_sky: texture_2d<f32>;
@group(0) @binding(6) var soft_front: texture_2d<f32>;
@group(0) @binding(7) var weights: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) at: vec4<f32>) -> Shares {
    let pixel = vec2<i32>(at.xy);
    let behind = textureLoad(sky, within(pixel, textureDimensions(sky)), 0);
    let before_sky = textureLoad(front, within(pixel, textureDimensions(front)), 0);
    let own = shares(textureLoad(hdr, pixel, 0), behind, before_sky);
    let ray = ray_of(at.xy / vec2<f32>(textureDimensions(hdr)));
    let far = far_on(ray, textureLoad(depth, pixel, 0));
    let place = at.xy * 0.5 - 0.5;
    let first = floor(place);
    let part = place - first;
    var mean = own;
    var sum = 1.0;
    for (var i = 0; i < 4; i++) {
        let corner = vec2<i32>(i & 1, i >> 1);
        let near = within(vec2<i32>(first) + corner, textureDimensions(weights));
        let tent = select(1.0 - part, part, corner == vec2<i32>(1));
        let gathered = textureLoad(weights, near, 0).rg;
        let share = tent.x * tent.y * gathered.r * alike(far, gathered.g);
        if share <= 0.0 {
            continue;
        }
        sum += share;
        let open = textureLoad(soft_sky, near, 0);
        let whole = textureLoad(soft, near, 0) + vec4<f32>(open.rgb, 0.0);
        let there = Shares(whole, open, textureLoad(soft_front, near, 0));
        mean = blended(mean, there, share / sum);
    }
    return mean;
}
