use crate::bendy_crossed::{Sheet, crossed, kinds, pair, tilted};
use crate::none;
use loom_physics::{Quat, Slice, Soft, SoftId, Thing, Vec3, World};

type Own = (&'static str, Soft, Vec<Slice>);

fn rough() -> impl Iterator<Item = Own> {
    let many = kinds().into_iter().filter(|own| own.0 != "one link");
    many.map(|(name, mut soft, slices)| {
        soft.rough = true;
        (name, soft, slices)
    })
}

fn beside(world: &World, id: SoftId) -> bool {
    let mut each = world.presses().iter();
    each.any(|press| {
        assert!(press.force.is_finite() && press.impulse.is_finite());
        assert!(press.force < 1e6, "{press:?}");
        press.soft == id || press.other == Some(id.into())
    })
}

#[derive(Clone, Copy, Debug)]
struct Way {
    secs: f32,
    tilt: f32,
    spin: f32,
    deep: f32,
    high: bool,
}

const WAY: Way = Way {
    secs: 0.08,
    tilt: 0.7,
    spin: 0.0,
    deep: 0.04,
    high: false,
};

impl Way {
    fn stops(self) -> [Vec3; 5] {
        let along = Quat::from_rotation_z(self.tilt) * Vec3::Y;
        let [from, to] = if self.high {
            let from = Vec3::Y * 0.1425 - along * 0.186;
            [from, from - along * 0.04]
        } else {
            [Vec3::X * 0.12, Vec3::X * 0.16]
        };
        let [near, far] = [0.12, 0.14].map(|off| Vec3::Z * off);
        let through = Vec3::NEG_Z * self.deep;
        [
            from + near,
            from + through,
            to + through,
            to + far,
            to + far,
        ]
    }
}

fn passes(both: [&Own; 2], way: Way, rate: f32) {
    let told = format!(
        "{} (rough: {}) and {} (rough: {}) at {rate}, {way:?}",
        both[0].0, both[0].1.rough, both[1].0, both[1].1.rough
    );
    let (mut world, pair) = pair(both[0], both[1]);
    let (ends, secs) = (way.stops(), way.secs);
    let id = pair[1].0;
    let mut met = false;
    for _ in 0..2 {
        world.lead(id, &tilted(ends[0], way.tilt, 0.0), 0.06);
        world.step(rate.recip(), &none);
    }
    for (nth, two) in (0_u8..).zip(ends.windows(2)) {
        let steps = (1_u16..).map(|step| f32::from(step) / rate / secs);
        for share in steps.take_while(|share| *share < 1.0 + 1.0 / rate / secs) {
            let share = share.min(1.0);
            let at = two[0].lerp(two[1], share);
            let spin = way.spin * (f32::from(nth) + share);
            world.lead(id, &tilted(at, way.tilt, spin), 0.06);
            world.step(rate.recip(), &none);
            assert!(!crossed(&world, &pair), "{told}: way {nth}, {share}");
            met |= beside(&world, id);
        }
    }
    assert!(met, "{told}: they never met");
    let ids = pair.each_ref().map(|own| own.0);
    let [one, other] = ids.map(|id| world.soft(id).unwrap().centre());
    assert!(other.z > one.z, "{told}: {one} {other}");
}

fn any_two_pass(rate: f32) {
    let smooth = kinds();
    for one in &smooth {
        for other in &smooth {
            for (secs, spin) in [(0.5, 0.0), (0.08, 0.0), (0.04, 0.0), (0.2, 0.15)] {
                passes([one, other], Way { secs, spin, ..WAY }, rate);
            }
        }
        for other in rough() {
            for (secs, spin) in [(0.08, 0.0), (0.2, 0.15)] {
                passes([one, &other], Way { secs, spin, ..WAY }, rate);
                passes([&other, one], Way { secs, spin, ..WAY }, rate);
            }
        }
    }
}

#[test]
fn any_two_that_cross_slide_and_part_slowly_fast_or_turned_stay_on_their_side_at_24() {
    any_two_pass(24.0);
}

#[test]
fn any_two_that_cross_slide_and_part_slowly_fast_or_turned_stay_on_their_side_at_60() {
    any_two_pass(60.0);
}

#[test]
fn any_two_that_cross_slide_and_part_slowly_fast_or_turned_stay_on_their_side_at_96() {
    any_two_pass(96.0);
}

#[test]
fn any_two_that_cross_slide_and_part_slowly_fast_or_turned_stay_on_their_side_at_144() {
    any_two_pass(144.0);
}

fn any_two_pass_at(rate: f32, tilts: &[f32]) {
    let all = kinds();
    for tilt in tilts.iter().copied() {
        let deep = if tilt < 0.5 { 0.02 } else { 0.04 };
        let high = Way {
            tilt,
            deep,
            high: true,
            ..WAY
        };
        for both in all
            .iter()
            .flat_map(|one| all.iter().map(move |other| [one, other]))
        {
            passes(both, high, rate);
            if (1.0..1.25).contains(&tilt) {
                passes(
                    both,
                    Way {
                        high: false,
                        ..high
                    },
                    rate,
                );
            }
        }
    }
}

#[test]
fn any_two_that_cross_at_any_angle_stay_on_their_side_at_24() {
    any_two_pass_at(24.0, &[0.3, 1.2, 1.8, 2.4, 3.0]);
}

#[test]
fn any_two_that_cross_at_any_angle_stay_on_their_side_at_60() {
    any_two_pass_at(60.0, &[0.4, 1.2, 2.8]);
}

#[test]
fn any_two_that_cross_at_any_angle_stay_on_their_side_at_96() {
    any_two_pass_at(96.0, &[1.1, 2.2]);
}

#[test]
fn any_two_that_cross_at_any_angle_stay_on_their_side_at_144() {
    any_two_pass_at(144.0, &[1.2, 2.6]);
}

#[test]
fn a_blade_and_a_strap_of_one_link_that_cross_just_over_a_held_end_stay_on_their_side() {
    let all = kinds();
    for rate in [24.0, 60.0, 96.0, 144.0] {
        passes([&all[1], &all[4]], Way { tilt: 1.3, ..WAY }, rate);
    }
}

#[test]
fn a_thing_of_one_link_that_is_led_across_a_held_end_goes_up_with_it_and_not_through() {
    let all = kinds();
    for one in [1, 3, 4, 5] {
        for (tilt, secs) in [(1.5, 0.5), (1.5, 0.08), (1.6, 0.5), (1.6, 0.08)] {
            let way = Way {
                tilt,
                secs,
                deep: 0.01,
                ..WAY
            };
            for rate in [24.0, 60.0, 96.0, 144.0] {
                passes([&all[one], &all[4]], way, rate);
            }
        }
    }
}

#[test]
fn what_is_held_stays_under_what_is_led_near_its_held_end_deep_or_fast_or_slowly() {
    let all = kinds();
    for (pair, tilt, deep, secs) in [
        ([1, 4], 1.3, 0.02, 0.08),
        ([1, 4], 1.4, 0.01, 0.5),
        ([1, 2], 1.4, 0.04, 0.08),
        ([4, 4], 1.2, 0.02, 0.5),
    ] {
        let way = Way {
            secs,
            tilt,
            deep,
            ..WAY
        };
        for rate in [24.0, 60.0, 96.0, 144.0] {
            passes(pair.map(|own| &all[own]), way, rate);
        }
    }
}

#[test]
fn an_ear_that_is_drawn_over_a_held_end_rolls_no_further_through_it() {
    let all = kinds();
    for (one, tilt) in [(4, 1.5), (4, 1.6), (5, 1.5), (5, 1.6), (5, 1.7)] {
        let way = Way {
            tilt,
            secs: 0.5,
            ..WAY
        };
        for rate in [24.0, 60.0] {
            passes([&all[one], &all[2]], way, rate);
        }
    }
}

fn woken([sleeper, mover]: [&Own; 2], rate: f32, up: f32) {
    let told = format!(
        "{} (rough: {}) by {} (rough: {}), {up} up it, at {rate}",
        sleeper.0, sleeper.1.rough, mover.0, mover.1.rough
    );
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let turn = Quat::from_rotation_z(1.2);
    let from = Vec3::new(0.0, 0.2, 0.03) - turn * (Vec3::Y * up);
    let places = [(Vec3::ZERO, Quat::IDENTITY), (from, turn)];
    let mut places = places.into_iter();
    let both = [sleeper, mover].map(|(_, soft, slices)| {
        let (at, turn) = places.next().unwrap();
        let own = soft.clone().held(Vec3::ZERO).placed(at, turn);
        (world.add_soft(own), Sheet::of(soft, slices))
    });
    let [one, other] = both.each_ref().map(|own| own.0);
    let asleep = |world: &World| world.soft(one).unwrap().asleep();
    let ticks = |secs: f32| (1_u16..).take_while(move |tick| f32::from(*tick) < secs * rate + 1.0);
    for _ in ticks(2.0) {
        world.step(rate.recip(), &none);
    }
    assert!(asleep(&world), "{told}: it never slept");
    let mut met = false;
    for tick in ticks(0.2) {
        let gone = (f32::from(tick) / (0.05 * rate)).min(1.0);
        let at = from - Vec3::Z * (0.05 * gone);
        world.lead(other, &|own| at + turn * own, 0.05);
        world.step(rate.recip(), &none);
        met |= beside(&world, other);
        assert!(!met || !asleep(&world), "{told}: struck, and it sleeps on");
        assert!(!crossed(&world, &both), "{told}: step {tick}");
    }
    assert!(met && !asleep(&world), "{told}: it met {met}");
}

#[test]
fn one_that_sleeps_wakes_and_gives_way_when_the_held_end_of_another_moves_across_it() {
    let smooth = kinds();
    for rate in [24.0_f32, 60.0, 96.0, 144.0] {
        for mover in &smooth {
            for sleeper in &smooth {
                woken([sleeper, mover], rate, 0.0);
                woken([sleeper, mover], rate, 0.1);
            }
            for sleeper in rough() {
                woken([&sleeper, mover], rate, 0.0);
            }
        }
    }
}

#[test]
fn a_rough_one_is_met_from_half_a_link_off_what_holds_it_on() {
    let all = kinds();
    let thin = all.iter().find(|own| own.0 == "a stem").unwrap();
    let turn = Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2);
    for (links, ups) in [
        (8, [0.0125, 0.0225, 0.03, 0.045]),
        (4, [0.03, 0.0415, 0.05, 0.08]),
    ] {
        for rate in [24.0_f32, 60.0, 96.0, 144.0] {
            for (nth, up) in ups.into_iter().enumerate() {
                let slices = all[0].2.clone();
                let mut strap = Soft::bendy(slices, Vec3::X, 300.0, links);
                strap.rough = true;
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                world.add_soft(strap.held(Vec3::ZERO));
                let own = thin.1.clone().held(Vec3::ZERO);
                let from = Vec3::new(-0.12, up, 0.03);
                let id = world.add_soft(own.placed(from, turn));
                let mut met = false;
                let steps = (1_u16..).map(|step| f32::from(step) / (0.2 * rate));
                for share in steps.take_while(|share| *share <= 1.0) {
                    let at = from - Vec3::Z * (0.06 * share);
                    world.lead(id, &|own| at + turn * own, 0.05);
                    world.step(rate.recip(), &none);
                    met |= beside(&world, id);
                }
                assert_eq!(met, nth > 0, "{links} links, {up} up, at {rate}");
            }
        }
    }
}

