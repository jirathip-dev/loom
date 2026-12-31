use crate::drops_soft::stuffed;
use crate::thick::{RATES, kinds, lump, mud, part, pass, places, rests, sizes};
use crate::{block, dense, drum, fixed, flat, free, none, orb, weightless};
use loom_physics::{Kind, Matter, Part, Piece, PieceId, Quat, Thick, Thing, Vec2, Vec3, World};

const HALF: Vec3 = Vec3::splat(0.032);

fn floats(matter: Matter, at: Vec3) -> (World, Thick) {
    let world = weightless();
    let mut thick = Thick::live(matter);
    assert!(thick.fill(part(HALF, at), Vec3::ZERO, &world, &none) > 0.0);
    (world, thick)
}

fn moved(world: &mut World, shape: impl Into<Part>, at: Vec3) -> PieceId {
    let own = Piece::new(Kind::Moved, [shape.into()]);
    world.add(own.placed(at, Quat::IDENTITY))
}

fn driven((world, thick): (&mut World, &mut Thick), id: PieceId, [to, speed]: [f32; 2], dt: f32) {
    let mut at = world.piece(id).unwrap().centre().x;
    while at < to {
        at = f32::min(at + speed * dt, to);
        world.carry(id, Vec3::X * at, Quat::IDENTITY, dt);
        pass((world, thick), &none, dt, dt);
    }
}

#[test]
fn what_is_driven_against_a_second_wall_is_stopped_by_that_however_far_off_it_was() {
    for (name, matter) in kinds() {
        for speed in [1.5, 6.0, 12.0, 28.5] {
            for (wall, stands) in [
                (0.005, Kind::Fixed),
                (0.005, Kind::Moved),
                (0.02, Kind::Fixed),
            ] {
                for dt in RATES {
                    let told = format!("{name} {speed} {wall} {stands:?} {dt}");
                    let (mut world, mut thick) = floats(matter, Vec3::ZERO);
                    let id = moved(
                        &mut world,
                        block(Vec3::new(0.005, 0.1, 0.1)),
                        Vec3::X * -0.1,
                    );
                    let own = Piece::new(stands, [block(Vec3::new(wall, 0.12, 0.12))]);
                    let own = own.placed(Vec3::X * (0.4 + wall), Quat::IDENTITY);
                    let other = world.add(own);
                    pass((&mut world, &mut thick), &none, dt, dt);
                    let mut met = false;
                    driven((&mut world, &mut thick), id, [0.375, speed], dt);
                    for _ in 0..8 {
                        met |= thick.loads().iter().any(|own| own.on == Some(other.into()));
                        pass((&mut world, &mut thick), &none, dt, dt);
                    }
                    let all = places(&thick).into_iter();
                    let before = all.filter(|at| at.y.abs().max(at.z.abs()) < 0.12);
                    let most = before.map(|at| at.x).fold(0.0, f32::max);
                    assert!(most < 0.4, "{told}: {most}");
                    assert!(met, "{told}: no touch");
                }
            }
        }
    }
}

#[test]
fn what_is_pushed_by_driven_matter_is_stopped_by_a_wall_too() {
    for (name, matter) in kinds() {
        for speed in [3.0, 12.0] {
            for dt in RATES {
                let told = format!("{name} {speed} {dt}");
                let (mut world, mut thick) = floats(matter, Vec3::ZERO);
                let id = moved(
                    &mut world,
                    block(Vec3::new(0.005, 0.2, 0.2)),
                    Vec3::X * -0.1,
                );
                let ball = world.add(free(dense(orb(0.03), 300.0), Vec3::X * 0.17));
                world.add(fixed(block(Vec3::new(0.005, 0.12, 0.12)), Vec3::X * 0.4));
                pass((&mut world, &mut thick), &none, dt, dt);
                driven((&mut world, &mut thick), id, [0.12, speed], dt);
                pass((&mut world, &mut thick), &none, dt, 0.1);
                let x = world.piece(ball).unwrap().centre().x;
                assert!(x > 0.18 && x < 0.38, "{told}: {x}");
            }
        }
    }
}

