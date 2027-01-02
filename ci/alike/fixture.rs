use glam::{Affine3A, Mat2, Mat4, Quat, Vec2, Vec3, Vec3A, Vec4};

pub fn turned(turn: Quat, at: Vec3) -> Vec3 {
    turn * at
}

pub fn turned_by_name(turn: Quat, at: Vec3) -> Vec3 {
    turn.mul_vec3(at)
}

pub fn turned_by_reference(turn: &Quat, at: &Vec3) -> Vec3 {
    turn * at
}

pub fn turned_in_a_closure(turn: Quat, at: [Vec3; 2]) -> [Vec3; 2] {
    at.map(|at| turn * at)
}

pub fn turned_wide(turn: Quat, at: Vec3A) -> Vec3A {
    turn * at
}

pub fn unit(turn: Quat) -> Quat {
    turn.normalize()
}

pub fn unit_handed_on(turn: Option<Quat>) -> Option<Quat> {
    turn.map(Quat::normalize)
}

pub fn is_unit(turn: Quat) -> bool {
    turn.is_normalized()
}

pub fn long(turn: Quat) -> f32 {
    turn.length()
}

pub fn long_squared(turn: Quat) -> f32 {
    turn.length_squared()
}

pub fn dot(one: Quat, other: Quat) -> f32 {
    one.dot(other)
}

pub fn apart(one: Quat, other: Quat) -> f32 {
    one.angle_between(other)
}

pub fn mixed(one: Quat, other: Quat) -> Quat {
    one.lerp(other, 0.3)
}

pub fn mixed_round(one: Quat, other: Quat) -> Quat {
    one.slerp(other, 0.3)
}

pub fn nearer(one: Quat, other: Quat) -> Quat {
    one.rotate_towards(other, 0.3)
}

pub fn arc(from: Vec3, to: Vec3) -> Quat {
    Quat::from_rotation_arc(from, to)
}

pub fn four_dot(one: Vec4, other: Vec4) -> f32 {
    one.dot(other)
}

pub fn four_long(one: Vec4) -> f32 {
    one.length()
}

pub fn four_unit(one: Vec4) -> Vec4 {
    one.normalize()
}

pub fn four_round(one: Vec4) -> Vec4 {
    one.round()
}

pub fn four_rest(one: Vec4, other: Vec4) -> Vec4 {
    one % other
}

pub fn undone(frame: Mat4) -> Mat4 {
    frame.inverse()
}

pub fn flat(frame: Mat2, at: Vec2) -> Vec2 {
    frame * at
}

pub fn wide(one: Vec3A, other: Vec3A) -> f32 {
    one.dot(other)
}

pub fn placed(frame: Affine3A, at: Vec3) -> Vec3 {
    frame.transform_point3(at)
}

pub fn about(at: Vec3, axis: Vec3) -> Vec3 {
    at.rotate_axis(axis, 0.3)
}

pub fn towards(one: Vec3, other: Vec3) -> Vec3 {
    one.rotate_towards(other, 0.3)
}

pub fn mixed_way(one: Vec3, other: Vec3) -> Vec3 {
    one.slerp(other, 0.3)
}

pub fn alike(one: Quat, other: Quat, at: Vec3, all: Vec4) -> (Quat, Vec3, Vec4) {
    let turn = -(one * other).inverse() * 0.5 + Quat::from_scaled_axis(at);
    (
        turn,
        turn.xyz().normalize() * at.dot(at),
        all * 2.0 + all.min(Vec4::ONE) / 3.0,
    )
}
