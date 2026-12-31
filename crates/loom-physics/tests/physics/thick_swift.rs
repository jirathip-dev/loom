use crate::thick::{DEEP, RATES, bed, dough, kinds, low, mud, part, pass, places, snow};
use crate::{block, dense, flat, free, none, orb, weightless};
use loom_physics::{Kind, Matter, Piece, PieceId, Quat, Thick, Vec3, World};

const LUMP: Vec3 = Vec3::new(0.03, 0.05, 0.05);

fn throws((name, matter): (&str, Matter)) {
    let ways = [(2.0, 0.0), (8.0, 1.5), (40.0, 0.0)];
    for (own, dt) in RATES.into_iter().enumerate() {
        for (speed, lead) in [ways[own], ways[(own + 1) % 3]] {
            let told = format!("{name} {dt} {speed} {lead}");
            let (mut world, mut thick) = bed(matter, 0.02);
            let high = DEEP + 0.1 + speed * dt * lead;
            let mut ball = free(dense(orb(0.04), 1000.0), Vec3::Y * high);
            ball.velocity = Vec3::NEG_Y * speed;
            let id = world.add(ball);
            let (mut least, mut up, mut took) = (1.0_f32, 0.0_f32, 0.0);
            while took < 6.0 && !thick.asleep() || took < 0.3 {
                pass((&mut world, &mut thick), &flat, dt, dt);
                least = least.min(low(&world, id, 0.04));
                up = up.max(world.piece(id).unwrap().velocity.y);
                took += dt;
            }
            assert!(least > 0.02, "{told}: {least}");
            assert!(up < 1.6, "{told}: thrown back at {up}");
            let end = low(&world, id, 0.04);
            assert!(end < DEEP - 1e-3, "{told}: no dent at {end}");
            assert!(world.piece(id).unwrap().asleep(), "{told}: it still rolls");
        }
    }
}

#[test]
fn what_is_thrown_into_snow_is_slowed_in_its_own_dent_however_fast_it_comes() {
    throws(("snow", snow()));
}

#[test]
fn what_is_thrown_into_mud_is_slowed_in_its_own_dent_however_fast_it_comes() {
    throws(("mud", mud()));
}

#[test]
fn what_is_thrown_into_dough_is_slowed_in_its_own_dent_however_fast_it_comes() {
    throws(("dough", dough()));
}

fn hangs(matter: Matter) -> (World, Thick) {
    let world = weightless();
    let mut thick = Thick::live(matter);
    let came = thick.fill(part(LUMP, Vec3::ZERO), Vec3::ZERO, &world, &none);
    assert!(came > 0.0);
    (world, thick)
}

fn moved(world: &mut World, half: Vec3, at: Vec3) -> PieceId {
    let own = Piece::new(Kind::Moved, [block(half)]);
    world.add(own.placed(at, Quat::IDENTITY))
}

fn sides(thick: &Thick) -> [f32; 2] {
    let skin = thick.skin().places;
    let each = skin.iter().map(|to| to.x);
    each.fold([f32::INFINITY, f32::NEG_INFINITY], |[low, high], x| {
        [low.min(x), high.max(x)]
    })
}

#[test]
fn a_wall_takes_the_matter_along_however_fast_and_thin_it_is() {
    for (name, matter) in kinds() {
        for speed in [0.3, 3.0, 12.0, 45.0] {
            for half in [0.004, 0.03] {
                for dt in RATES {
                    let told = format!("{name} {speed} {half} {dt}");
                    let (mut world, mut thick) = hangs(matter);
                    let mut at = -0.05 - half;
                    let id = moved(&mut world, Vec3::new(half, 0.15, 0.15), Vec3::X * at);
                    pass((&mut world, &mut thick), &none, dt, dt);
                    let mut touched = false;
                    while at < 0.06 {
                        at += speed * dt;
                        world.carry(id, Vec3::X * at, Quat::IDENTITY, dt);
                        pass((&mut world, &mut thick), &none, dt, dt);
                        touched |= thick.loads().iter().any(|own| own.on == Some(id.into()));
                        let [least, _] = sides(&thick);
                        let off = least - at - half;
                        assert!(off > -0.008, "{told}: {least} at {at}");
                    }
                    assert!(touched, "{told}: no touch");
                }
            }
        }
    }
}

