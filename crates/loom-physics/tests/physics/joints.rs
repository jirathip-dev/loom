use crate::{TICK, block, cube, dense, fixed, flat, free, run, swings, weightless, with_piece};
use loom_physics::{
    Hold, JointId, Kind, Part, Piece, PieceId, Quat, Rope, Shape, Vec2, Vec3, World,
};
use std::f32::consts::PI;

pub(crate) const FAR: Vec3 = Vec3::new(0.0, 5.0, 0.0);
const LOOSE: Hold = swings(4.0, 4.0, 0.0);

fn hook(world: &mut World) -> PieceId {
    world.add(fixed(cube(0.1), FAR))
}

pub(crate) fn centre(world: &World, id: PieceId) -> Vec3 {
    world.piece(id).unwrap().centre()
}

pub(crate) const fn hinge(limits: Option<[f32; 2]>, speed: f32, torque: f32) -> Hold {
    Hold::Hinge {
        limits,
        speed,
        torque,
    }
}

pub(crate) fn arm(world: &mut World, hold: Hold, along: Vec3) -> (PieceId, JointId) {
    let hook = hook(world);
    let arm = world.add(free(block(Vec3::new(0.5, 0.05, 0.05)), FAR + Vec3::X * 0.5));
    let joint = world.join([hook, arm], FAR, along, hold).unwrap();
    (arm, joint)
}

#[test]
fn a_ball_joint_swings_like_a_pendulum_and_keeps_its_length() {
    let mut world = World::default();
    let (arm, _) = arm(&mut world, LOOSE, Vec3::X);
    world.piece_mut(arm).unwrap().drag = 0.0;
    world.piece_mut(arm).unwrap().spin_drag = 0.0;
    let mut lowest = f32::MAX;
    let mut last = Vec3::ZERO;
    for _ in 0..600 {
        run(&mut world, 1, &flat);
        last = centre(&world, arm);
        assert!((last.distance(FAR) - 0.5).abs() < 0.01, "{last}");
        lowest = lowest.min(last.y);
    }
    assert!(lowest < 4.52, "it swung down to {lowest}");
    assert!(last.is_finite());
    let energy = world.piece(arm).unwrap();
    let whole = energy.energy() + energy.mass() * 9.81 * (last.y - FAR.y);
    assert!(whole < 0.5, "it gained {whole} joules");
}

#[test]
fn a_limb_leans_no_further_than_its_swing() {
    let mut world = World::default();
    let hold = swings(0.6, 0.2, 0.5);
    let (arm, _) = arm(&mut world, hold, Vec3::X);
    run(&mut world, 600, &flat);
    let way = (centre(&world, arm) - FAR).normalize();
    let leant = way.angle_between(Vec3::X);
    assert!((leant - 0.6).abs() < 0.04, "{leant}");
    assert!(world.piece(arm).unwrap().asleep());
}

#[test]
fn a_door_turns_about_its_hinge_only_and_stops_at_its_limit() {
    let mut world = World::default();
    let hold = hinge(Some([-0.2, 1.0]), 0.0, 0.0);
    let (door, _) = arm(&mut world, hold, Vec3::Y);
    let mut widest = 0.0_f32;
    for _ in 0..240 {
        let at = centre(&world, door);
        world.push(door, Vec3::new(0.0, 0.0, -0.1), at);
        run(&mut world, 1, &flat);
        let (_, turn) = world.piece(door).unwrap().place();
        assert!((turn * Vec3::Y).y > 0.999, "the door tipped");
        let (axis, angle) = turn.to_axis_angle();
        widest = widest.max(angle * axis.y);
    }
    assert!((widest - 1.0).abs() < 0.05, "it opened {widest}");
}

#[test]
fn a_motor_turns_a_sail_at_its_speed_until_the_brake_is_put_on() {
    let mut world = World::default();
    let hold = hinge(None, 2.0, 500.0);
    let (sail, joint) = arm(&mut world, hold, Vec3::Z);
    run(&mut world, 240, &flat);
    let spin = world.piece(sail).unwrap().spin;
    assert!((spin - Vec3::Z * 2.0).length() < 0.1, "{spin}");
    world.joint_mut(joint).unwrap().hold = hinge(None, 0.0, 500.0);
    run(&mut world, 120, &flat);
    assert!(world.piece(sail).unwrap().asleep());
}