fn cushion(at: Vec3) -> loom_physics::Soft {
    stuffed(block(Vec3::new(0.1, 0.05, 0.1)), 0.04).placed(at, Quat::IDENTITY)
}

type Way = fn(&mut World, Thing);

fn takes(world: &mut World, on: Thing) {
    match on {
        Thing::Piece(id) => assert!(world.remove(id).is_some()),
        Thing::Soft(id) => assert!(world.remove_soft(id).is_some()),
    }
}

fn shifts(world: &mut World, on: Thing) {
    match on {
        Thing::Piece(id) => world.put(id, Vec3::X * 0.9 + Vec3::Y * 0.05, Quat::IDENTITY),
        Thing::Soft(id) => {
            let own = world.soft_mut(id).unwrap();
            own.put(Vec3::X * 0.9 + Vec3::Y * 0.05, Quat::IDENTITY);
        }
    }
}

fn shrinks(world: &mut World, on: Thing) {
    if let Thing::Piece(id) = on {
        let own = world.piece_mut(id).unwrap();
        let low = part(Vec3::new(0.1, 0.02, 0.1), Vec3::Y * -0.03);
        *own = Piece::new(own.kind, [low]).placed(Vec3::Y * 0.05, Quat::IDENTITY);
    }
}

#[test]
fn it_falls_once_what_it_sleeps_on_is_gone_put_elsewhere_or_made_lower() {
    let ways: [(&str, Way); 3] = [("gone", takes), ("put", shifts), ("lower", shrinks)];
    for (name, matter) in kinds() {
        for dt in RATES {
            for (what, way) in ways {
                for kind in [Some(Kind::Fixed), Some(Kind::Moved), Some(Kind::Free), None] {
                    if kind.is_none() && what == "lower" {
                        continue;
                    }
                    let told = format!("{name} {dt} {kind:?} {what}");
                    let mut world = World::default();
                    let at = Vec3::Y * 0.05;
                    let on: Thing = if let Some(kind) = kind {
                        let own = Piece::new(kind, [block(Vec3::new(0.1, 0.05, 0.1))]);
                        world.add(own.placed(at, Quat::IDENTITY)).into()
                    } else {
                        world.add_soft(cushion(at)).into()
                    };
                    let mut thick = Thick::live(matter);
                    let form = part(Vec3::splat(0.04), Vec3::Y * 0.145);
                    assert!(thick.fill(form, Vec3::ZERO, &world, &flat) > 0.0);
                    rests((&mut world, &mut thick), dt, 6.0, &told);
                    let high = sizes(&thick)[0].y;
                    assert!(high > 0.07, "{told}: {high}");
                    way(&mut world, on);
                    pass((&mut world, &mut thick), &flat, dt, 0.5);
                    let low = sizes(&thick)[0].y;
                    let due = if what == "lower" { 0.04 } else { 0.0 };
                    assert!((low - due).abs() < 0.01, "{told}: it hangs at {low}");
                    let told_of = thick.loads().iter().any(|own| own.on == Some(on));
                    assert_eq!(told_of, what == "lower", "{told}");
                }
            }
        }
    }
}

#[test]
fn it_wakes_for_a_wall_that_is_put_into_it_and_sleeps_on_beside_what_stays() {
    for dt in RATES {
        for put in [false, true] {
            let (mut world, mut thick) = lump(mud(), Vec3::splat(0.04), Vec3::Y * 0.045);
            let wall = fixed(block(Vec3::new(0.005, 0.2, 0.2)), Vec3::X * 0.9);
            let id = put.then(|| world.add(wall.clone()));
            rests((&mut world, &mut thick), dt, 4.0, "alone");
            for _ in 0..3 {
                pass((&mut world, &mut thick), &flat, dt, dt);
                pass((&mut world, &mut thick), &flat, 0.05, 0.05);
                assert!(thick.asleep(), "{dt}");
            }
            match id {
                Some(id) => world.put(id, Vec3::X * 0.016, Quat::IDENTITY),
                None => drop(world.add(wall.placed(Vec3::X * 0.016, Quat::IDENTITY))),
            }
            pass((&mut world, &mut thick), &flat, dt, 0.3);
            let inside = places(&thick)
                .into_iter()
                .filter(|at| (at.x - 0.016).abs() < 0.003);
            assert_eq!(inside.count(), 0, "{dt} {put}");
        }
    }
}

