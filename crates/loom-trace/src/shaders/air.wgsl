// How much of what the eye sees at a place is haze.
fn hazed(p: vec3<f32>) -> f32 {
    if view.haze.x <= 0.0 { return 0.0; }
    let far = max(distance(p, view.eye.xyz) - view.haze.y, 0.0);
    let height = 0.45 + 0.55 * exp(-max(p.y, 0.0) * view.haze.z);
    return clamp(1.0 - exp(-far * view.haze.x * height), 0.0, 0.72);
}

// The haze's own light: its colour, and the sun's where the eye looks towards it.
fn haze_towards(d: vec3<f32>) -> vec3<f32> {
    if view.haze.w <= 0.0 || view.sun_light.w <= 0.0 { return view.haze_colour.rgb; }
    let most = max(view.sun_light.x, max(view.sun_light.y, view.sun_light.z));
    let share = clamp(pow(max(dot(d, view.sun.xyz), 0.0), 5.0) * 0.25 * view.haze.w, 0.0, 1.0) * clamp(most, 0.0, 1.0);
    return mix(view.haze_colour.rgb, view.sun_light.rgb / max(most, 1.0) * 0.95, share);
}

// The sun's light that the air throws at the eye between two places on its ray, from one place on it by chance.
fn shafts(o: vec3<f32>, d: vec3<f32>, far: f32) -> vec3<f32> {
    let density = view.caps.z;
    if density <= 0.0 || view.sun_light.w <= 0.0 { return vec3<f32>(0.0); }
    let before = distance(o, view.eye.xyz);
    let long = min(far, view.caps.w - before);
    if long <= 0.0 { return vec3<f32>(0.0); }
    let u = chance();
    let gone = long * u.x;
    let sun = sun_from(u.yz);
    if shut(o + d * gone, sun.to, 0.0, FAR) { return vec3<f32>(0.0); }
    let forward = 0.5 + 1.5 * pow(max(dot(d, view.sun.xyz), 0.0), 6.0);
    return sun.light * (long * density * forward * exp(-density * (before + gone)) / (4.0 * PI));
}