#[test]
fn a_welded_shelf_carries_a_crate_and_a_weak_one_breaks() {
    for (strength, holds) in [(None, true), (Some(60.0), false)] {
        let mut world = World::default();
        let (shelf, joint) = arm(&mut world, Hold::Weld, Vec3::X);
        world.joint_mut(joint).unwrap().strength = strength;
        let crate_at = FAR + Vec3::new(0.7, 0.4, 0.0);
        world.add(free(cube(0.15), crate_at));
        run(&mut world, 300, &flat);
        assert_eq!(world.joint(joint).is_some(), holds);
        let fell = FAR.y - centre(&world, shelf).y;
        assert_eq!(fell < 0.1, holds, "the shelf went down {fell}");
    }
}

#[test]
fn a_rope_holds_a_crate_forty_times_its_weight_without_stretching() {
    let mut world = World::default();
    let hook = hook(&mut world);
    let load = world.add(free(cube(0.25), FAR - Vec3::Y * 2.25));
    let ends = [FAR, FAR - Vec3::Y * 2.0];
    let links = Rope::default()
        .hang(&mut world, (hook, Some(load)), ends)
        .unwrap();
    let mass = |id: PieceId| world.piece(id).unwrap().mass();
    let own: f32 = links.iter().map(|id| mass(*id)).sum();
    assert!(mass(load) > own * 20.0, "{} on {own}", mass(load));
    world.push(load, Vec3::X * 100.0, centre(&world, load));
    for _ in 0..600 {
        run(&mut world, 1, &|_| f32::NAN);
        let far = centre(&world, load).distance(FAR);
        assert!(far < 2.33, "it stretched to {far}");
    }
}

#[test]
fn a_slack_rope_hangs_between_two_posts_and_sleeps() {
    let mut world = World::default();
    let posts = [Vec3::new(-1.0, 3.0, 0.0), Vec3::new(1.0, 3.0, 0.0)];
    let [one, other] = posts.map(|at| world.add(fixed(cube(0.05), at)));
    let rope = Rope {
        length: 2.6,
        stiffness: 0.01,
        ..Rope::default()
    };
    let links = rope.hang(&mut world, (one, Some(other)), posts).unwrap();
    run(&mut world, 1800, &flat);
    let low = links
        .iter()
        .map(|id| centre(&world, *id).y)
        .fold(f32::MAX, f32::min);
    assert!(low > 2.1 && low < 2.4, "it hangs to {low}");
    assert!(world.piece(links[7]).unwrap().asleep(), "it never slept");
}

#[test]
fn a_rope_from_one_piece_drapes_on_the_ground() {
    let (mut world, hook) = with_piece(World::default(), fixed(cube(0.05), Vec3::Y));
    let rope = Rope::default();
    let ends = [Vec3::Y, Vec3::new(1.9, 1.0, 0.0)];
    let links = rope.hang(&mut world, (hook, None), ends).unwrap();
    run(&mut world, 900, &flat);
    for id in &links {
        let at = centre(&world, *id);
        assert!(at.y > 0.0, "a link sank to {at}");
    }
    assert!(centre(&world, links[15]).y < 0.05);
}

pub(crate) fn doll(world: &mut World, at: Vec3) -> Vec<PieceId> {
    let limb = |half: f32, radius: f32| dense(Shape::Capsule { half, radius }, 900.0);
    let mut add = |part: Part, off: Vec3, turn: Quat| {
        world.add(Piece::new(Kind::Free, [part]).placed(at + off, turn))
    };
    let flat = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    let body = add(limb(0.12, 0.14), Vec3::ZERO, Quat::IDENTITY);
    let head = add(limb(0.02, 0.15), Vec3::Y * 0.42, Quat::IDENTITY);
    let arms = [-1.0, 1.0].map(|s| add(limb(0.12, 0.05), Vec3::new(s * 0.32, 0.14, 0.0), flat));
    let legs =
        [-0.08, 0.08].map(|x| add(limb(0.12, 0.06), Vec3::new(x, -0.42, 0.0), Quat::IDENTITY));
    let hold = |swing: f32| swings(swing, 0.4, 0.3);
    world.join([body, head], at + Vec3::Y * 0.26, Vec3::Y, hold(0.6));
    for (arm, s) in arms.into_iter().zip([-1.0, 1.0]) {
        let shoulder = at + Vec3::new(s * 0.15, 0.14, 0.0);
        world.join([body, arm], shoulder, Vec3::X * s, hold(1.4));
    }
    for (leg, x) in legs.into_iter().zip([-0.08, 0.08]) {
        let hip = at + Vec3::new(x, -0.24, 0.0);
        world.join([body, leg], hip, Vec3::NEG_Y, hold(1.2));
    }
    [vec![body, head], arms.to_vec(), legs.to_vec()].concat()
}

