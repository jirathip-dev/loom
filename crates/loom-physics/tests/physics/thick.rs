use crate::{TICK, block, flat};
use loom_physics::{Kind, Matter, Part, Piece, PieceId, Thick, Vec2, Vec3, World};

pub(crate) type Ground<'a> = &'a dyn Fn(Vec2) -> f32;

pub(crate) const RATES: [f32; 3] = [1.0 / 24.0, TICK, 1.0 / 144.0];

pub(crate) fn snow() -> Matter {
    Matter {
        density: 300.0,
        stiffness: 2e5,
        bears: 1500.0,
        rubs: 0.4,
        packs: 0.65,
        crushes: 5000.0,
        holds: 500.0,
        clings: 100.0,
    }
}

pub(crate) fn mud() -> Matter {
    Matter {
        density: 1800.0,
        stiffness: 5e5,
        bears: 3000.0,
        holds: 2000.0,
        ..Matter::default()
    }
}

pub(crate) fn dough() -> Matter {
    Matter {
        density: 1100.0,
        bears: 1000.0,
        holds: 3000.0,
        clings: 300.0,
        ..Matter::default()
    }
}

pub(crate) fn kinds() -> [(&'static str, Matter); 3] {
    [("snow", snow()), ("mud", mud()), ("dough", dough())]
}

pub(crate) fn part(half: Vec3, at: Vec3) -> Part {
    Part {
        at,
        ..block(half).into()
    }
}

pub(crate) fn pass(
    (world, thick): (&mut World, &mut Thick),
    ground: Ground,
    dt: f32,
    seconds: f32,
) {
    let mut left = seconds;
    while left > dt * 0.5 {
        world.step(dt, ground);
        thick.step(dt, world, ground);
        left -= dt;
    }
}

pub(crate) fn rests((world, thick): (&mut World, &mut Thick), dt: f32, seconds: f32, told: &str) {
    pass((world, thick), &flat, dt, 0.3);
    let mut left = seconds;
    while left > 0.0 && !thick.asleep() {
        pass((world, thick), &flat, dt, dt);
        left -= dt;
    }
    assert!(thick.asleep(), "{told}: it still moves");
}

pub(crate) fn places(thick: &Thick) -> Vec<Vec3> {
    let saved = serde_json::to_value(thick).unwrap();
    let read = |own: &serde_json::Value| -> Vec3 { serde_json::from_value(own.clone()).unwrap() };
    let from = read(&saved["from"]);
    let each = saved["each"].as_array().unwrap().iter();
    each.map(|own| from + read(&own["at"])).collect()
}

pub(crate) fn lump(matter: Matter, half: Vec3, at: Vec3) -> (World, Thick) {
    let world = World::default();
    let mut thick = Thick::live(matter);
    let came = thick.fill(part(half, at), Vec3::ZERO, &world, &flat);
    assert!((came - thick.volume()).abs() < 1e-9 && came > 0.0);
    (world, thick)
}

pub(crate) fn tray(wide: Vec2, high: f32) -> Piece {
    let (t, up) = (0.02, high * 0.5);
    let across = Vec3::new(t, up, wide.y + 2.0 * t);
    let along = Vec3::new(wide.x, up, t);
    let walls = [
        part(across, Vec3::new(wide.x + t, up, 0.0)),
        part(across, Vec3::new(-wide.x - t, up, 0.0)),
        part(along, Vec3::new(0.0, up, wide.y + t)),
        part(along, Vec3::new(0.0, up, -wide.y - t)),
    ];
    Piece::new(Kind::Fixed, walls)
}

pub(crate) const DEEP: f32 = 0.12;

pub(crate) fn bed(matter: Matter, grain: f32) -> (World, Thick) {
    let wide = Vec2::splat(0.14);
    let mut world = World::default();
    world.add(tray(wide, 0.2));
    let mut thick = Thick::new(matter, grain);
    let half = Vec3::new(wide.x, DEEP * 0.5, wide.y);
    thick.fill(part(half, Vec3::Y * DEEP * 0.5), Vec3::ZERO, &world, &flat);
    (world, thick)
}

pub(crate) fn sizes(thick: &Thick) -> [Vec3; 2] {
    let skin = thick.skin();
    let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
    let each = skin.places.iter();
    each.fold(start, |[low, high], at| [low.min(*at), high.max(*at)])
}

pub(crate) fn high(thick: &Thick, at: Vec2, round: f32) -> f32 {
    let skin = thick.skin();
    let near = skin.places.iter().filter(|own| {
        let off = Vec2::new(own.x, own.z) - at;
        off.abs().max_element() < round
    });
    near.map(|own| own.y).fold(0.0, f32::max)
}

pub(crate) fn low(world: &World, id: PieceId, half: f32) -> f32 {
    world.piece(id).unwrap().centre().y - half
}

#[test]
fn a_lump_let_fall_piles_up_and_then_lies_still_alike_at_every_rate() {
    for (name, matter) in kinds() {
        let mut tops = Vec::new();
        for dt in RATES {
            let half = Vec3::splat(0.056);
            let (mut world, mut thick) = lump(matter, half, Vec3::Y * 0.1);
            let came = thick.volume();
            pass((&mut world, &mut thick), &flat, dt, 1.0);
            assert!(thick.asleep(), "{name} {dt}: it still moves");
            let [low, top] = sizes(&thick);
            let grain = thick.grain();
            assert!(low.y.abs() < 0.3 * grain, "{name} {dt}: lies at {low}");
            assert!(top.y > 0.09, "{name} {dt}: it ran flat to {top}");
            let holds = thick.skin().volume() / came;
            assert!((0.9..1.15).contains(&holds), "{name} {dt}: {holds}");
            pass((&mut world, &mut thick), &flat, dt, 1.0);
            assert_eq!(sizes(&thick), [low, top], "{name} {dt}: it crept");
            assert_eq!(
                thick.volume().to_bits(),
                came.to_bits(),
                "{name}: it lost some"
            );
            tops.push(top);
        }
        for top in &tops {
            let off = (*top - tops[1]).abs().max_element();
            assert!(off < 1e-3, "{name}: {tops:?}");
        }
    }
}

#[test]
fn matter_that_is_let_fall_bit_by_bit_piles_up() {
    for (name, matter) in kinds() {
        let mut world = World::default();
        let mut thick = Thick::live(matter);
        for at in [0.0_f32, 2.4, 4.8, 7.2, 9.6, 12.0, 14.4, 16.8, 19.2, 21.6] {
            let from = Vec3::new(at.cos() * 0.02, 0.25, at.sin() * 0.02);
            let form = part(Vec3::new(0.017, 0.033, 0.017), from);
            let came = thick.fill(form, Vec3::NEG_Y, &world, &flat);
            assert!(came > 0.0);
            pass((&mut world, &mut thick), &flat, TICK, 0.4);
        }
        rests((&mut world, &mut thick), TICK, 6.0, name);
        let [low, top] = sizes(&thick);
        assert!(low.y > -0.3 * thick.grain(), "{name}: {low}");
        assert!((0.1..0.2).contains(&top.y), "{name}: {top}");
        assert!((top - low).x < 0.3, "{name}: {low} to {top}");
    }
}

#[test]
fn it_flows_off_a_steep_bank_and_stays_on_a_gentle_one() {
    for steep in [0.15, 0.6, 1.0, 1.2, 2.0] {
        for (name, matter) in kinds() {
            let told = format!("{name} {steep}");
            let bank = |at: Vec2| at.x * steep;
            let mut world = World::default();
            let matter = Matter {
                clings: 0.0,
                ..matter
            };
            let mut thick = Thick::live(matter);
            let form = part(Vec3::splat(0.05), Vec3::Y * (0.06 + steep * 0.06));
            assert!(thick.fill(form, Vec3::ZERO, &world, &bank) > 0.0);
            pass((&mut world, &mut thick), &bank, TICK, 1.0);
            let skin = thick.skin().places;
            let offs = skin
                .iter()
                .map(|at| (at.y - at.x * steep) / steep.hypot(1.0));
            let least = offs.fold(f32::INFINITY, f32::min);
            let [low, top] = sizes(&thick);
            assert!(least > -5e-3, "{told}: in the ground by {least}");
            let far = (low.x + top.x) * -0.5;
            let stays = steep < 0.5;
            assert_eq!(thick.asleep(), stays, "{told}: {far}");
            assert_eq!(far.abs() < 0.03, stays, "{told}: {far}");
        }
    }
}

#[test]
fn a_cliff_beside_it_holds_it() {
    for (name, matter) in kinds() {
        for turn in [0.0_f32, 0.4] {
            let out = Vec2::from_angle(turn);
            let cliff = |at: Vec2| if at.dot(out) > 0.06 { 0.3 } else { 0.0 };
            let mut world = World::default();
            let mut thick = Thick::live(matter);
            let form = part(Vec3::splat(0.055), Vec3::Y * 0.06);
            assert!(thick.fill(form, Vec3::new(out.x, 0.0, out.y) * 2.0, &world, &cliff) > 0.0);
            let mut most = 0.0_f32;
            for _ in 0..60 {
                pass((&mut world, &mut thick), &cliff, TICK, TICK);
                let skin = thick.skin().places;
                let far = skin.iter().map(|at| Vec2::new(at.x, at.z).dot(out));
                most = most.max(far.fold(0.0, f32::max));
            }
            assert!(most < 0.07, "{name} {turn}: {most}");
            assert!(thick.asleep(), "{name} {turn}: it still moves");
        }
    }
}
