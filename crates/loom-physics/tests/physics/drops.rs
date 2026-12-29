use crate::{TICK, block, fixed, flat};
use loom_physics::{
    Bead, Drops, Kind, Landing, Liquid, Part, Piece, PieceId, Quat, Rain, Shape, Thing, Vec2, Vec3,
    World,
};

pub const DROP: f32 = 0.0015;

pub(crate) const NONE: fn(Vec2) -> f32 = |_| f32::NAN;

pub(crate) fn way(i: u16) -> Vec3 {
    let up = 1.0 - (f32::from(i % 40) + 0.5) / 20.0;
    let round = f32::from(i) * 2.399_963;
    let flat = (1.0 - up * up).sqrt();
    Vec3::new(round.cos() * flat, up, round.sin() * flat)
}

pub(crate) fn still() -> Drops {
    let mut drops = Drops::default();
    drops.dries = 0.0;
    drops
}

pub(crate) fn dropped(at: Vec3, radius: f32, velocity: Vec3) -> Drops {
    let mut drops = still();
    drops.add(at, radius, velocity).unwrap();
    drops
}

pub(crate) fn pass_over(
    drops: &mut Drops,
    world: &World,
    ticks: usize,
    ground: &dyn Fn(Vec2) -> f32,
) -> Vec<Landing> {
    pass_by(drops, (world, ground), TICK, ticks)
}

pub(crate) type Scene<'a> = (&'a World, &'a dyn Fn(Vec2) -> f32);

pub(crate) fn pass_by(drops: &mut Drops, at: Scene, dt: f32, ticks: usize) -> Vec<Landing> {
    let mut landings = Vec::new();
    for _ in 0..ticks {
        drops.step(dt, at.0, at.1);
        landings.extend_from_slice(drops.landings());
    }
    landings
}

pub(crate) fn pass(drops: &mut Drops, world: &World, ticks: usize) -> Vec<Landing> {
    pass_over(drops, world, ticks, &flat)
}

pub(crate) fn hover(drops: &mut Drops, world: &World, ticks: usize) -> Vec<Landing> {
    pass_over(drops, world, ticks, &|_| f32::NAN)
}

pub(crate) fn only(drops: &Drops) -> Bead {
    let beads: Vec<Bead> = drops.beads().collect();
    assert_eq!(beads.len(), 1, "{:?}", beads.first());
    beads[0]
}

pub(crate) fn wet(drops: &Drops) -> f32 {
    drops.beads().map(|bead| bead.volume()).sum()
}

pub(crate) fn slope(lean: f32) -> (World, PieceId) {
    let mut world = World::default();
    let board = Piece::new(Kind::Fixed, [block(Vec3::new(0.4, 0.01, 0.2))]);
    let turn = Quat::from_rotation_z(-lean);
    let id = world.add(board.placed(Vec3::Y, turn));
    (world, id)
}

pub(crate) fn on_slope(lean: f32, along: f32) -> Vec3 {
    Vec3::Y + Quat::from_rotation_z(-lean) * Vec3::new(along, 0.01 + DROP, 0.0)
}

#[test]
fn a_drop_falls_as_a_stone_does_and_no_faster_than_rain() {
    let mut drops = dropped(Vec3::Y * 100.0, DROP, Vec3::X);
    let world = World::default();
    pass(&mut drops, &world, 12);
    let bead = only(&drops);
    let fell = 100.0 - bead.at.y;
    assert!((fell - 0.5 * 9.81 * 0.04).abs() < 0.003, "{fell}");
    assert!((bead.at.x - 0.2).abs() < 0.004, "{}", bead.at);
    assert!(bead.normal.is_none() && bead.on.is_none());
    pass(&mut drops, &world, 300);
    let fast = only(&drops).velocity;
    assert!(fast.y < -7.0 && fast.y > -9.0, "{fast}");
    assert!(fast.x.abs() < 0.05, "still air stops it: {fast}");
}

#[test]
fn the_wind_takes_a_small_drop_along() {
    let world = World::default();
    let far = [0.0005, 0.003].map(|radius| {
        let mut drops = dropped(Vec3::Y * 100.0, radius, Vec3::ZERO);
        drops.wind = Vec3::Z * 5.0;
        pass(&mut drops, &world, 60);
        only(&drops).at.z
    });
    assert!(far[0] > far[1] * 1.5 && far[0] < 5.0, "{far:?}");
}

