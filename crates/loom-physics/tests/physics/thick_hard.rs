use crate::thick::{DEEP, RATES, bed, dough, high, kinds, low, mud, pass, rests, snow};
use crate::{TICK, block, dense, flat, free};
use loom_physics::{Kind, Matter, Piece, Quat, Vec2, Vec3};

const FOOT: Vec3 = Vec3::new(0.05, 0.05, 0.08);
const GRAIN: f32 = 0.02;

fn stands(matter: Matter, mass: f32, dt: f32, told: &str) -> [f32; 4] {
    let (mut world, mut thick) = bed(matter, GRAIN);
    pass((&mut world, &mut thick), &flat, dt, 0.3);
    let was = high(&thick, Vec2::ZERO, 0.04);
    let foot = dense(block(FOOT), mass / (8.0 * FOOT.element_product()));
    let id = world.add(free(foot, Vec3::Y * (DEEP + FOOT.y)));
    rests((&mut world, &mut thick), dt, 8.0, told);
    assert!(world.piece(id).unwrap().asleep(), "{told}");
    let deep = DEEP - low(&world, id, FOOT.y);
    world.remove(id);
    pass((&mut world, &mut thick), &flat, dt, 0.1);
    let print = was - high(&thick, Vec2::ZERO, 0.03);
    pass((&mut world, &mut thick), &flat, dt, 1.0);
    let later = was - high(&thick, Vec2::ZERO, 0.03);
    [deep, print, later, high(&thick, Vec2::ZERO, 0.2) - was]
}

fn sinks((name, matter): (&str, Matter), heavy: f32, due: [f32; 2]) {
    let mut last = 0.0;
    for mass in [0.5, heavy * 0.25] {
        let told = format!("{name} {mass} kg");
        let [deep, print, later, _] = stands(matter, mass, TICK, &told);
        assert!(deep > last && deep < due[0], "{told}: {deep} after {last}");
        assert!((print - later).abs() < 1e-3, "{told}: {print} {later}");
        last = deep;
    }
    for dt in RATES {
        let told = format!("{name} {dt} heavy");
        let [deep, print, later, beside] = stands(matter, heavy, dt, &told);
        assert!(
            deep > 2.0 * last && deep > due[0] && deep < due[1],
            "{told}: {deep}"
        );
        let off = (print - deep).abs();
        assert!(
            print > 0.7 * deep && off < 0.25 * GRAIN,
            "{told}: {print} {deep}"
        );
        assert!((print - later).abs() < 1e-3, "{told}: {print} {later}");
        assert!(beside > 5e-4, "{told}: {beside}");
    }
}

#[test]
fn a_heavier_foot_sinks_deeper_into_snow_and_its_print_stays() {
    sinks(("snow", snow()), 24.0, [0.01, 0.075]);
}

#[test]
fn a_heavier_foot_sinks_deeper_into_mud_and_its_print_stays() {
    sinks(("mud", mud()), 40.0, [0.01, 0.045]);
}

#[test]
fn a_heavier_foot_sinks_deeper_into_dough_and_its_print_stays() {
    sinks(("dough", dough()), 12.0, [0.004, 0.08]);
}

#[test]
fn it_bears_what_lies_on_it_as_hard_as_that_weighs() {
    for (name, matter) in kinds() {
        let (mut world, mut thick) = bed(matter, GRAIN);
        let id = world.add(free(dense(block(FOOT), 2000.0), Vec3::Y * (DEEP + FOOT.y)));
        let due = world.piece(id).unwrap().mass() * 9.81;
        pass((&mut world, &mut thick), &flat, TICK, 1.0);
        let on = thick.loads().iter().filter(|own| own.on == Some(id.into()));
        let push: Vec3 = on.map(|own| own.push).sum();
        let off = (push - Vec3::Y * due).length();
        assert!(off < 0.15 * due, "{name}: {push} for {due}");
    }
}

fn pulls(matter: Matter, clings: f32) -> f32 {
    let matter = Matter { clings, ..matter };
    let (mut world, mut thick) = bed(matter, GRAIN);
    let foot = dense(block(FOOT), 1000.0);
    let id = world.add(free(foot, Vec3::Y * (DEEP + FOOT.y)));
    pass((&mut world, &mut thick), &flat, TICK, 1.0);
    let weighs = world.piece(id).unwrap().mass() * 9.81;
    let from = low(&world, id, 0.0);
    let mut more = 0.0;
    while low(&world, id, 0.0) - from < 0.01 && more < 60.0 {
        more += 0.25;
        let at = world.piece(id).unwrap().centre();
        world.press(id, Vec3::Y * (weighs + more), at);
        pass((&mut world, &mut thick), &flat, TICK, TICK);
    }
    more
}

#[test]
fn it_sticks_a_little_to_what_is_lifted_out_of_it() {
    for (name, matter) in kinds() {
        let [less, more] = [0.0, 1000.0].map(|clings| pulls(matter, clings));
        let due = 1000.0 * 4.0 * FOOT.x * FOOT.z;
        assert!(less < 0.25 * due, "{name}: {less}");
        assert!((0.7..1.6).contains(&(more / due)), "{name}: {more}");
    }
}

#[test]
fn what_is_pressed_in_ever_so_slowly_marks_it_too() {
    for (name, matter) in kinds() {
        let (mut world, mut thick) = bed(matter, GRAIN);
        let at = |down: f32| Vec3::Y * (DEEP + FOOT.y - 1e-3 - down);
        let own = Piece::new(Kind::Moved, [block(FOOT)]);
        let id = world.add(own.placed(at(0.0), Quat::IDENTITY));
        rests((&mut world, &mut thick), TICK, 2.0, name);
        let was = high(&thick, Vec2::ZERO, 0.03);
        let mut down = 0.0;
        while down < 0.012 {
            down += 0.004 * TICK;
            world.carry(id, at(down), Quat::IDENTITY, TICK);
            pass((&mut world, &mut thick), &flat, TICK, TICK);
        }
        let print = was - high(&thick, Vec2::ZERO, 0.03);
        assert!((0.006..0.016).contains(&print), "{name}: {print}");
    }
}
