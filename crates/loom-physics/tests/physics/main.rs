mod bendy;
mod bendy_gaps;
mod bendy_knocked;
mod bendy_led;
mod bendy_meets;
mod bendy_round;
mod bendy_sizes;
mod bendy_strict;
mod bendy_sure;
mod bendy_turned;
mod cars;
mod cliffs;
mod cloth;
mod cloth_air;
mod cloth_apart;
mod cloth_carries;
mod cloth_cover;
mod cloth_cross;
mod cloth_far;
mod cloth_folds;
mod cloth_gives;
mod cloth_meets;
mod cloth_panels;
mod cloth_posed;
mod cloth_rests;
mod cloth_sewn;
mod cloth_sure;
mod cloth_swift;
mod cloth_told;
mod cloth_world;
mod cost;
mod joints;
mod kinds;
mod laws;
mod limits;
mod loads;
mod outlines;
mod parked;
mod parts;
mod passing;
mod pauses;
mod rays;
mod ropes;
mod scenes;
mod settling;
mod stops;
mod stuffed;
mod stuffed_fast;
mod stuffed_hits;
mod stuffed_led;
mod stuffed_moved;
mod stuffed_turned;
mod stuffed_world;
mod turning;
mod waking;

use loom_physics::{Kind, Part, Piece, Quat, Shape, Vec2, Vec3, World};

pub const TICK: f32 = 1.0 / 60.0;

pub(crate) fn flat(_: Vec2) -> f32 {
    0.0
}

pub(crate) fn block(half: Vec3) -> Shape {
    Shape::Block { half }
}

pub(crate) fn cube(half: f32) -> Shape {
    block(Vec3::splat(half))
}

pub(crate) fn free(shape: impl Into<Part>, at: Vec3) -> Piece {
    Piece::new(Kind::Free, [shape.into()]).placed(at, Quat::IDENTITY)
}

pub(crate) fn fixed(shape: impl Into<Part>, at: Vec3) -> Piece {
    Piece::new(Kind::Fixed, [shape.into()]).placed(at, Quat::IDENTITY)
}

pub(crate) fn run(world: &mut World, ticks: usize, ground: &dyn Fn(Vec2) -> f32) {
    for _ in 0..ticks {
        world.step(TICK, ground);
    }
}
