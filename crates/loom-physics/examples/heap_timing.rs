#![forbid(unsafe_code)]

use std::f32::consts::FRAC_PI_2;
use std::io::{self, Write};
use std::time::Instant;

use loom_physics::{Cloth, Kind, Piece, Quat, Shape, Slice, Soft, SoftId, Vec3, World};

const TICK: f32 = 1.0 / 60.0;
const BUSY_MS: f32 = 8.0;
const CALM_MS: f32 = 1.0;
const SOFT_MS: f32 = 1.0;
const FEW: u16 = 125;
const MANY: u16 = 1000;
const GROWS: f32 = 20.0;
const MIXED: u16 = 400;
const MORE_MS: f32 = 0.5;
const WINDY_MS: f32 = 6.0;
const SHEETS: [u16; 2] = [200, 800];
const TURNED_MS: f32 = 50.0;
const TURNED: f32 = 10.0;
const DRAPED_MS: [f32; 2] = [20.0, 3.0];
const LAID: [u16; 2] = [1000, 4000];
const LAID_MS: f32 = 2.0;
const LAID_GROWS: f32 = 10.0;

fn heap() -> World {
    let mut world = World::default();
    let shape = Shape::Block {
        half: Vec3::splat(0.25),
    };
    for i in 0..500_u16 {
        let [x, y, z] = [i % 10, i / 100, i / 10 % 10].map(f32::from);
        let lean = f32::from(i % 7) * 0.02;
        let at = Vec3::new(x * 0.55 + lean, 0.3 + y * 0.55, z * 0.55 - lean);
        world.add(Piece::new(Kind::Free, [shape]).placed(at, Quat::IDENTITY));
    }
    world
}

fn cushions(count: u16, half: Vec3, grain: f32) -> World {
    let mut world = World::default();
    let floor = Shape::Block {
        half: Vec3::new(20.0, 0.1, 20.0),
    };
    let floor = Piece::new(Kind::Fixed, [floor]);
    world.add(floor.placed(Vec3::Y * -0.1, Quat::IDENTITY));
    let soft = Soft::stuffed([Shape::Block { half }], grain);
    for i in 0..count {
        let [x, z] = [i % 32, i / 32].map(f32::from);
        let at = Vec3::new(x - 16.0, half.y + 0.001, z - 16.0);
        world.add_soft(soft.clone().placed(at, Quat::IDENTITY));
    }
    world
}

fn fastest(world: &mut World, ticks: u16) -> f32 {
    fastest_with(world, ticks, &|_| ())
}

fn fastest_with(world: &mut World, ticks: u16, before: &dyn Fn(&mut World)) -> f32 {
    let times = (0..ticks).map(|_| {
        before(world);
        let start = Instant::now();
        world.step(TICK, &|_| 0.0);
        start.elapsed().as_secs_f32() * 1e3
    });
    times.fold(f32::MAX, f32::min)
}

fn one_awake(count: u16) -> f32 {
    let mut world = cushions(count, Vec3::new(0.3, 0.09, 0.22), 0.08);
    fastest(&mut world, 120);
    let Some((first, _)) = world.softs().next() else {
        return f32::INFINITY;
    };
    let took = fastest_with(&mut world, 50, &|world| {
        world.soft_mut(first);
    });
    let mut others = world.softs().filter(|(id, _)| *id != first);
    if others.all(|(_, soft)| soft.asleep()) {
        took
    } else {
        f32::INFINITY
    }
}

fn meadow(gap: f32) -> (World, Vec<SoftId>) {
    let mut world = World::default();
    let blade = [(0.0, 0.006, 6e-4), (0.15, 0.005, 5e-4), (0.3, 0.001, 2e-4)];
    let blade = blade.map(|(up, wide, thick)| Slice {
        at: Vec3::new(0.0, up, up * up * 0.8),
        wide,
        thick,
    });
    let mut blade = Soft::bendy(blade, Vec3::X, 700.0, 3).held(Vec3::ZERO);
    (blade.firmness, blade.rough) = (5e9, true);
    let ids = (0..MANY).map(|i| {
        let [x, z] = [i % 32, i / 32].map(f32::from);
        let turn = Quat::from_rotation_y(f32::from(i));
        world.add_soft(blade.clone().placed(Vec3::new(x, 0.0, z) * gap, turn))
    });
    let ids = ids.collect();
    (world, ids)
}