#[test]
fn one_that_falls_far_bursts_and_one_that_falls_a_little_does_not() {
    let world = World::default();
    let mut gentle = dropped(Vec3::Y * 0.05, DROP, Vec3::ZERO);
    let landings = pass(&mut gentle, &world, 20);
    assert_eq!(landings.len(), 1);
    assert!(landings[0].burst.abs() < 1e-9, "{landings:?}");
    let bead = only(&gentle);
    assert!((bead.radius - DROP).abs() < 1e-7);
    assert_eq!(bead.name, landings[0].drop);

    let mut hard = dropped(Vec3::Y * 0.05, DROP, Vec3::NEG_Y * 7.0);
    let landings = pass(&mut hard, &world, 1);
    assert_eq!(landings.len(), 1);
    let share = landings[0].burst;
    assert!(share > 0.05 && share < 0.5, "{share}");
    let away: Vec<Bead> = hard.beads().filter(|bead| bead.normal.is_none()).collect();
    assert!(away.len() >= 3, "{away:?}");
    let left: f32 = away.iter().map(Bead::volume).sum();
    let all = 4.0 / 3.0 * std::f32::consts::PI * DROP * DROP * DROP;
    assert!((left / all - share).abs() < 0.01, "{left} of {all}");
    assert!((landings[0].volume() / all - 1.0 + share).abs() < 0.01);
    for bead in &away {
        assert!(bead.velocity.y > 0.0 && bead.radius < DROP, "{bead:?}");
    }
    let energy: f32 = hard
        .beads()
        .map(|bead| bead.volume() * bead.velocity.length_squared())
        .sum();
    assert!(energy < all * 49.0, "it gains nothing from bursting");
    let more = pass(&mut hard, &world, 60);
    assert_eq!(more.len(), away.len(), "what bursts away lands too");
    assert!(hard.beads().all(|bead| bead.normal.is_some()));
}

#[test]
fn a_burst_goes_to_all_sides_and_on_along_the_way_it_came() {
    let world = World::default();
    let spread = |along: f32| {
        let mut drops = dropped(Vec3::Y * 0.02, 0.002, Vec3::new(along, -7.0, 0.0));
        pass(&mut drops, &world, 1);
        let away = drops.beads().filter(|bead| bead.normal.is_none());
        away.map(|bead| bead.velocity).collect::<Vec<Vec3>>()
    };
    let straight = spread(0.0);
    for way in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
        assert!(straight.iter().any(|speed| speed.dot(way) > 0.3), "{way}");
    }
    let mean = |of: &[Vec3]| of.iter().sum::<Vec3>().x / of.iter().map(|_| 1.0).sum::<f32>();
    let aslant = spread(4.0);
    assert!(mean(&aslant) > mean(&straight) + 1.0);
}

#[test]
fn nothing_is_lost_as_drops_burst_run_gather_and_drip() {
    for turn in [0.0, 0.4, 1.0] {
        let mut world = World::default();
        let table = Piece::new(Kind::Fixed, [block(Vec3::new(0.05, 0.01, 0.05))]);
        world.add(table.placed(Vec3::Y * 0.1, Quat::from_rotation_z(turn)));
        let mut drops = still();
        let mut given = 0.0;
        for i in 0..200_u16 {
            let [x, z] = [i % 9, i % 7].map(|of| f32::from(of) * 0.01 - 0.03);
            let radius = 0.0008 + f32::from(i % 5) * 0.0003;
            drops.add(Vec3::new(x, 0.2, z), radius, Vec3::NEG_Y * 0.5);
            given += 4.0 / 3.0 * std::f32::consts::PI * radius * radius * radius;
            pass(&mut drops, &world, 2);
        }
        pass(&mut drops, &world, 120);
        let left = wet(&drops);
        assert!((left / given - 1.0).abs() < 1e-3, "{left} of {given}");
        let beads = drops.beads().count();
        assert!(beads < 1500, "{beads}");
    }
}

#[test]
fn a_large_drop_runs_down_and_a_small_one_sticks() {
    let (world, board) = slope(0.6);
    for (radius, runs) in [(0.0006, false), (0.003, true)] {
        let mut drops = dropped(on_slope(0.6, -0.35), radius, Vec3::ZERO);
        hover(&mut drops, &world, 30);
        let from = only(&drops);
        assert_eq!(from.on, Some(Thing::Piece(board)));
        hover(&mut drops, &world, 10);
        let to = only(&drops);
        let gone = to.at - from.at;
        if runs {
            assert!(gone.x > 0.03 && gone.y < -0.02, "{gone}");
            let down = Vec3::new(0.6_f32.cos(), -0.6_f32.sin(), 0.0);
            assert!(gone.normalize().dot(down) > 0.9999, "straight down: {gone}");
        } else {
            assert_eq!(from.at, to.at);
            assert_eq!(to.velocity, Vec3::ZERO);
        }
    }
}

