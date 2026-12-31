use crate::thick::flow::Crumb;
use crate::thick::{Matter, Thick, is_still};
use crate::{Kind, Part, Piece, Shape, Soft, Thing, World};
use glam::{Quat, Vec2, Vec3};
use std::collections::BTreeSet;

const DT: f32 = 1.0 / 64.0;

#[test]
fn what_trembles_is_still_if_it_is_slow_on_the_whole_and_nowhere_fast() {
    let still = |squares: [f32; 4], most: [f32; 2]| is_still(squares.into_iter(), most);
    let one = [1.0, 0.0, 0.0, 0.0];
    assert!(still(one, [0.51, 1.01]));
    assert!(!still(one, [0.49, 1.01]));
    assert!(!still(one, [0.51, 0.99]));
    let all = [4.0; 4];
    assert!(still(all, [2.01, 2.01]) && !still(all, [1.99, 2.01]));
    assert!(still([4.0, 0.0, 9.0, 3.0], [2.01, 3.01]));
    assert!(!still([4.0, 0.0, 9.0, 3.0], [2.01, 2.99]));
    assert!(is_still([].into_iter(), [0.0; 2]));
}

#[test]
fn it_is_as_fine_as_was_asked_for_within_reason() {
    let grain = |own: f32| Thick::new(Matter::default(), own).grain();
    assert_eq!(
        [0.02, 1.0, 1e-9, f32::NAN].map(grain),
        [0.02, 0.1, 1e-3, 0.01]
    );
    let live = Thick::live(Matter::default());
    assert_eq!((live.grain(), live.most), (0.016, 2e-3));
}

fn flat(_: Vec2) -> f32 {
    0.0
}

#[test]
fn there_is_as_much_as_was_asked_for_to_the_last_grain() {
    let world = World::default();
    let mut thick = Thick::new(Matter::default(), 0.1);
    let form = Part {
        at: Vec3::Y,
        ..Part::from(Shape::Block {
            half: Vec3::splat(0.4),
        })
    };
    for (most, due) in [(8e-3, 8), (8.8e-3, 8), (11e-3, 11), (1.0, 512)] {
        thick.most = most;
        thick.fill(form, Vec3::ZERO, &world, &flat);
        assert_eq!(thick.each.len(), due, "{most}");
    }
}

#[test]
fn it_is_told_from_a_place_that_goes_along_with_it() {
    let mut thick = Thick::new(Matter::default(), 0.1);
    thick.from = Vec3::new(5.0, 0.0, -3.0);
    let ends = [7.0, 9.0].map(|x| Crumb::new(Vec3::X * x, Vec3::ZERO));
    thick.each = ends.to_vec();
    thick.sane();
    assert_eq!((thick.from.x, thick.each[0].at.x), (5.0, 7.0));
    thick.each[1].at.x = 9.5;
    thick.sane();
    assert_eq!(thick.from, Vec3::new(13.0, 0.0, -3.0));
    assert_eq!(thick.each[0].at, Vec3::X * -1.0);
    assert_eq!(thick.each[1].at, Vec3::X * 1.5);
}

fn lying(speeds: &[f32]) -> Thick {
    let mut thick = Thick::new(Matter::default(), 0.1);
    let each = speeds
        .iter()
        .map(|own| Crumb::new(Vec3::Y * 0.1, Vec3::X * *own));
    thick.each = each.collect();
    thick
}

fn cushion(world: &mut World) -> Thing {
    let ball = Shape::Ball { radius: 0.1 };
    world.add_soft(Soft::stuffed([ball], 0.1)).into()
}

#[test]
fn what_is_near_it_goes_by_how_fast_it_may_get_and_how_far_it_may_feel() {
    let [own, round] = lying(&[1.0, -3.0, 2.0]).bounds(0.5, 0.25);
    assert_eq!(own, 3.5);
    assert!((round - (3.5 * 0.25 + 0.05 + 0.5)).abs() < 1e-6, "{round}");
}

#[test]
fn what_is_near_it_is_all_that_it_may_be_flung_at_by_what_is_near_it() {
    let mut world = World::default();
    world.gravity = Vec3::Y * -16.0;
    let mut ball = |x: f32, speed: f32| -> Thing {
        let own = Piece::new(Kind::Moved, [Shape::Ball { radius: 0.1 }]);
        let mut own = own.placed(Vec3::new(x, 0.1, 0.0), Quat::IDENTITY);
        own.velocity = Vec3::X * speed;
        world.add(own).into()
    };
    let slow = ball(-0.6, 0.0);
    let all = [slow, ball(-0.4, 16.0), ball(1.1, 0.0), ball(1.3, 0.0)];
    let thick = lying(&[1.0]);
    let (near, [own, fast]) = thick.near(&world, DT);
    assert_eq!([own, fast], [1.25, 16.0]);
    let has = all.map(|own| near.contains(&own));
    assert_eq!(has, [true, true, true, false]);
    let thick = lying(&[1.0, 33.0]);
    let (near, _) = thick.near(&world, DT);
    let has = all.map(|own| near.contains(&own));
    assert_eq!(has, [true; 4]);
}