#[test]
fn none_is_filled_into_the_ground_however_steep_that_is() {
    for steep in [0.0, 0.6, 0.98, 1.0, 1.05, 1.2, 3.0, 8.0_f32] {
        for turn in [0.0, 0.4, 2.0_f32] {
            let way = Vec2::from_angle(turn);
            let ground = |at: Vec2| at.dot(way) * steep;
            let over = |at: Vec3| (at.y - ground(Vec2::new(at.x, at.z))) / steep.hypot(1.0);
            let world = World::default();
            let fills = |at: Vec3| {
                let mut thick = Thick::live(mud());
                let came = thick.fill(part(Vec3::splat(0.04), at), Vec3::ZERO, &world, &ground);
                (came, places(&thick), thick.grain())
            };
            let out = Vec3::new(-way.x * steep, 1.0, -way.y * steep).normalize();
            let told = format!("{steep} {turn}");
            for deep in [0.08, 0.15, 5.0] {
                assert_eq!(fills(out * -deep).0, 0.0, "{told} {deep}");
            }
            let (whole, ..) = fills(out * 0.09);
            assert!((whole - 5.12e-4).abs() < 1e-5, "{told}: {whole}");
            let (some, all, grain) = fills(Vec3::ZERO);
            assert!(some > 0.2 * whole && some < 0.6 * whole, "{told}: {some}");
            let least = all.into_iter().map(over).fold(f32::INFINITY, f32::min);
            assert!(least > 0.35 * grain, "{told}: {least}");
        }
    }
}

#[test]
fn what_was_cleared_knows_nothing_of_where_things_were() {
    for (name, matter) in kinds() {
        for dt in RATES {
            for (soft, same) in [(false, false), (false, true), (true, false), (true, true)] {
                let told = format!("{name} {dt} {soft} {same}");
                let adds = |world: &mut World, x: f32| -> Thing {
                    if soft {
                        let ball = stuffed(orb(0.04), 0.04);
                        return world
                            .add_soft(ball.placed(Vec3::X * x, Quat::IDENTITY))
                            .into();
                    }
                    moved(world, block(Vec3::new(0.005, 0.1, 0.1)), Vec3::X * x).into()
                };
                let mut world = weightless();
                let on = adds(&mut world, -0.3);
                let mut thick = Thick::live(matter);
                thick.fill(part(HALF, Vec3::Y), Vec3::ZERO, &world, &none);
                pass((&mut world, &mut thick), &none, dt, 3.0 * dt);
                thick.clear(&mut world);
                if same {
                    for _ in 0..60 {
                        match on {
                            Thing::Piece(id) => {
                                let at = world.piece(id).unwrap().centre() + Vec3::X * 0.01;
                                world.carry(id, at, Quat::IDENTITY, dt);
                            }
                            Thing::Soft(id) => {
                                let own = world.soft_mut(id).unwrap();
                                own.throw(Vec3::X * 0.01 / dt, Vec3::ZERO);
                            }
                        }
                        world.step(dt, &none);
                    }
                    match on {
                        Thing::Piece(id) => world.piece_mut(id).unwrap().velocity = Vec3::ZERO,
                        Thing::Soft(id) => {
                            world.soft_mut(id).unwrap().throw(Vec3::ZERO, Vec3::ZERO);
                        }
                    }
                } else {
                    world = weightless();
                    adds(&mut world, 0.3);
                }
                let mut fresh = Thick::live(matter);
                let ends = [&mut fresh, &mut thick].map(|thick| {
                    let mut world = world.clone();
                    thick.fill(part(HALF, Vec3::ZERO), Vec3::ZERO, &world, &none);
                    pass((&mut world, thick), &none, dt, dt);
                    assert_eq!(thick.loads(), [], "{told}");
                    thick.frame()
                });
                assert_eq!(ends[0], ends[1], "{told}");
            }
        }
    }
}