fn windy(gap: f32) -> [f32; 2] {
    let (mut world, ids) = meadow(gap);
    let gust = |world: &mut World, wind: Vec3| {
        for id in &ids {
            world.blow(*id, &|at| wind * (1.0 + at.x));
        }
    };
    let awake = |world: &World| world.softs().filter(|(_, soft)| !soft.asleep()).count();
    let mut blown = f32::MAX;
    for i in 0..30_u16 {
        let wind = Vec3::new((f32::from(i) * 0.3).sin() * 2.0, 0.0, 1.0);
        gust(&mut world, wind);
        blown = blown.min(fastest(&mut world, 1));
    }
    if awake(&world) != ids.len() {
        blown = f32::INFINITY;
    }
    gust(&mut world, Vec3::ZERO);
    fastest(&mut world, 600);
    let calm = fastest(&mut world, 15);
    [
        blown,
        if awake(&world) == 0 {
            calm
        } else {
            f32::INFINITY
        },
    ]
}

fn turned(count: u16) -> f32 {
    let ends = [0.0, 0.3].map(|up| Slice {
        at: Vec3::Y * up,
        wide: 0.3,
        thick: 0.004,
    });
    let mut sheet = Soft::bendy(ends, Vec3::X, 500.0, 3);
    (sheet.firmness, sheet.rough) = (1e9, true);
    let mut world = World::default();
    let ids: Vec<SoftId> = (0..count).map(|_| world.add_soft(sheet.clone())).collect();
    let mut took = f32::MAX;
    for i in 0..20_u16 {
        let turn = Quat::from_rotation_y(f32::from(i) * FRAC_PI_2);
        for (at, id) in (0..count).zip(&ids) {
            let at = Vec3::new(f32::from(at) * 2.0, 1.0, 0.0);
            world.lead(*id, &|own| turn * own + at, 0.0);
        }
        let own = fastest(&mut world, 1);
        took = if i > 0 { took.min(own) } else { took };
    }
    took
}

fn draped(grain: f32, rough: bool) -> [f32; 2] {
    let half = Vec3::new(0.2, 0.25, 0.2);
    let mut world = World::default();
    let table = Piece::new(Kind::Fixed, [Shape::Block { half }]);
    world.add(table.placed(Vec3::Y * half.y, Quat::IDENTITY));
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let of = Cloth {
        grain,
        ..Cloth::default()
    };
    let mut cloth = Soft::cloth([corners.map(|(x, z)| Vec3::new(x, 0.0, z))], of);
    cloth.rough = rough;
    let id = world.add_soft(cloth.placed(Vec3::Y * 0.55, Quat::from_rotation_y(0.3)));
    fastest(&mut world, 20);
    let falls = fastest(&mut world, 20);
    fastest(&mut world, 600);
    let lies = fastest(&mut world, 15);
    let sleeps = world.soft(id).is_some_and(Soft::asleep);
    [falls, if sleeps { lies } else { f32::INFINITY }]
}

fn drapes(out: &mut impl Write) -> io::Result<()> {
    for ((name, grain, rough), limit) in [("fine", 0.05, false), ("rough", 0.1, true)]
        .into_iter()
        .zip(DRAPED_MS)
    {
        let [falls, lies] = draped(grain, rough);
        writeln!(
            out,
            "a {name} cloth over a box: {falls:.2} ms a step at best as it comes to lie, limit {limit} ms, and {lies:.3} asleep, limit {CALM_MS} ms"
        )?;
        if falls > limit || lies > CALM_MS {
            return Err(io::Error::other("the step is over its budget"));
        }
    }
    Ok(())
}

