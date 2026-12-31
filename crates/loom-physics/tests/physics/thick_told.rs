use crate::drops_soft::sheet;
use crate::thick::{
    DEEP, Ground, RATES, bed, dough, kinds, lump, mud, part, pass, rests, snow, tray,
};
use crate::{TICK, block, dense, flat, free, none, orb};
use loom_physics::{Matter, Mould, Quat, Thick, Vec2, Vec3, World};

type Both = (World, Thick);

fn busy(matter: Matter) -> Both {
    let (mut world, mut thick) = bed(matter, 0.025);
    let mut ball = free(dense(orb(0.04), 1500.0), Vec3::new(0.02, DEEP + 0.06, 0.0));
    (ball.velocity, ball.spin) = (Vec3::new(0.3, -3.0, 0.1), Vec3::X * 9.0);
    world.add(ball);
    let cloth = sheet(0.06).placed(Vec3::new(-0.05, DEEP + 0.03, 0.03), Quat::IDENTITY);
    world.add_soft(cloth);
    pass((&mut world, &mut thick), &flat, TICK, 0.05);
    (world, thick)
}

fn bits((world, thick): &Both) -> String {
    let each = [serde_json::to_string(world), serde_json::to_string(thick)];
    each.map(Result::unwrap).concat() + &format!("{:?}", thick.frame())
}

fn read(own: &Both) -> Both {
    let world = serde_json::to_string(&own.0).unwrap();
    let thick = serde_json::to_string(&own.1).unwrap();
    let world = serde_json::from_str(&world).unwrap();
    (world, serde_json::from_str(&thick).unwrap())
}

#[test]
fn a_copy_a_save_and_a_look_at_it_change_no_bit_of_what_comes_after() {
    for ((name, matter), dt) in kinds().into_iter().zip(RATES) {
        let on = |own: &mut Both| pass((&mut own.0, &mut own.1), &flat, dt, 0.1);
        let mut plain = busy(matter);
        let mut looked = busy(matter);
        assert_eq!(bits(&plain), bits(&looked), "{name}");
        for _ in 0..2 {
            let (mut kept, mut saved) = (looked.clone(), read(&looked));
            let _ = (looked.1.skin(), looked.1.frame(), looked.1.asleep());
            on(&mut plain);
            on(&mut kept);
            on(&mut saved);
            on(&mut looked);
            let due = bits(&plain);
            for own in [&kept, &saved, &looked] {
                assert!(bits(own) == due, "{name} {dt}");
            }
            looked = saved;
        }
    }
}

#[test]
fn what_was_cleared_is_as_good_as_new() {
    for (name, matter) in kinds() {
        let half = Vec3::splat(0.04);
        let (world, mut fresh) = lump(matter, half, Vec3::Y * 0.1);
        let (mut other, mut used) = lump(matter, half, Vec3::new(0.3, 0.1, 9.0));
        pass((&mut other, &mut used), &flat, TICK, 0.2);
        used.clear(&mut other);
        assert!(used.volume() == 0.0 && used.skin().faces.is_empty());
        assert_eq!(used.loads(), []);
        let mut worlds = [world.clone(), world];
        used.fill(part(half, Vec3::Y * 0.1), Vec3::ZERO, &worlds[1], &flat);
        for (world, thick) in worlds.iter_mut().zip([&mut fresh, &mut used]) {
            pass((world, thick), &flat, TICK, 0.3);
        }
        assert_eq!(fresh.frame(), used.frame(), "{name}");
    }
}

#[test]
fn what_lay_on_it_falls_once_it_is_cleared() {
    let (mut world, mut thick) = bed(mud(), 0.025);
    let id = world.add(free(dense(orb(0.04), 1000.0), Vec3::Y * (DEEP + 0.04)));
    let cloth = sheet(0.04).placed(Vec3::new(0.08, DEEP + 0.01, 0.08), Quat::IDENTITY);
    let cloth = world.add_soft(cloth);
    rests((&mut world, &mut thick), TICK, 8.0, "ball and cloth");
    assert!(world.piece(id).unwrap().asleep() && world.soft(cloth).unwrap().asleep());
    thick.clear(&mut world);
    pass((&mut world, &mut thick), &flat, TICK, 1.0);
    let low = world.piece(id).unwrap().centre().y;
    assert!((low - 0.04).abs() < 2e-3, "{low}");
    assert!(world.soft(cloth).unwrap().centre().y < 0.02);
}

#[test]
fn it_wakes_when_the_ground_goes_its_support_goes_or_it_is_given_other_numbers() {
    let (mut world, mut thick) = (World::default(), Thick::live(dough()));
    let table = world.add(free(block(Vec3::new(0.1, 0.05, 0.1)), Vec3::Y * 0.05));
    thick.fill(
        part(Vec3::splat(0.04), Vec3::Y * 0.145),
        Vec3::ZERO,
        &world,
        &flat,
    );
    let on = |world: &mut World, thick: &mut Thick, ground: Ground, told: &str| {
        let was = thick.skin();
        pass((world, thick), ground, TICK, 0.3);
        assert_ne!(thick.skin(), was, "{told}");
    };
    rests((&mut world, &mut thick), TICK, 4.0, "on a table");
    thick.matter.bears = 0.0;
    on(&mut world, &mut thick, &flat, "it bears less");
    thick.matter.bears = 5000.0;
    rests((&mut world, &mut thick), TICK, 4.0, "on a table again");
    world.remove(table);
    on(&mut world, &mut thick, &flat, "no table");
    rests((&mut world, &mut thick), TICK, 4.0, "on the ground");
    thick.wake();
    on(&mut world, &mut thick, &|_| -1.0, "no ground");
}

