fn wrap_diffuse(n_l: f32, wrap: f32) -> f32 {
    return clamp((n_l + wrap) / (1.0 + wrap), 0.0, 1.0);
}

fn hemisphere(n_y: f32) -> f32 {
    return 0.5 + 0.5 * n_y;
}

fn rim(n_v: f32) -> f32 {
    return pow(1.0 - clamp(n_v, 0.0, 1.0), 2.5);
}

fn fuzzed(fuzz: f32) -> f32 {
    return 0.93 + 0.12 * fuzz;
}
