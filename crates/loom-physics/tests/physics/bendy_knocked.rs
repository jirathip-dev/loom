use crate::bendy::tapered;
use crate::{TICK, flat, free, run};
use loom_physics::{Part, PieceId, Quat, Shape, Slice, Soft, SoftId, Vec3, World};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

const SLOW: f32 = 0.05;

pub(crate) fn even(long: f32, wide: f32, thick: f32, links: u8) -> Soft {
    let ends = [0.0, long].map(|up| Slice {
        at: Vec3::Y * up,
        wide,
        thick,
    });
    Soft::bendy(ends, Vec3::X, 500.0, links)
}

fn vigour(world: &World, id: SoftId) -> f32 {
    let soft = world.soft(id).unwrap();
    soft.centre().y + soft.energy() / (soft.mass() * 9.81)
}

#[test]
fn a_stiff_one_that_tumbles_over_the_ground_does_not_hop_for_ever() {
    let strip = || (even(0.4, 0.005, 4e-4, 8), 1e9);
    let rod = || (even(0.3, 0.01, 0.01, 6), 1e10);
    for (name, (soft, firmness)) in [("a strip", strip()), ("a rod", rod())] {
        for dt in [TICK, SLOW] {
            for i in 0_u8..8 {
                let mut soft = soft.clone();
                (soft.firmness, soft.damping) = (firmness, 0.5);
                let way = Quat::from_rotation_y(f32::from(i) * FRAC_PI_4);
                let mut soft = soft.placed(Vec3::Y * 0.5, way * Quat::from_rotation_z(1.0));
                soft.throw(
                    way * Vec3::new(3.0, 1.0, 0.5),
                    way * Vec3::new(9.0, 5.0, 14.0),
                );
                let mut world = World::default();
                let id = world.add_soft(soft);
                let start = vigour(&world, id);
                let mut passed = 0.0;
                while passed < 10.0 {
                    world.step(dt, &flat);
                    passed += dt;
                    let now = vigour(&world, id);
                    assert!(now < start * 1.02, "{name} {i}, {dt} s: {now} of {start}");
                }
                let now = vigour(&world, id);
                assert!(now < 0.03, "{name} {i}, {dt} s: {now} m left");
            }
        }
    }
}

#[test]
fn what_is_round_rolls_on_the_ground_and_not_into_it() {
    for dt in [TICK, SLOW] {
        let mut soft = even(0.6, 0.08, 0.08, 8);
        (soft.firmness, soft.drag) = (1e7, 0.0);
        let lying = Quat::from_rotation_x(FRAC_PI_2);
        let mut soft = soft.placed(Vec3::Y * 0.04, lying);
        soft.throw(Vec3::X * 0.8, Vec3::Z * -20.0);
        let mut world = World::default();
        let id = world.add_soft(soft);
        let mut passed = 0.0;
        while passed < 2.0 {
            world.step(dt, &flat);
            passed += dt;
            let middle = world.soft(id).unwrap().centre().y;
            assert!((0.037..0.045).contains(&middle), "{dt} s: {middle}");
        }
        let speed = world.soft(id).unwrap().velocity().x;
        assert!((0.6..0.9).contains(&speed), "{dt} s: {speed}");
    }
}

#[test]
fn nothing_goes_through_the_middle_of_a_broad_one_with_few_links() {
    for links in [1, 2, 4, 12] {
        let mut soft = even(1.2, 1.0, 0.03, links);
        soft.firmness = 1e8;
        let soft = soft.held(Vec3::ZERO).held(Vec3::Y * 1.2);
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        world.add_soft(soft);
        let mut thrown = free(Shape::Ball { radius: 0.15 }, Vec3::new(0.0, 0.7, -0.6));
        thrown.velocity = Vec3::Z * 8.0;
        let thrown = world.add(thrown);
        run(&mut world, 60, &|_| f32::NAN);
        let at = world.piece(thrown).unwrap().centre().z;
        assert!(at < 0.0, "{links} links: {at}");
    }
}

fn mown(blade: &Soft, (density, speed, rolls): (f32, f32, bool)) -> (World, PieceId) {
    let mut world = World::default();
    for i in [0.0_f32, 1.0, 2.0] {
        let at = Vec3::new(i * 0.04, 0.0, i * 0.01);
        world.add_soft(blade.clone().placed(at, Quat::from_rotation_y(i * 0.4)));
    }
    let half = Vec3::splat(0.07);
    let shape = if rolls {
        Shape::Ball { radius: half.y }
    } else {
        Shape::Block { half }
    };
    let part = Part {
        density,
        ..shape.into()
    };
    let mut heavy = free(part, Vec3::new(-0.15, half.y, 0.0));
    heavy.velocity = Vec3::X * speed;
    if rolls {
        heavy.spin = Vec3::Z * (-speed / half.y);
    }
    let heavy = world.add(heavy);
    (world, heavy)
}

#[test]
fn what_is_heavy_goes_over_those_that_stand_and_is_not_thrown_about() {
    let sizes = [(0.006, 6e-4), (0.005, 5e-4), (0.001, 2e-4)];
    let cuts = [1, 3, 6, 12].into_iter().flat_map(|links| {
        let firm = [1e5, 1.5e9, 1e10].into_iter();
        firm.flat_map(move |firm| [(links, firm, false), (links, firm, true)])
    });
    for (links, firmness, rough) in cuts {
        let mut blade = tapered(0.2, sizes, 700.0, links).held(Vec3::ZERO);
        (blade.firmness, blade.rough) = (firmness, rough);
        for (density, speed, dt) in [(900.0, 1.8, TICK), (8000.0, 0.5, TICK), (8000.0, 1.8, SLOW)] {
            for rolls in [false, true] {
                let (mut world, heavy) = mown(&blade, (density, speed, rolls));
                let whole = |world: &World| {
                    let piece = world.piece(heavy).unwrap();
                    let turns = if rolls { 1.4 } else { 1.0 };
                    let moving = piece.velocity.length_squared() * turns / (2.0 * 9.81);
                    moving + piece.centre().y - 0.07
                };
                let most = whole(&world) * 1.1 + 0.001;
                let mut passed = 0.0;
                while passed < 1.0 {
                    world.step(dt, &flat);
                    passed += dt;
                    let now = whole(&world);
                    assert!(
                        now < most,
                        "{links} links of {firmness}, {density} at {speed}, {dt} s: {now} of {most}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_heavy_ball_rolls_through_rough_ones() {
    let sizes = [(0.006, 6e-4), (0.005, 5e-4), (0.001, 2e-4)];
    let mut blade = tapered(0.2, sizes, 700.0, 6).held(Vec3::ZERO);
    (blade.firmness, blade.rough) = (1.5e9, true);
    let (mut world, ball) = mown(&blade, (900.0, 1.8, true));
    run(&mut world, 60, &flat);
    let at = world.piece(ball).unwrap().centre().x;
    assert!(at > 0.4, "it came to {at}");
}
