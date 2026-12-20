use glam::Vec3;

#[inline]
fn length(v: Vec3) -> f32 {
    v.length_squared().sqrt()
}

/// Signed distance to a sphere centred at `centre` with `radius`, in metres.
#[must_use]
pub fn sdf_sphere(at: Vec3, centre: Vec3, radius: f32) -> f32 {
    length(at - centre) - radius
}

/// Signed distance to a capsule segment from `from` to `to` with `radius`, in metres.
#[must_use]
pub fn sdf_capsule(at: Vec3, from: Vec3, to: Vec3, radius: f32) -> f32 {
    let along = to - from;
    let denom = along.dot(along);
    let share = if denom > 0.0 {
        ((at - from).dot(along) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length(at - from - along * share) - radius
}

/// Signed distance to an axis-aligned box centred at `centre` with `half_extents`, in metres.
#[must_use]
pub fn sdf_box(at: Vec3, centre: Vec3, half_extents: Vec3) -> f32 {
    let offset = (at - centre).abs() - half_extents;
    length(offset.max(Vec3::ZERO)) + offset.max_element().min(0.0)
}

/// Exact union of two signed distances.
#[must_use]
pub fn sdf_union(a: f32, b: f32) -> f32 {
    a.min(b)
}

/// Exact intersection of two signed distances.
#[must_use]
pub fn sdf_intersect(a: f32, b: f32) -> f32 {
    a.max(b)
}

/// Exact subtraction of `b` from `a`.
#[must_use]
pub fn sdf_subtract(a: f32, b: f32) -> f32 {
    a.max(-b)
}

/// Polynomial smooth minimum of `a` and `b` with blend radius `blend` in metres; falls back to `min` when `blend <= 0`.
#[must_use]
pub fn sdf_smooth_min(a: f32, b: f32, blend: f32) -> f32 {
    if !(blend.is_finite() && blend > 0.0) {
        return a.min(b);
    }
    let h = ((blend - (a - b).abs()).max(0.0) / blend).clamp(0.0, 1.0);
    a.min(b) - 0.25 * blend * h * h
}