fn whirled(matter: Matter, spin: f32, dt: f32, told: &str) -> f32 {
    let (mut world, mut thick) = floats(matter, Vec3::new(0.0, -0.1, 0.0));
    let own = Piece::new(Kind::Moved, [block(Vec3::new(0.15, 0.005, 0.05))]);
    let id = world.add(own);
    pass((&mut world, &mut thick), &none, dt, dt);
    world.piece_mut(id).unwrap().spin = Vec3::Z * spin;
    let mut left = std::f32::consts::TAU;
    let mut push = 0.0;
    while left > 0.0 {
        pass((&mut world, &mut thick), &none, dt, dt);
        left -= spin.abs() * dt;
        let own = thick.loads().iter().filter(|own| own.on == Some(id.into()));
        push += own.map(|own| own.push.length() * dt).sum::<f32>();
    }
    assert!(push > 0.0, "{told}: it was missed");
    let all = places(&thick).into_iter();
    let [count, sum] = all.fold([0.0, 0.0], |[count, sum], at| [count + 1.0, sum + at.x]);
    sum / count * spin.signum()
}

#[test]
fn a_blade_meets_all_it_sweeps_over_however_far_it_turns_in_a_step() {
    let turn = std::f32::consts::TAU;
    for (name, matter) in kinds() {
        for spin in [20.0, 60.0, 1200.0 * turn / 60.0, 24.0 * turn, 144.0] {
            for way in [1.0, -1.0] {
                for dt in RATES {
                    let told = format!("{name} {spin} {way} {dt}");
                    let far = whirled(matter, spin * way, dt, &told);
                    assert!(far > 0.01, "{told}: it was hit the other way, {far}");
                }
            }
        }
    }
}

fn off(shape: &str, half: Vec3, at: Vec3) -> f32 {
    if shape == "block" {
        let out = at.abs() - half;
        return out.max(Vec3::ZERO).length() + out.max_element().min(0.0);
    }
    let out = Vec2::new(Vec2::new(at.x, at.z).length() - half.x, at.y.abs() - half.y);
    out.max(Vec2::ZERO).length() + out.max_element().min(0.0)
}

#[test]
fn what_it_touches_on_a_thing_that_turns_is_told_on_the_outside_of_that() {
    let sizes = [
        ("block", Vec3::new(0.1, 0.005, 0.05)),
        ("block", Vec3::splat(0.04)),
        ("drum", Vec3::new(0.04, 0.05, 0.04)),
    ];
    for (name, matter) in kinds() {
        for (shape, half) in sizes {
            for spin in [0.0, 5.0, 30.0, 125.0] {
                for dt in RATES {
                    for kind in [Kind::Moved, Kind::Free, Kind::Fixed] {
                        let told = format!("{name} {shape} {half} {spin} {dt} {kind:?}");
                        let (mut world, mut thick) = floats(matter, Vec3::Y * -(half.y + 0.04));
                        if kind == Kind::Fixed {
                            world.gravity = Vec3::new(9.0, 9.81, 0.0);
                        }
                        let form = if shape == "block" {
                            block(half)
                        } else {
                            drum(half.y, half.x)
                        };
                        let mut own = Piece::new(kind, [dense(form, 2000.0)]);
                        (own.spin, own.velocity) = (Vec3::new(0.0, 0.0, spin), Vec3::Y * -0.5);
                        let id = world.add(own);
                        let mut count = 0;
                        let mut left = 0.12;
                        while left > 0.0 {
                            pass((&mut world, &mut thick), &none, dt, dt);
                            left -= dt;
                            let all = thick.loads().iter();
                            for own in all.filter(|own| own.on == Some(id.into())) {
                                count += 1;
                                let off = off(shape, half, own.at);
                                assert!(off.abs() < 2e-4, "{told}: {off} at {}", own.at);
                            }
                        }
                        assert!(count > 0, "{told}");
                    }
                }
            }
        }
    }
}
