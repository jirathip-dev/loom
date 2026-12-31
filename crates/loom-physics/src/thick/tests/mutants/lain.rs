use crate::thick::lain::Lain;
use crate::{Kind, Part, Piece, PieceId, Shape, Soft, SoftId, Surface, Thing, World};
use glam::{Quat, Vec3};

const DT: f32 = 1.0 / 64.0;

fn block(kind: Kind, high: f32) -> Piece {
    let half = Vec3::new(0.5, high, 0.25);
    Piece::new(kind, [Part::from(Shape::Block { half })])
}

fn stays(kind: Kind, change: impl Fn(&mut World, PieceId)) -> bool {
    let mut world = World::default();
    let id = world.add(block(kind, 0.1));
    let own = Lain::new(id.into(), &world).unwrap();
    assert!(own.on == Thing::Piece(id) && own.stays(&world, DT));
    change(&mut world, id);
    own.stays(&world, DT)
}

fn goes(by: Vec3, turn: f32) -> impl Fn(&mut World, PieceId) {
    move |world, id| {
        let own = world.own(id).unwrap();
        (own.at, own.turn) = (by, Quat::from_rotation_x(turn));
    }
}

#[test]
fn what_bears_it_stays_if_nothing_of_it_is_changed() {
    let same = |_: &mut World, _| {};
    let slick = Surface {
        friction: 0.0,
        ..Surface::default()
    };
    for kind in [Kind::Fixed, Kind::Moved, Kind::Free] {
        assert!(stays(kind, same));
        assert!(!stays(kind, |world, id| drop(world.remove(id))));
        assert!(!stays(kind, |world, id| {
            world.put(id, Vec3::ZERO, Quat::IDENTITY);
        }));
        assert!(!stays(kind, |world, id| {
            world.own(id).unwrap().surface = slick;
        }));
        assert!(!stays(kind, |world, id| {
            world.own(id).unwrap().parts = block(kind, 0.2).parts;
        }));
        assert!(stays(kind, goes(Vec3::X * 0.9e-4, 0.0)));
        assert!(!stays(kind, goes(Vec3::X * 1.1e-4, 0.0)));
        assert!(stays(kind, goes(Vec3::ZERO, 1.6e-4)));
        assert!(!stays(kind, goes(Vec3::ZERO, 1.9e-4)));
        assert!(!stays(kind, goes(Vec3::X * 0.6e-4, 1.0e-4)));
    }
    assert!(!stays(Kind::Fixed, |world, id| {
        world.own(id).unwrap().kind = Kind::Free;
    }));
}

#[test]
fn a_turn_told_by_the_other_of_its_two_quaternions_is_the_same() {
    assert!(stays(Kind::Moved, |world, id| {
        let own = world.own(id).unwrap();
        own.turn = -own.turn;
    }));
}

type Change = fn(&mut World, SoftId);

#[test]
fn what_is_soft_stays_until_it_goes_or_is_put_elsewhere_feels_otherwise_or_is_gone() {
    let ways: [(bool, Change); 10] = [
        (true, |_, _| {}),
        (false, |world, id| drop(world.remove_soft(id))),
        (false, |world, id| {
            let own = world.own_soft(id).unwrap();
            own.put(Vec3::ZERO, Quat::IDENTITY);
        }),
        (false, |world, id| {
            world.own_soft(id).unwrap().surface.friction = 0.0;
        }),
        (true, |world, id| {
            let own = world.own_soft(id).unwrap();
            own.at.iter_mut().for_each(|at| at.y += 0.9e-4);
        }),
        (false, |world, id| {
            let own = world.own_soft(id).unwrap();
            own.at.iter_mut().for_each(|at| at.y += 1.1e-4);
        }),
        (false, |world, id| {
            world.own_soft(id).unwrap().at[2].x -= 1.1e-4;
        }),
        (false, |world, id| {
            let own = world.own_soft(id).unwrap();
            own.at.truncate(own.at.len() - 1);
        }),
        (false, |world, id| {
            let own = world.own_soft(id).unwrap();
            own.at.push(own.at[0]);
        }),
        (false, |world, id| world.own_soft(id).unwrap().rough = true),
    ];
    for (due, way) in ways {
        let mut world = World::default();
        let id = world.add_soft(Soft::stuffed([Shape::Ball { radius: 0.1 }], 0.1));
        let own = Lain::new(id.into(), &world).unwrap();
        way(&mut world, id);
        assert_eq!(own.stays(&world, DT), due);
    }
}

#[test]
fn what_went_all_the_way_round_does_not_stay_though_it_is_where_it_was() {
    let round = |world: &mut World, id| {
        world.own(id).unwrap().turned = Vec3::X * std::f32::consts::TAU / DT;
    };
    assert!(!stays(Kind::Moved, round));
}

#[test]
fn what_turns_too_slowly_to_have_gone_round_in_a_step_stays_where_it_is() {
    assert!(stays(Kind::Moved, |world, id| {
        world.own(id).unwrap().turned = Vec3::X * 4.0;
    }));
}
