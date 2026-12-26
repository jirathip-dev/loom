struct In {
    @location(0) at: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(3) colour: vec4<f32>,
    @location(4) place0: vec4<f32>,
    @location(5) place1: vec4<f32>,
    @location(6) place2: vec4<f32>,
    @location(7) place3: vec4<f32>,
    @location(8) life: vec4<f32>,
    @location(9) was_place0: vec4<f32>,
    @location(10) was_place1: vec4<f32>,
    @location(11) was_place2: vec4<f32>,
    @location(12) was_place3: vec4<f32>,
    @location(13) was_life: vec4<f32>,
    @location(14) was_at: vec3<f32>,
    @location(15) was_normal: vec3<f32>,
}

@vertex
fn vs_main(v: In) -> Went {
    let place = mat4x4<f32>(v.place0, v.place1, v.place2, v.place3);
    let was = mat4x4<f32>(v.was_place0, v.was_place1, v.was_place2, v.was_place3);
    let now = place * vec4<f32>(posed(v.at, v.normal, v.colour.a, v.life), 1.0);
    return went(now, was * vec4<f32>(posed(v.was_at, v.was_normal, v.colour.a, v.was_life), 1.0));
}