#[test]
fn how_fast_it_runs_goes_by_what_it_is_and_how_steep_it_is() {
    let fast = |lean: f32, liquid: Liquid| {
        let (world, _) = slope(lean);
        let mut drops = dropped(on_slope(lean, -0.39), 0.003, Vec3::ZERO);
        drops.liquid = liquid;
        hover(&mut drops, &world, 15);
        only(&drops).velocity.length()
    };
    let water = Liquid::default();
    let syrup = Liquid {
        viscosity: 1.0,
        ..water
    };
    let waxed = Liquid {
        cling: 0.0,
        ..water
    };
    let [gentle, steep] = [0.4, 1.2].map(|lean| fast(lean, water));
    assert!(gentle > 0.05 && steep > gentle * 1.5, "{gentle} {steep}");
    assert!(steep < 1.5, "{steep}");
    let slow = fast(1.2, syrup);
    assert!(slow > 0.0 && slow < steep * 0.01, "{slow}");
    assert!(
        fast(0.05, waxed) > 0.0,
        "what clings to nothing always runs"
    );
    assert!(fast(0.05, water).abs() < 1e-9);
}

#[test]
fn two_that_touch_are_one_and_a_third_that_runs_takes_them_in() {
    let (world, _) = slope(0.7);
    let small = 0.0009;
    let mut drops = still();
    for along in [0.0, 0.0015, 0.03, 0.06] {
        drops.add(on_slope(0.7, along), small, Vec3::ZERO);
    }
    hover(&mut drops, &world, 60);
    let sizes: Vec<f32> = drops.beads().map(|bead| bead.radius).collect();
    assert_eq!(sizes.len(), 3, "{sizes:?}");
    assert!((sizes[0] / small - 2.0_f32.cbrt()).abs() < 1e-3);
    let runs = drops.add(on_slope(0.7, -0.05), 0.0025, Vec3::ZERO);
    let before = wet(&drops);
    hover(&mut drops, &world, 30);
    let after = only(&drops);
    assert_eq!(Some(after.name), runs, "the larger one keeps its name");
    assert!((after.volume() / before - 1.0).abs() < 1e-4);
}

#[test]
fn drops_gather_under_an_edge_until_they_are_heavy_and_then_drip() {
    let (world, board) = slope(0.6);
    let mut drops = still();
    let tap = Rain::new(on_slope(0.6, 0.3), Vec2::splat(0.0005), 6.0, [0.0013; 2]);
    drops.rain.push(tap);
    let edge = Vec3::Y + Quat::from_rotation_z(-0.6) * Vec3::new(0.4, -0.01, 0.0);
    let mut hung = 0.0_f32;
    let mut fell = Vec::new();
    for _ in 0..600 {
        hover(&mut drops, &world, 1);
        for bead in drops.beads().filter(|bead| bead.normal.is_none()) {
            if bead.at.y < edge.y - 0.05 && !fell.contains(&bead.name) {
                assert!((bead.at.x - edge.x).abs() < 0.04, "{bead:?}");
                fell.push(bead.name);
            }
        }
        for bead in drops.beads().filter(|bead| bead.on.is_some()) {
            assert_eq!(bead.on, Some(Thing::Piece(board)));
            if bead
                .at
                .distance(edge * Vec3::new(1.0, 1.0, 0.0) + Vec3::Z * bead.at.z)
                < 0.003
            {
                hung = hung.max(bead.radius);
            }
        }
    }
    assert!(fell.len() >= 5, "{fell:?}");
    assert!(hung > 0.0016 && hung < 0.0032, "{hung}");
}

