use crate::drops_soft::{leaf, sheet};
use crate::thick::{DEEP, RATES, bed, dough, high, kinds, mud, part, pass, places, rests, snow};
use crate::{TICK, block, capsule, dense, flat, none, orb, weightless};
use loom_physics::{Kind, Load, Matter, Part, Piece, Quat, Soft, SoftId, Thick, Vec2, Vec3, World};

fn ball(density: f32) -> Soft {
    Soft::stuffed([dense(orb(0.04), density)], 0.03)
}

fn hand(density: f32) -> Soft {
    let finger = |x: f32| Part {
        at: Vec3::new(x, -0.05, 0.0),
        ..dense(capsule(0.03, 0.012), density)
    };
    let palm = dense(block(Vec3::new(0.045, 0.03, 0.02)), density);
    let parts = [palm, finger(-0.036), finger(0.0), finger(0.036)];
    Soft::stuffed(parts, 0.02)
}

fn each() -> [(&'static str, Soft); 4] {
    let mut leaf = leaf(0.1, 0.06, 0.002, 5);
    leaf.let_go();
    [
        ("ball", ball(400.0)),
        ("hand", hand(900.0)),
        ("cloth", sheet(0.08)),
        ("leaf", leaf),
    ]
}

fn ends_of(world: &World, id: SoftId) -> [f32; 2] {
    let soft = world.soft(id).unwrap();
    let highs = soft.skin().map(|(at, _)| at.y);
    highs.fold([f32::INFINITY, f32::NEG_INFINITY], |[low, high], y| {
        assert!(y.is_finite());
        [low.min(y), high.max(y)]
    })
}

fn over(soft: Soft, high: f32) -> Soft {
    let middle = soft.centre();
    soft.placed(
        Vec3::Y * high - Vec3::new(middle.x, 0.0, middle.z),
        Quat::IDENTITY,
    )
}

fn rested((name, matter): (&str, Matter), rates: [f32; 4]) {
    for ((what, soft), dt) in each().into_iter().zip(rates) {
        let told = format!("{name} {what} {dt}");
        let (mut world, mut thick) = bed(matter, 0.02);
        let id = world.add_soft(over(soft, DEEP + 0.1));
        pass((&mut world, &mut thick), &flat, dt, 0.4);
        rests((&mut world, &mut thick), dt, 4.0, &told);
        assert!(world.soft(id).unwrap().asleep(), "{told}: it still sways");
        let [low, top] = ends_of(&world, id);
        assert!(low > 0.03 && top > DEEP - 0.01, "{told}: {low} to {top}");
        pass((&mut world, &mut thick), &flat, dt, 0.3);
        assert_eq!(ends_of(&world, id), [low, top], "{told}: it crept");
    }
}

#[test]
fn soft_things_lie_on_it_and_come_to_rest() {
    let [film, live, fine] = RATES;
    let rates = [
        [film, live, fine, live],
        [live, fine, film, fine],
        [fine, film, live, film],
    ];
    for (own, rates) in kinds().into_iter().zip(rates) {
        rested(own, rates);
    }
}

fn flung((name, matter): (&str, Matter)) {
    for (own, (what, soft)) in each().into_iter().enumerate() {
        for dt in [RATES[own % 3], RATES[(own + 1) % 3]] {
            let told = format!("{name} {what} {dt}");
            let (mut world, mut thick) = bed(matter, 0.02);
            let mut own = over(soft.clone(), DEEP + 0.1);
            own.throw(Vec3::NEG_Y * 25.0, Vec3::ZERO);
            let id = world.add_soft(own);
            let (mut least, mut took) = (1.0_f32, 0.0);
            while took < 0.4 {
                pass((&mut world, &mut thick), &flat, dt, dt);
                least = least.min(ends_of(&world, id)[0]);
                took += dt;
            }
            let due = if what == "ball" { 0.0 } else { 0.025 };
            assert!(least > due, "{told}: {least}");
            let goes = world.soft(id).unwrap().velocity();
            assert!(goes.length() < 4.0, "{told}: still at {goes}");
            let highest = places(&thick).iter().map(|at| at.y).fold(0.0, f32::max);
            assert!(highest < DEEP + 0.15, "{told}: {highest}");
        }
    }
}

#[test]
fn soft_things_flung_at_snow_stay_on_their_side() {
    flung(("snow", snow()));
}

#[test]
fn soft_things_flung_at_mud_and_dough_stay_on_their_side() {
    flung(("mud", mud()));
    flung(("dough", dough()));
}

#[test]
fn a_heavy_soft_thing_leaves_a_deeper_print_than_a_light_one() {
    for (name, matter) in kinds() {
        let [light, heavy] = [100.0, 1500.0].map(|density| {
            let (mut world, mut thick) = bed(matter, 0.02);
            let was = high(&thick, Vec2::ZERO, 0.02);
            let id = world.add_soft(over(ball(density), DEEP + 0.1));
            pass((&mut world, &mut thick), &flat, TICK, 0.4);
            rests((&mut world, &mut thick), TICK, 4.0, name);
            world.remove_soft(id);
            pass((&mut world, &mut thick), &flat, TICK, 0.3);
            was - high(&thick, Vec2::ZERO, 0.02)
        });
        assert!(
            heavy > 2e-3 && heavy > 2.0 * light,
            "{name}: {light} {heavy}"
        );
    }
}

fn parts_two((name, matter): (&str, Matter), what: &str, soft: &Soft) {
    for speed in [0.3, 3.0] {
        for dt in RATES {
            let told = format!("{name} {what} {speed} {dt}");
            let mut world = weightless();
            let turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            let id = world.add_soft(soft.clone().placed(turn * -soft.centre(), turn));
            let mut thick = Thick::live(matter);
            let form = part(Vec3::new(0.055, 0.05, 0.05), Vec3::ZERO);
            thick.fill(form, Vec3::ZERO, &world, &none);
            let half = Vec3::new(0.02, 0.2, 0.2);
            let mut at = -0.08;
            let own = Piece::new(Kind::Moved, [block(half)]);
            let press = world.add(own.placed(Vec3::X * at, Quat::IDENTITY));
            let place = |world: &World, by: Vec3| {
                let soft = world.soft(id).unwrap();
                let near = |at: &Vec3| Vec2::new(at.y - by.y, at.z - by.z).length();
                let all = soft.skin().map(|(at, _)| at);
                all.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap().x
            };
            let count = |world: &World, thick: &Thick, past: f32| {
                let offs = places(thick).into_iter();
                let offs: Vec<f32> = offs.map(|at| at.x - place(world, at)).collect();
                [-1.0, 1.0].map(|way| offs.iter().filter(|off| *off * way > past).count())
            };
            pass((&mut world, &mut thick), &none, dt, dt);
            let was = count(&world, &thick, 0.0);
            while at < -0.02 {
                at += speed * dt;
                world.carry(press, Vec3::X * at, Quat::IDENTITY, dt);
                pass((&mut world, &mut thick), &none, dt, dt);
            }
            let now = count(&world, &thick, 0.008);
            let over = now.iter().zip(was).any(|(now, was)| *now > was);
            assert!(!over, "{told}: {was:?} {now:?}");
            let middle = place(&world, Vec3::ZERO);
            assert!((0.02..0.12).contains(&middle), "{told}: {middle}");
        }
    }
}

#[test]
fn a_cloth_or_a_leaf_with_matter_on_both_sides_goes_along_and_keeps_them_apart() {
    let mut leaf = leaf(0.2, 0.2, 0.002, 5);
    leaf.let_go();
    for own in kinds() {
        parts_two(own, "cloth", &sheet(0.1));
        parts_two(own, "leaf", &leaf);
    }
}

#[test]
fn a_cloth_that_is_held_catches_a_lump_that_is_flung_at_it() {
    for (name, matter) in kinds() {
        for (speed, aside) in [(0.0, 0.0), (5.0, 0.0), (8.0, 0.007), (12.0, 0.013)] {
            for dt in RATES {
                let mut world = World::default();
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let corners = corners.map(|(x, z)| Vec3::new(x, 0.0, z) * 0.12);
                let cloth = corners.into_iter().fold(sheet(0.12), Soft::held);
                let id = world.add_soft(cloth.placed(Vec3::Y * 0.5, Quat::IDENTITY));
                let mut thick = Thick::live(matter);
                let form = part(Vec3::splat(0.04), Vec3::new(aside, 0.6, 0.0));
                thick.fill(form, Vec3::NEG_Y * speed, &world, &none);
                pass((&mut world, &mut thick), &none, dt, 0.4);
                let within = |at: &Vec3| at.x.abs().max(at.z.abs()) < 0.08;
                let all = places(&thick);
                let lows = all.iter().filter(|at| within(at)).map(|at| at.y);
                let low = lows.fold(1.0, f32::min);
                let told = format!("{name} {speed} {dt}");
                let [sags, _] = ends_of(&world, id);
                assert!(low > sags - 0.02, "{told}: {low} under {sags}");
                assert!(sags < 0.5 - 1e-3, "{told}: {sags}");
                let highest = places(&thick).iter().map(|at| at.y).fold(0.0, f32::max);
                assert!(
                    highest < 0.65 + 0.5 * speed * speed / (2.0 * 9.81),
                    "{told}: thrown back to {highest}"
                );
            }
        }
    }
}

#[test]
fn a_soft_hand_that_is_led_into_it_leaves_its_print_however_fast_it_goes() {
    for (name, matter) in kinds() {
        for speed in [0.15, 3.0] {
            for dt in RATES {
                let told = format!("{name} {speed} {dt}");
                let (mut world, mut thick) = bed(matter, 0.02);
                let was = high(&thick, Vec2::ZERO, 0.03);
                let palm = dense(block(Vec3::new(0.05, 0.02, 0.05)), 900.0);
                let id = world.add_soft(Soft::stuffed([palm], 0.025));
                let mut lead = |thick: &mut Thick, ends: [f32; 2]| {
                    let way = ends[1] - ends[0];
                    let mut went = 0.0;
                    while went < way.abs() {
                        went = f32::min(went + speed * dt, way.abs());
                        let to = Vec3::Y * (ends[0] + went * way.signum());
                        world.lead(id, &|at| at + to, 0.01);
                        pass((&mut world, thick), &flat, dt, dt);
                    }
                    ends_of(&world, id)
                };
                let [above, deep] = [DEEP + 0.03, DEEP - 0.02];
                lead(&mut thick, [above + 0.01, above]);
                let [low, _] = lead(&mut thick, [above, deep]);
                assert!(
                    (-1e-3..0.0105).contains(&(low - deep + 0.02)),
                    "{told}: {low}"
                );
                let on = |own: &&Load| own.on == Some(id.into());
                let push: Vec3 = thick.loads().iter().filter(on).map(|own| own.push).sum();
                assert!(
                    push.y > 20.0 && push.y > 4.0 * push.x.hypot(push.z),
                    "{told}: {push}"
                );
                lead(&mut thick, [deep, above + 0.05]);
                let print = was - high(&thick, Vec2::ZERO, 0.03);
                assert!((0.018..0.04).contains(&print), "{told}: {print}");
            }
        }
    }
}

fn bent(world: &World, id: SoftId, at: Vec3) -> f32 {
    let near = |own: &Vec3| Vec2::new(own.x - at.x, own.z - at.z).length();
    let all = world.soft(id).unwrap().skin().map(|(own, _)| own);
    all.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap().y
}

#[test]
fn a_leaf_that_is_held_lets_none_through_that_is_flung_at_it() {
    for (name, matter) in kinds() {
        for (speed, thick_by) in [(0.0, 0.0015), (5.0, 0.0015), (12.0, 0.003)] {
            for dt in RATES {
                let told = format!("{name} {speed} {dt}");
                let mut world = World::default();
                let leaf = leaf(0.24, 0.16, thick_by, 6).held(Vec3::X * 0.24);
                let place = Vec3::new(-0.12, 0.5, 0.0);
                let id = world.add_soft(leaf.placed(place, Quat::IDENTITY));
                let mut thick = Thick::live(matter);
                let form = part(Vec3::splat(0.04), Vec3::Y * 0.56);
                thick.fill(form, Vec3::NEG_Y * speed, &world, &none);
                pass((&mut world, &mut thick), &none, dt, 0.3);
                let all = places(&thick);
                let on = all
                    .iter()
                    .filter(|at| at.x.abs() < 0.1 && at.z.abs() < 0.07);
                let under = on
                    .clone()
                    .filter(|at| at.y < bent(&world, id, **at) - 0.004);
                let (on, under) = (on.count(), under.count());
                assert!(under == 0, "{told}: {under} of {on}");
            }
        }
    }
}