#[test]
fn its_skin_is_closed_and_a_saved_frame_comes_back_as_it_was() {
    for (name, matter) in kinds() {
        let (_, thick) = busy(matter);
        let frame = thick.frame();
        let skin = &frame.skin;
        let mut edges = std::collections::BTreeMap::new();
        for [a, b, c] in &skin.faces {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((*from, *to)).or_insert(0) += 1;
            }
        }
        assert!(!edges.is_empty(), "{name}");
        let shut =
            |((from, to), count): (&(u32, u32), &i32)| edges.get(&(*to, *from)) == Some(count);
        assert!(edges.iter().all(shut), "{name}: it has a hole");
        assert!(
            skin.outs
                .iter()
                .all(|out| (out.length() - 1.0).abs() < 1e-3)
        );
        let share = skin.volume() / thick.volume();
        assert!((0.85..1.25).contains(&share), "{name}: {share}");
        let saved = serde_json::to_string(&frame).unwrap();
        let back: Mould = serde_json::from_str(&saved).unwrap();
        assert_eq!(back, frame, "{name}");
    }
}

#[test]
fn it_tells_what_it_touches_where_that_is_on_the_thing_and_how_hard() {
    for (name, matter) in kinds() {
        let (mut world, mut thick) = bed(matter, 0.02);
        let half = Vec3::new(0.05, 0.03, 0.05);
        let turn = Quat::from_rotation_y(0.6);
        let own = free(dense(block(half), 3000.0), Vec3::Y * (DEEP + half.y));
        let id = world.add(own.placed(Vec3::Y * (DEEP + half.y), turn));
        pass((&mut world, &mut thick), &flat, TICK, 1.0);
        let on = |id| thick.loads().iter().filter(move |own| own.on == id);
        for own in on(Some(id.into())) {
            assert!(
                (own.at.abs() - half).max_element() < 1e-3,
                "{name}: {own:?}"
            );
        }
        let under = on(Some(id.into())).filter(|own| (own.at.y + half.y).abs() < 1e-3);
        let area: f32 = under.map(|own| own.area).sum();
        let share = area / (4.0 * half.x * half.z);
        assert!((0.8..1.6).contains(&share), "{name}: {share}");
        let down: f32 = on(None).map(|own| own.push.y).sum();
        let due = 9.81 * (thick.volume() * matter.density + world.piece(id).unwrap().mass());
        assert!((0.75..1.1).contains(&(-down / due)), "{name}: {down} {due}");
    }
}

fn sound((world, thick): (&World, &Thick), told: &str) {
    let skin = thick.skin();
    assert!(skin.places.iter().all(|at| at.is_finite()), "{told}");
    assert!(thick.loads().iter().all(|own| own.push.is_finite()));
    let pieces = world.pieces().map(|own| own.1.centre());
    let mut all = pieces.chain(world.softs().map(|own| own.1.centre()));
    assert!(all.all(Vec3::is_finite), "{told}");
}

fn wild(value: f32) -> [Matter; 4] {
    let all = Matter {
        density: value,
        stiffness: value,
        bears: value,
        rubs: value,
        packs: value,
        crushes: value,
        holds: value,
        clings: value,
    };
    let [mut heavy, mut stiff, mut packed] = [snow(); 3];
    heavy.density = value;
    stiff.stiffness = value;
    packed.packs = value;
    [all, heavy, stiff, packed]
}

#[test]
fn numbers_that_make_no_sense_do_no_harm() {
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 1e30] {
        for matter in wild(value) {
            let mut world = World::default();
            world.add(tray(Vec2::splat(0.06), 0.1));
            world.add(free(orb(0.03), Vec3::Y * 0.12));
            world.add_soft(sheet(0.05).placed(Vec3::Y * 0.09, Quat::IDENTITY));
            let mut thick = Thick::new(matter, 0.03);
            thick.most = 5e-4;
            let form = part(Vec3::splat(0.04), Vec3::Y * 0.04);
            thick.fill(form, Vec3::splat(value), &world, &flat);
            for dt in [TICK, value, 0.05] {
                world.step(dt, &flat);
                thick.step(dt, &mut world, &flat);
            }
            sound((&world, &thick), &format!("{value} {matter:?}"));
        }
        let mut thick = Thick::new(snow(), value);
        thick.most = value.min(1e-4);
        let form = part(Vec3::splat(value), Vec3::splat(value));
        thick.fill(form, Vec3::ZERO, &World::default(), &none);
        assert!(thick.volume() <= 1.1e-4 && thick.grain().is_finite());
    }
}