#[test]
fn a_wall_that_stops_short_in_the_tick_has_hit_the_matter_too() {
    for (name, matter) in kinds() {
        for speed in [4.0, 20.0] {
            for dt in RATES {
                let told = format!("{name} {speed} {dt}");
                let (mut world, mut thick) = hangs(matter);
                let stop = Piece::new(Kind::Fixed, [block(Vec3::new(0.005, 0.2, 0.01))]);
                world.add(stop.placed(Vec3::new(0.07, 0.0, 0.1), Quat::IDENTITY));
                let wall = dense(block(Vec3::new(0.005, 0.15, 0.15)), 2000.0);
                let mut own = free(wall, Vec3::X * -0.06);
                own.surface.bounce = 0.0;
                let id = world.add(own);
                pass((&mut world, &mut thick), &none, dt, dt);
                world.piece_mut(id).unwrap().velocity = Vec3::X * speed;
                pass((&mut world, &mut thick), &none, dt, 0.1);
                let x = world.piece(id).unwrap().centre().x;
                let [least, _] = sides(&thick);
                assert!(least > x, "{told}: matter at {least}, wall at {x}");
            }
        }
    }
}

#[test]
fn a_blade_that_turns_fast_takes_along_what_it_sweeps_over() {
    for (name, matter) in kinds() {
        for spin in [5.0, 30.0, 120.0] {
            for dt in RATES {
                let told = format!("{name} {spin} {dt}");
                let (mut world, mut thick) = hangs(matter);
                let blade = part(Vec3::new(0.004, 0.13, 0.08), Vec3::Y * -0.1);
                let hub = Vec3::Y * 0.15;
                let turn = |angle: f32| Quat::from_rotation_z(angle);
                let own = Piece::new(Kind::Moved, [blade]).placed(hub, turn(-1.0));
                let id = world.add(own);
                let mut angle = -1.0;
                pass((&mut world, &mut thick), &none, dt, dt);
                while angle < 0.5 {
                    angle = f32::min(angle + spin * dt, 0.5);
                    world.carry(id, hub, turn(angle), dt);
                    pass((&mut world, &mut thick), &none, dt, dt);
                }
                let skin = thick.skin().places;
                let behind = skin.iter().map(|at| (turn(-angle) * (*at - hub)).x);
                let least = behind.fold(f32::INFINITY, f32::min);
                assert!(least > -0.014, "{told}: {least} behind it");
            }
        }
    }
}

#[test]
fn a_thin_wall_keeps_what_is_on_its_two_sides_apart() {
    for (name, matter) in kinds() {
        for thin in [0.0005, 0.004] {
            for dt in RATES {
                let told = format!("{name} {thin} {dt}");
                let mut world = weightless();
                moved(&mut world, Vec3::new(thin, 0.2, 0.2), Vec3::ZERO);
                let mut thick = Thick::live(matter);
                let form = part(Vec3::new(0.06, 0.05, 0.05), Vec3::ZERO);
                thick.fill(form, Vec3::ZERO, &world, &none);
                pass((&mut world, &mut thick), &none, dt, 0.1);
                let right = |thick: &Thick| {
                    let all = places(thick).into_iter().filter(|at| at.x > 0.0);
                    let sum = all.fold([0.0, 0.0], |[count, sum], at| [count + 1.0, sum + at.x]);
                    [sum[0], sum[1] / sum[0]]
                };
                let was = right(&thick);
                let half = Vec3::new(0.02, 0.2, 0.2);
                let mut at = -0.085;
                let press = moved(&mut world, half, Vec3::X * at);
                while at < -0.05 {
                    at += 0.5 * dt;
                    world.carry(press, Vec3::X * at, Quat::IDENTITY, dt);
                    pass((&mut world, &mut thick), &none, dt, dt);
                }
                let now = right(&thick);
                assert!((now[0] - was[0]).abs() < 0.5, "{told}: {was:?} {now:?}");
                assert!((now[1] - was[1]).abs() < 1e-3, "{told}: {was:?} {now:?}");
            }
        }
    }
}
