const BLINK_REACH: f32 = 0.25;

fn posed(at: vec3<f32>, normal: vec3<f32>, still: f32, life: vec4<f32>) -> vec3<f32> {
    let shut = at - normal * ((1.0 - still) * BLINK_REACH * life.z);
    let lift = max(shut.y, 0.0);
    return shut + vec3<f32>(sin(life.x), 0.0, cos(life.x)) * life.y * lift * lift;
}
