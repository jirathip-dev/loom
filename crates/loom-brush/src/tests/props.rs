use glam::{EulerRot, Mat4, Vec3};
use proptest::prelude::*;

/// Anywhere in a scene, turned any way and up to three times as large.
pub fn place() -> impl Strategy<Value = Mat4> {
    let at = [-40.0..40.0_f32, -4.0..4.0_f32, -40.0..40.0_f32];
    let turn = [-3.0..3.0_f32, -1.5..1.5_f32, -3.0..3.0_f32];
    (at, turn, 0.2..3.0_f32).prop_map(|(at, [y, x, z], scale)| {
        Mat4::from_translation(at.into())
            * Mat4::from_euler(EulerRot::YXZ, y, x, z)
            * Mat4::from_scale(Vec3::splat(scale))
    })
}