#[test]
fn what_a_push_cannot_move_is_never_pushed_without_end() {
    for rate in [24.0_f32, 60.0, 96.0, 144.0] {
        for own in &kinds() {
            for off in [0.0, 0.001] {
                let (mut world, both) = pair(own, own);
                let ids = both.each_ref().map(|own| own.0);
                let across = Quat::from_rotation_z(1.2);
                let soft = world.soft_mut(ids[1]).unwrap();
                soft.put(Vec3::Z * off, across);
                for _ in 0..4_u8 {
                    world.step(rate.recip(), &none);
                    beside(&world, ids[1]);
                }
                for id in ids {
                    let soft = world.soft(id).unwrap();
                    assert!(soft.velocity().length() < 9.0, "{} at {rate}", own.0);
                    assert!(matches!(id.into(), Thing::Soft(_)) && soft.centre().is_finite());
                }
            }
        }
    }
}

#[test]
fn what_two_push_is_what_it_makes_them_slower_however_fast_they_come() {
    let all = kinds();
    for rate in [24.0_f32, 60.0, 144.0] {
        for fast in [0.2, 1.0, 2.0, 4.0] {
            let mut world = World::default();
            world.gravity = Vec3::ZERO;
            let speed = Vec3::NEG_Z * fast;
            let ids = [(0, Vec3::ZERO, 0.0), (5, speed, 1.57)].map(|(own, speed, turn)| {
                let mut soft = all[own].1.clone();
                soft.drag = 0.0;
                let turn = Quat::from_rotation_z(turn);
                let middle = turn * (Vec3::Y * 0.15);
                let far = Vec3::Z * if own > 0 { 0.02 } else { 0.0 };
                let mut soft = soft.placed(far - middle, turn);
                soft.throw(speed, Vec3::ZERO);
                world.add_soft(soft)
            });
            let goes = |world: &World| world.soft(ids[1]).unwrap().velocity();
            let mass = world.soft(ids[1]).unwrap().mass();
            let (mut pushed, mut met) = (0.0, false);
            for _ in 0..40_u8 {
                world.step(rate.recip(), &none);
                let each = world.presses().iter().filter(|press| press.other.is_some());
                pushed += each.map(|press| press.force / rate).sum::<f32>();
                met |= beside(&world, ids[1]);
            }
            let lost = (goes(&world) - speed).length() * mass;
            let told = format!("{fast} m/s at {rate}: {pushed} for {lost}");
            assert!(met && (pushed - lost).abs() < lost * 0.1, "{told}");
        }
    }
}