#[test]
fn it_takes_as_many_steps_as_its_firmness_or_its_speed_asks_for() {
    let mut thick = lying(&[]);
    thick.matter = Matter {
        density: 1000.0,
        stiffness: 1000.0,
        ..Matter::default()
    };
    let firm = f64::from(thick.matter.paces(0.1));
    assert!((firm - 11.6).abs() < 0.1, "{firm}");
    assert_eq!(thick.steps(1.0, 0.0), 12.0);
    assert_eq!(thick.steps(0.5, 0.0), 6.0);
    assert_eq!(thick.steps(0.01, 0.0), 1.0);
    assert_eq!(thick.steps(0.5, 1.6), 20.0);
    assert_eq!(thick.steps(1.0, 1e9), 1024.0);
}

#[test]
fn it_falls_asleep_once_it_lay_still_for_a_tenth_of_a_second() {
    let mut world = World::default();
    let none = BTreeSet::new();
    let mut thick = lying(&[0.009, 0.005]);
    for _ in 0..6 {
        thick.settle(&mut world, &none, DT);
        assert!(!thick.asleep() && thick.each[0].velocity.x > 0.0);
    }
    thick.settle(&mut world, &none, DT);
    assert!(thick.asleep());
    assert_eq!(thick.each[0], Crumb::new(Vec3::Y * 0.1, Vec3::ZERO));
    thick.each[1].velocity.x = 0.012;
    thick.settle(&mut world, &none, DT);
    assert_eq!(thick.still, 0.0);
}

#[test]
fn it_falls_asleep_only_with_what_is_beside_it_and_puts_what_is_soft_to_sleep() {
    let mut world = World::default();
    let ball = Piece::new(Kind::Free, [Shape::Ball { radius: 0.1 }]);
    let hard: Thing = world.add(ball).into();
    let soft = cushion(&mut world);
    let mut slow = vec![0.0; 500];
    slow[7] = 0.2;
    let mut thick = lying(&slow);
    let on = |on: Thing| BTreeSet::from([on]);
    thick.settle(&mut world, &on(hard), DT);
    thick.settle(&mut world, &on(soft), DT);
    world.bedded = vec![(hard, 1.0)];
    thick.settle(&mut world, &on(hard), DT);
    assert_eq!(thick.still, 0.0);
    world.bedded = vec![(soft, 0.3), (soft, 0.3)];
    thick.settle(&mut world, &on(hard), DT);
    thick.settle(&mut world, &BTreeSet::new(), DT);
    assert_eq!(thick.still, 0.0);
    thick.settle(&mut world, &on(soft), DT);
    assert!((thick.still - 0.3 * DT).abs() < 1e-7);
    thick.settle(&mut world, &BTreeSet::from([hard, soft]), DT);
    assert_eq!(thick.still, 0.0);
    let sleeps = |world: &World| world.softs().all(|own| own.1.asleep());
    thick.settle(&mut world, &on(soft), 0.05);
    assert!(!thick.asleep() && !sleeps(&world));
    thick.settle(&mut world, &on(soft), 0.3);
    assert!(thick.asleep() && sleeps(&world));
}

#[test]
fn what_creeps_beside_it_or_sways_keeps_it_awake() {
    let mut world = World::default();
    let ball = Piece::new(Kind::Moved, [Shape::Ball { radius: 0.1 }]);
    let id = world.add(ball);
    let soft = cushion(&mut world);
    let near = BTreeSet::from([id.into(), soft]);
    let mut thick = lying(&[]);
    let mut calm = |hard: f32, sways: f32| {
        thick.before.note(&world);
        if let Some(own) = world.own(id) {
            own.at.x += hard * DT;
        }
        if let Thing::Soft(id) = soft
            && let Some(own) = world.own_soft(id)
        {
            own.at.iter_mut().for_each(|at| at.y += sways * DT);
        }
        thick.is_calm(&world, &near, DT)
    };
    assert!(calm(0.0, 0.0));
    assert!(calm(0.0095, 0.0) && !calm(0.0105, 0.0));
    assert!(calm(0.0, 0.095) && !calm(0.0, 0.105));
}

#[test]
fn what_gets_too_far_from_the_rest_or_from_all_is_gone() {
    let mut world = World::default();
    let mut thick = lying(&[0.0; 4]);
    thick.each[1].at = Vec3::X * 200.0;
    thick.each[2].at = Vec3::X * 200.5;
    thick.settle(&mut world, &BTreeSet::new(), DT);
    assert_eq!(thick.each.len(), 3);
    thick.each[2].at = Vec3::X * 50.0;
    thick.from = Vec3::X * 999_900.0;
    thick.settle(&mut world, &BTreeSet::new(), DT);
    assert_eq!(thick.each.len(), 2);
}