#[test]
fn a_ragdoll_falls_in_a_heap_that_holds_together_and_sleeps() {
    let mut world = World::default();
    let limbs = doll(&mut world, Vec3::Y * 3.0);
    world.push(limbs[1], Vec3::new(8.0, 0.0, 3.0), Vec3::Y * 3.4);
    run(&mut world, 900, &flat);
    for id in &limbs {
        let apart = centre(&world, *id).distance(centre(&world, limbs[0]));
        assert!(apart < 0.6, "a limb is {apart} away");
        assert!(centre(&world, *id).y > 0.03);
        assert!(world.piece(*id).unwrap().asleep(), "it never slept");
    }
}

#[test]
fn joints_go_with_their_pieces_and_a_let_go_crate_falls() {
    let mut world = World::default();
    let (arm_id, joint) = arm(&mut world, Hold::Weld, Vec3::X);
    run(&mut world, 120, &flat);
    assert!(world.piece(arm_id).unwrap().asleep());
    assert!(world.unjoin(joint).is_some());
    assert!(world.unjoin(joint).is_none());
    run(&mut world, 120, &flat);
    assert!(centre(&world, arm_id).y < 0.1);
    let (_, joint) = arm(&mut world, Hold::Weld, Vec3::X);
    let [hook, _] = world.joint(joint).unwrap().pieces();
    world.remove(hook);
    assert!(world.joint(joint).is_none());
    assert!(world.join([arm_id, arm_id], FAR, Vec3::X, LOOSE).is_none());
    assert!(world.join([arm_id, hook], FAR, Vec3::X, LOOSE).is_none());
}

#[test]
fn a_hand_that_moves_wakes_and_drags_what_it_holds() {
    let mut world = World::default();
    let hand = Piece::new(Kind::Moved, [cube(0.05)]).placed(Vec3::Y, Quat::IDENTITY);
    let hand = world.add(hand);
    let sack = world.add(free(cube(0.15), Vec3::Y * 0.15));
    world.tie([hand, sack], [Vec3::Y, Vec3::Y * 0.3], 0.8);
    run(&mut world, 120, &flat);
    assert!(world.piece(sack).unwrap().asleep());
    for i in 1..=180_u8 {
        let at = Vec3::new(f32::from(i) * 0.02, 1.0, 0.0);
        world.carry(hand, at, Quat::IDENTITY, TICK);
        run(&mut world, 1, &flat);
    }
    let left = centre(&world, sack).x;
    assert!(left > 2.7 && left < 3.6, "the sack is at {left}");
}

#[test]
fn a_joint_given_numbers_that_are_none_stays_finite() {
    let mut world = World::default();
    let hold = hinge(Some([f32::NAN, -9.0]), f32::NAN, f32::INFINITY);
    let (arm, joint) = arm(&mut world, hold, Vec3::ZERO);
    world.joint_mut(joint).unwrap().strength = Some(f32::NAN);
    run(&mut world, 60, &|at: Vec2| at.x * 0.0);
    assert!(centre(&world, arm).is_finite());
    assert!(centre(&world, arm).distance(FAR) < 0.6);
}

#[test]
fn a_joint_asked_for_more_than_a_world_holds_has_the_most_it_does() {
    let mut world = World::default();
    let (arm, id) = arm(&mut world, Hold::Weld, Vec3::X);
    for (asked, most) in [
        (
            hinge(Some([-9.0, 9.0]), -1e9, 1e30),
            hinge(Some([-PI, PI]), -1e4, 1e18),
        ),
        (
            hinge(Some([f32::NAN, 0.5]), 1e9, -1.0),
            hinge(Some([-PI, 0.5]), 1e4, 0.0),
        ),
        (Hold::Rope { length: 1e9 }, Hold::Rope { length: 4e6 }),
    ] {
        let joint = world.joint_mut(id).unwrap();
        (joint.hold, joint.strength) = (asked, Some(f32::INFINITY));
        run(&mut world, 1, &flat);
        let joint = world.joint(id).unwrap();
        assert_eq!((joint.hold, joint.strength), (most, None));
    }
    let far = world.tie(
        world.joint(id).unwrap().pieces(),
        [Vec3::X * 1e9, Vec3::ZERO],
        1.0,
    );
    let far = serde_json::to_value(world.joint(far.unwrap())).unwrap();
    assert_eq!(far["at"][0][0], 4e6, "{arm:?}");
}

#[test]
fn a_joint_without_strength_holds_what_does_not_pull() {
    let mut world = weightless();
    let (_, joint) = arm(&mut world, Hold::Weld, Vec3::X);
    world.joint_mut(joint).unwrap().strength = Some(0.0);
    run(&mut world, 2, &flat);
    assert!(world.joint(joint).is_some());
}