fn laid(count: u16) -> f32 {
    let corners = [(0.0, 0.0), (0.2, 0.0), (0.2, 0.2), (0.0, 0.2)];
    let of = Cloth {
        grain: 0.1,
        ..Cloth::default()
    };
    let mut cloth = Soft::cloth([corners.map(|(x, z)| Vec3::new(x, 0.0, z))], of);
    cloth.rough = true;
    let mut world = World::default();
    for i in 0..count {
        let [x, z] = [i % 64, i / 64].map(f32::from);
        let at = Vec3::new(x, 0.003, z);
        world.add_soft(cloth.clone().placed(at, Quat::IDENTITY));
    }
    fastest(&mut world, 90);
    let took = fastest(&mut world, 50);
    if world.softs().all(|(_, soft)| soft.asleep()) {
        took
    } else {
        f32::INFINITY
    }
}

fn many_laid(out: &mut impl Write) -> io::Result<()> {
    let [few, many] = LAID.map(laid);
    writeln!(
        out,
        "rough cloths asleep apart from each other: {few:.3} ms a step at best for {}, {many:.3} for {}, limit {LAID_MS} ms and {LAID_GROWS} times as much",
        LAID[0], LAID[1]
    )?;
    if many > LAID_MS || many > few * LAID_GROWS {
        return Err(io::Error::other("the step is over its budget"));
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let mut world = heap();
    for (name, settle, limit) in [("awake", 10, BUSY_MS), ("asleep", 1200, CALM_MS)] {
        fastest(&mut world, settle);
        let took = fastest(&mut world, 15);
        let awake = world.pieces().filter(|(_, piece)| !piece.asleep()).count();
        writeln!(
            out,
            "500 crates {name}, {awake} up: {took:.2} ms a step at best, limit {limit} ms"
        )?;
        if took > limit || awake != if name == "awake" { 500 } else { 0 } {
            return Err(io::Error::other("the step is over its budget"));
        }
    }
    let took = [FEW, MANY].map(|count| {
        let mut world = cushions(count, Vec3::splat(0.1), 0.2);
        fastest(&mut world, 240);
        let took = fastest(&mut world, 50);
        let calm = world.softs().all(|(_, soft)| soft.asleep());
        if calm { took } else { f32::INFINITY }
    });
    let [few, many] = took;
    writeln!(
        out,
        "soft cubes asleep on a floor: {few:.3} ms a step at best for {FEW}, {many:.3} for {MANY}, limit {SOFT_MS} ms and {GROWS} times as much"
    )?;
    if many > SOFT_MS || many > few * GROWS {
        return Err(io::Error::other("the step is over its budget"));
    }
    let [alone, among] = [1, MIXED].map(one_awake);
    writeln!(
        out,
        "one pillow awake: {alone:.3} ms a step at best alone, {among:.3} among {MIXED} of which the others sleep, limit {MORE_MS} ms more"
    )?;
    if among > alone + MORE_MS {
        return Err(io::Error::other("the step is over its budget"));
    }
    for (name, gap) in [("a meadow", 0.05), ("one tuft", 0.001)] {
        let [blown, calm] = windy(gap);
        writeln!(
            out,
            "{MANY} blades of grass in {name}: {blown:.2} ms a step at best in the wind, limit {WINDY_MS} ms, and {calm:.3} once calm, limit {CALM_MS} ms"
        )?;
        if blown > WINDY_MS || calm > CALM_MS {
            return Err(io::Error::other("the step is over its budget"));
        }
    }
    let [few, many] = SHEETS.map(turned);
    writeln!(
        out,
        "sheets that poses turn by a quarter a step: {few:.2} ms a step at best for {}, {many:.2} for {}, limit {TURNED_MS} ms and {TURNED} times as much",
        SHEETS[0], SHEETS[1]
    )?;
    if many > TURNED_MS || many > few * TURNED {
        return Err(io::Error::other("the step is over its budget"));
    }
    drapes(&mut out)?;
    many_laid(&mut out)
}
