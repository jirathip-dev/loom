use crate::{block, cube, fixed, flat, free};
use loom_physics::{Hold, Kind, Piece, PieceId, Quat, Rope, Shape, Vec3, World};

const PACES: [&[f32]; 6] = [
    &[1.0 / 30.0, 1.0 / 144.0],
    &[0.05, 0.001],
    &[0.05, 0.05, 0.05, 0.05, 0.001],
    &[0.001, 0.001, 0.001, 0.001, 0.001, 0.05],
    &[0.016, 0.018, 0.015, 0.017, 0.031, 0.016],
    &[0.009, 0.033, 0.021, 0.007, 0.028, 0.012, 0.03],
];

fn go(world: &mut World, pace: &[f32], seconds: f32) {
    let mut left = seconds;
    for dt in pace.iter().cycle() {
        if left <= 0.0 {
            break;
        }
        left -= dt;
        world.step(*dt, &flat);
    }
}

fn all_asleep(world: &World) -> bool {
    let mut free = world.pieces().filter(|(_, piece)| piece.kind == Kind::Free);
    free.all(|(_, piece)| piece.asleep())
}

#[test]
fn a_stack_settles_however_the_length_of_a_step_changes() {
    for pace in PACES {
        for (count, drift) in [(5_u8, 0.03), (10, 0.1)] {
            let mut world = World::default();
            let height = |i: u8| 0.25 + 0.5 * f32::from(i);
            let ids: Vec<PieceId> = (0..count)
                .map(|i| world.add(free(cube(0.25), Vec3::Y * height(i))))
                .collect();
            go(&mut world, pace, 5.0);
            assert!(all_asleep(&world), "{count} crates at {pace:?}");
            for (id, i) in ids.into_iter().zip(0..) {
                let off = world.piece(id).unwrap().centre() - Vec3::Y * height(i);
                assert!(off.length() < drift, "{count} crates at {pace:?}: {off}");
            }
        }
    }
}

#[test]
fn what_hangs_settles_however_the_length_of_a_step_changes() {
    for pace in PACES {
        let mut world = World::default();
        let [from, to] = [Vec3::Y * 4.0, Vec3::Y * 2.0];
        let hook = world.add(fixed(cube(0.05), from));
        let load = world.add(free(cube(0.2), to));
        let rope = Rope::default();
        rope.hang(&mut world, (hook, Some(load)), [from, to])
            .unwrap();
        let mut last = world.add(fixed(cube(0.05), Vec3::new(3.0, 4.0, 0.0)));
        for i in 0..5_u8 {
            let top = Vec3::new(3.0, 4.0 - 0.4 * f32::from(i), 0.0);
            let link = free(block(Vec3::new(0.05, 0.18, 0.05)), top - Vec3::Y * 0.2);
            let link = world.add(link);
            let hold = Hold::Ball {
                swing: 0.8,
                twist: 0.3,
                stiffness: 0.3,
            };
            world.join([last, link], top, Vec3::NEG_Y, hold).unwrap();
            last = link;
        }
        go(&mut world, pace, 6.0);
        assert!(all_asleep(&world), "{pace:?}");
        let at = world.piece(load).unwrap().centre();
        assert!(at.distance(to) < 0.05, "{pace:?}: {at}");
    }
}

#[test]
fn a_carried_piece_gets_there_in_a_step_of_any_length() {
    for dt in [0.001, 1.0 / 60.0, 0.05, 0.1, 5.0] {
        let mut world = World::default();
        let hand = Piece::new(Kind::Moved, [Shape::Ball { radius: 0.1 }]);
        let hand = world.add(hand.placed(Vec3::Y * 5.0, Quat::IDENTITY));
        let to = Vec3::new(1.0, 5.0, 0.0);
        world.carry(hand, to, Quat::IDENTITY, dt);
        world.step(dt, &flat);
        let at = world.piece(hand).unwrap().centre();
        assert!(at.distance(to) < 1e-4, "{dt}: {at}");
    }
}