#[test]
fn one_drop_on_a_nose_runs_under_it_and_drips_once_it_is_fed() {
    let mut world = World::default();
    let nose = world.add(fixed(Shape::Ball { radius: 0.01 }, Vec3::Y * 0.1));
    let mut drops = dropped(Vec3::new(0.004, 0.13, 0.0), 0.0018, Vec3::ZERO);
    let landings = pass(&mut drops, &world, 240);
    assert_eq!(landings.len(), 1, "{landings:?}");
    let hangs = only(&drops);
    assert_eq!(hangs.on, Some(Thing::Piece(nose)));
    assert!(hangs.normal.unwrap().y < -0.7, "{hangs:?}");
    assert_eq!(hangs.velocity, Vec3::ZERO);
    drops.add(Vec3::new(0.004, 0.13, 0.0), 0.0021, Vec3::ZERO);
    let landings = pass(&mut drops, &world, 240);
    let fell = landings.iter().find(|landing| landing.on.is_none());
    let fell = fell.unwrap();
    assert!(fell.radius > 0.002, "{fell:?}");
    assert!((fell.at.x.hypot(fell.at.z)) < 0.01, "{fell:?}");
}

#[test]
fn a_drop_too_heavy_to_hang_falls_from_a_ceiling_and_a_light_one_stays() {
    let mut world = World::default();
    world.add(fixed(block(Vec3::new(0.1, 0.01, 0.1)), Vec3::Y));
    for (radius, stays) in [(0.0015, true), (0.004, false)] {
        let up = Vec3::Y * (0.988 - radius);
        let mut drops = dropped(up, radius, Vec3::Y * 0.4);
        let landings = hover(&mut drops, &world, 60);
        assert_eq!(landings.len(), 1);
        assert_eq!(landings[0].normal, Vec3::NEG_Y);
        assert_eq!(drops.beads().all(|bead| bead.normal.is_some()), stays);
    }
}

#[test]
fn steady_rain_on_a_table_runs_over_its_edges() {
    let mut world = World::default();
    let half = Vec3::new(0.04, 0.2, 0.04);
    let table = world.add(fixed(block(half), Vec3::Y * half.y));
    let mut drops = still();
    let at = Vec3::Y * 0.5;
    let mut rain = Rain::new(at, Vec2::splat(0.035), 150.0, [0.001, 0.002]);
    rain.velocity = Vec3::NEG_Y * 0.5;
    drops.rain.push(rain);
    pass(&mut drops, &world, 600);
    let on = |bead: &Bead| bead.on == Some(Thing::Piece(table));
    let side = drops.beads().filter(on);
    let side = side.filter(|bead| bead.normal.unwrap().y.abs() < 0.1);
    assert!(side.count() > 3, "it runs down the sides");
    let top = drops.beads().filter(on);
    let top = top.filter(|bead| bead.normal.unwrap().y > 0.9);
    let area: f32 = top.map(|bead| bead.wide * bead.wide * 3.0).sum();
    assert!(
        area < 0.08 * 0.08 * 1.5,
        "the top holds only so much: {area}"
    );
    let ground = drops
        .beads()
        .filter(|bead| bead.on.is_none() && bead.normal.is_some());
    let beside = ground.filter(|bead| bead.at.x.abs().max(bead.at.z.abs()) < 0.06);
    assert!(beside.count() > 3, "it comes to the foot of it");
}

#[test]
fn a_drop_runs_down_a_wall_onto_the_floor_and_on_over_flush_boards() {
    let mut world = World::default();
    let lean = 0.5;
    let turn = Quat::from_rotation_z(-lean);
    let boards = [-0.05_f32, 0.05].map(|x| Part {
        at: Vec3::X * x,
        ..Part::from(block(Vec3::new(0.05, 0.01, 0.05)))
    });
    let floor = world.add(Piece::new(Kind::Fixed, boards).placed(Vec3::Y, turn));
    let wall = Vec3::new(-0.09, 0.05, 0.0);
    let wall = Piece::new(Kind::Fixed, [block(Vec3::new(0.01, 0.04, 0.05))])
        .placed(Vec3::Y + turn * wall, turn);
    let wall = world.add(wall);
    let mut drops = dropped(
        Vec3::Y + turn * Vec3::new(-0.077, 0.08, 0.0),
        0.0022,
        Vec3::NEG_X * 0.1,
    );
    let mut seen = Vec::new();
    let mut landed = 0;
    for _ in 0..240 {
        landed += hover(&mut drops, &world, 1).len();
        let bead = only(&drops);
        let on = bead
            .on
            .map(|on| (on, (turn.inverse() * (bead.at - Vec3::Y)).x > 0.01));
        if seen.last() != Some(&on) {
            seen.push(on);
        }
    }
    let [wall, floor] = [wall, floor].map(Thing::Piece);
    let way = [
        Some((wall, false)),
        Some((floor, false)),
        Some((floor, true)),
        None,
    ];
    assert_eq!(seen, way);
    assert_eq!(landed, 1);
}
