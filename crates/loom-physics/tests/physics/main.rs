mod bendy;
mod bendy_beside;
mod bendy_crossed;
mod bendy_gaps;
mod bendy_knocked;
mod bendy_led;
mod bendy_meets;
mod bendy_mixed;
mod bendy_near;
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
mod drops;
mod drops_calm;
mod drops_changed;
mod drops_clock;
mod drops_due;
mod drops_edges;
mod drops_kept;
mod drops_kinds;
mod drops_let_go;
mod drops_met;
mod drops_moved;
mod drops_once;
mod drops_push;
mod drops_room;
mod drops_saved;
mod drops_soft;
mod drops_starts;
mod drops_struck;
mod drops_sure;
mod drops_told;
mod drops_walls;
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
mod saved_before;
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
mod swapped;
mod swapped_anew;
mod swapped_going;
mod tearing;
mod tearing_again;
mod tearing_anew;
mod tearing_shapes;
mod tearing_twins;
mod thick;
mod thick_borne;
mod thick_creeps;
mod thick_hard;
mod thick_room;
mod thick_soft;
mod thick_sure;
mod thick_swift;
mod thick_told;
mod turning;
mod waking;
mod water;
mod water_drops;
mod water_dry;
mod water_meets;
mod water_pools;
mod water_room;
mod water_sure;
mod water_swift;
mod water_taps;
mod water_told;
mod water_wets;
mod wet;
mod wet_apart;
mod wet_edges;
mod wet_gaps;
mod wet_split;
mod wet_timed;

use loom_physics::{
    Bound, Hold, Kind, Part, Piece, PieceId, Quat, Shape, Slice, Soft, SoftId, Vec2, Vec3, World,
};

pub const TICK: f32 = 1.0 / 60.0;

pub(crate) fn flat(_: Vec2) -> f32 {
    0.0
}

pub(crate) fn none(_: Vec2) -> f32 {
    f32::NAN
}

pub(crate) fn block(half: Vec3) -> Shape {
    Shape::Block { half }
}

pub(crate) fn cube(half: f32) -> Shape {
    block(Vec3::splat(half))
}

pub(crate) const fn orb(radius: f32) -> Shape {
    Shape::Ball { radius }
}

pub(crate) const fn capsule(half: f32, radius: f32) -> Shape {
    Shape::Capsule { half, radius }
}

pub(crate) const fn drum(half: f32, radius: f32) -> Shape {
    Shape::Drum { half, radius }
}

pub(crate) const fn slice(at: Vec3, wide: f32, thick: f32) -> Slice {
    Slice { at, wide, thick }
}

pub(crate) const fn swings(swing: f32, twist: f32, stiffness: f32) -> Hold {
    Hold::Ball {
        swing,
        twist,
        stiffness,
    }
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

pub(crate) fn meets(world: &mut World, ticks: usize) -> bool {
    let mut told = false;
    for _ in 0..ticks {
        run(world, 1, &none);
        told |= !world.presses().is_empty();
    }
    told
}

pub(crate) fn weightless() -> World {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world
}

pub(crate) fn with_soft(mut world: World, soft: Soft) -> (World, SoftId) {
    let id = world.add_soft(soft);
    (world, id)
}

pub(crate) fn with_piece(mut world: World, piece: Piece) -> (World, PieceId) {
    let id = world.add(piece);
    (world, id)
}

pub(crate) fn firm(mut soft: Soft, firmness: f32) -> Soft {
    soft.firmness = firmness;
    soft
}

pub(crate) fn roughly(mut soft: Soft, rough: bool) -> Soft {
    soft.rough = rough;
    soft
}

pub(crate) fn after(world: &mut World, ticks: usize, id: SoftId) -> &Soft {
    run(world, ticks, &flat);
    world.soft(id).unwrap()
}

pub(crate) fn dense(shape: impl Into<Part>, density: f32) -> Part {
    Part {
        density,
        ..shape.into()
    }
}

pub(crate) fn marks(soft: &Soft) -> Vec<(Bound, Vec3)> {
    let skin = soft.skin().map(|(at, _)| at);
    skin.map(|at| (soft.bind(at), at)).collect()
}

pub(crate) fn off(soft: &Soft, marks: &[(Bound, Vec3)], pose: &dyn Fn(Vec3) -> Vec3) -> f32 {
    let far = |(on, rest): &(Bound, Vec3)| soft.at(on).distance(pose(*rest));
    marks.iter().map(far).fold(0.0, f32::max)
}

pub(crate) fn settles(
    (mut world, id): (World, SoftId),
    (dt, secs): (f32, f32),
    once_asleep: bool,
    told: &str,
) -> World {
    let whole = |world: &World| {
        let soft = world.soft(id).unwrap();
        soft.energy() + soft.mass() * 9.81 * soft.centre().y
    };
    let most = whole(&world);
    let mut left = secs;
    while left > 0.0 && !(once_asleep && world.soft(id).unwrap().asleep()) {
        world.step(dt, &flat);
        left -= dt;
        let now = whole(&world);
        assert!(now < most * 1.02, "{told}: {most} became {now}");
    }
    let soft = world.soft(id).unwrap();
    assert!(soft.asleep(), "{told} has {} J", soft.energy());
    world
}
