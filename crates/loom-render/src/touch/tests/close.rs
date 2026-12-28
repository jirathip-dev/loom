use super::things::{
    ball, block, capsule, from_core, moved, placed, some, still, turned, upright, vertex,
};
use super::{FAR, exact, sound};
use crate::cases::Cases;
use crate::touch::{Gap, Level, Posed, Touchable, touch};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};

const LEVELS: [Level; 4] = [
    Level::Exact,
    Level::Within(1e-6),
    Level::LIVE,
    Level::Within(0.05),
];

fn line(from: Vec3, to: Vec3, round: f32) -> Posed {
    still(&Touchable::hull(&[from, to], &[[0, 1, 1]], round))
}

fn plain(wide: f32, step: f32) -> Touchable {
    Touchable::heights(|_| Some(0.0), Vec2::splat(-wide), Vec2::splat(wide), step)
}

fn allowed(level: Level) -> f32 {
    match level {
        Level::Exact => 2e-3,
        Level::Within(most) => most + 1e-6,
    }
}

fn at_no_reach(one: &Posed, other: &Posed, level: Level) -> Gap {
    touch(one, other, 0.0, level).unwrap().skin
}

#[test]
fn lines_that_nearly_run_together_meet_where_they_cross() {
    for lean in [1.0, 0.01, 1e-4, 1e-6] {
        let flat = line(Vec3::X * -50.0, Vec3::X * 50.0, 0.0);
        let leant = line(
            Vec3::new(-50.0, -lean, 0.0),
            Vec3::new(50.0, lean, 0.0),
            0.0,
        );
        for level in LEVELS {
            let gap = at_no_reach(&flat, &leant, level);
            assert!(gap.gap.abs() < 1e-6, "{lean}, {level:?}: {gap:?}");
        }
        let over = leant_over(lean, 0.25);
        let gap = exact(&flat, &over);
        assert!((gap.gap - 0.25).abs() < 1e-6, "{lean}: {gap:?}");
        sound(&gap, [&flat, &over], "lines one over the other");
    }
}

fn leant_over(lean: f32, high: f32) -> Posed {
    line(
        Vec3::new(-50.0, -lean, high),
        Vec3::new(50.0, lean, high),
        0.0,
    )
}

#[test]
fn a_thing_just_under_the_ground_is_under_it_at_every_level() {
    let ground = still(&plain(2.0, 0.5));
    for level in LEVELS {
        for radius in [0.1, 5e-4, 0.0] {
            for deep in [1e-3, 1e-5, 0.2] {
                let sunk = moved(&ball(radius), Vec3::new(0.1, -deep, 0.2));
                let name = format!("{level:?}, {radius}, {deep}");
                let gap = at_no_reach(&sunk, &ground, level);
                assert!((gap.gap + deep + radius).abs() < 2e-6, "{name}: {gap:?}");
                assert!(gap.way.dot(Vec3::NEG_Y) > 0.99, "{name}: {gap:?}");
                sound(&gap, [&sunk, &ground], &name);
                let back = at_no_reach(&ground, &sunk, level);
                assert!((back.gap - gap.gap).abs() < 1e-6, "{name}: {back:?}");
                assert!(back.way.dot(Vec3::Y) > 0.99, "{name}: {back:?}");
            }
        }
    }
}

#[test]
fn a_thing_just_inside_a_solid_is_inside_it_at_every_level() {
    let hall = still(&block(Vec3::splat(0.5)));
    let held = moved(&block(Vec3::splat(0.0004)), Vec3::X * 0.4995);
    for level in LEVELS {
        let gap = at_no_reach(&held, &hall, level);
        let within = allowed(level);
        assert!((gap.gap + 9e-4).abs() < within, "{level:?}: {gap:?}");
        assert!(
            gap.gap < 0.0 && gap.way.dot(Vec3::NEG_X) > 0.8,
            "{level:?}: {gap:?}"
        );
    }
}

#[test]
fn a_place_of_a_capsule_is_never_inside_it() {
    let post = [[Vec3::Y, Vec3::NEG_Y]];
    let elbow = [[Vec3::ZERO, Vec3::Y], [Vec3::ZERO, Vec3::X]];
    let arms = [
        [Vec3::X, Vec3::NEG_X],
        [Vec3::Y, Vec3::NEG_Y],
        [Vec3::ZERO, Vec3::Z],
    ];
    for core in [&post[..], &elbow, &arms] {
        let points = core.concat();
        let sides: Vec<[u32; 3]> = (0..)
            .step_by(2)
            .map(|i| [i, i + 1, i + 1])
            .take(core.len())
            .collect();
        let thing = still(&Touchable::hull(&points, &sides, 0.1));
        for at in [
            Vec3::ZERO,
            Vec3::Y,
            Vec3::Y * 0.3,
            Vec3::new(0.0, 0.4, 0.05),
        ] {
            let found = thing.at(thing.nearest(at).unwrap()).unwrap();
            let round = from_core(core, found.at);
            assert!((round - 0.1).abs() < 1e-5, "{at}: {found:?}, {round}");
            assert!((found.faces.length() - 1.0).abs() < 1e-5);
            for level in LEVELS {
                let held = moved(&ball(0.05), at);
                let gap = at_no_reach(&thing, &held, level);
                let round = from_core(core, gap.at[0]);
                assert!((round - 0.1).abs() < 1e-5, "{at}, {level:?}: {gap:?}");
                sound(&gap, [&thing, &held], "a ball in a capsule");
            }
        }
    }
    let crossed = [
        placed(&capsule(1.0, 0.1), Quat::from_rotation_x(0.7), Vec3::ZERO),
        line(Vec3::X, Vec3::NEG_X, 0.2),
    ];
    let gap = exact(&crossed[0], &crossed[1]);
    assert!(
        (gap.gap + 0.3).abs() < 1e-6 && gap.way.x.abs() < 1e-6,
        "{gap:?}"
    );
    sound(&gap, [&crossed[0], &crossed[1]], "crossed capsules");
}

#[test]
fn a_place_in_a_rounded_block_is_on_its_outside() {
    let (points, sides) = super::sides(Vec3::splat(0.5));
    let thing = still(&Touchable::hull(&points, &sides, 0.1));
    for at in [Vec3::X * 0.4, Vec3::X * 0.5, Vec3::X * 0.55, Vec3::X * 2.0] {
        let found = thing.at(thing.nearest(at).unwrap()).unwrap();
        assert!(found.at.distance(Vec3::X * 0.6) < 1e-6, "{at}: {found:?}");
        assert!(found.faces.distance(Vec3::X) < 1e-6, "{at}: {found:?}");
    }
}

fn holed(at: Vec2) -> Option<f32> {
    ((at.x.abs() - 1.0).abs() > 0.1).then_some(0.0)
}

#[test]
fn a_thing_under_ground_between_two_holes_is_under_it() {
    let edge = Vec2::splat(3.0);
    let ground = still(&Touchable::heights(holed, -edge, edge, 0.5));
    for z in [0.0, 0.2, -1.5] {
        let post = line(Vec3::new(-1.0, -1.0, z), Vec3::new(1.0, -1.0, z), 0.1);
        for level in LEVELS {
            let gap = at_no_reach(&post, &ground, level);
            assert!(
                (gap.gap + 1.1).abs() < allowed(level),
                "{z}, {level:?}: {gap:?}"
            );
            assert!(gap.way.dot(Vec3::NEG_Y) > 0.98, "{z}, {level:?}: {gap:?}");
            sound(&gap, [&post, &ground], "a post under two holes");
        }
    }
    let slab = Touchable::hull(
        &[
            Vec3::new(-4.0, -1.0, -9.0),
            Vec3::new(4.0, -1.0, -9.0),
            Vec3::new(0.0, -1.0, 9.0),
        ],
        &[[0, 1, 2]],
        0.0,
    );
    assert!((at_no_reach(&still(&slab), &ground, Level::LIVE).gap + 1.0).abs() < 0.005);
    let beside = line(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(-0.6, -1.0, 0.0), 0.1);
    assert!((exact(&beside, &ground).gap - (1.01_f32.sqrt() - 0.1)).abs() < 1e-5);
}

fn lowest(ground: impl Fn(Vec2) -> Option<f32>, core: [Vec3; 3], near: &Posed) -> f32 {
    let mut deep = 0.0_f32;
    for share in super::shares() {
        let at = crate::touch::triangle::over(&core.map(Vec3::as_dvec3), share).as_vec3();
        if ground(Vec2::new(at.x, at.z)).is_some_and(|high| high > at.y + 1e-3) {
            let on = near.at(near.nearest(at).unwrap()).unwrap();
            deep = deep.max(on.at.distance(at));
        }
    }
    deep
}

#[test]
fn ground_with_holes_is_as_deep_as_a_net_of_places_finds_it() {
    let mut cases = Cases::new(310);
    let (low, high) = (Vec2::splat(-1.0), Vec2::splat(1.0));
    let mut under = 0;
    for case in 0..300 {
        let holes: Vec<bool> = (0..81).map(|_| cases.below(4) == 0).collect();
        let slope = some(&mut cases, 0.3);
        let cell = |of: f32| ((of + 1.0) * 4.0).round();
        let flat = |at: Vec2| slope.x * at.x + slope.z * at.y;
        let gone = |i: f32, j: f32| {
            let same = |own: u8, of: f32| (f32::from(own) - of).abs() < 0.5;
            let number = (0_u8..81).find(|n| same(n % 9, i) && same(n / 9, j));
            number.is_none_or(|n| holes[usize::from(n)])
        };
        let height = |at: Vec2| (!gone(cell(at.x), cell(at.y))).then(|| flat(at));
        let solid = |at: Vec2| {
            let [i, j] = [(at.x + 1.0) * 4.0, (at.y + 1.0) * 4.0];
            let around = [i.floor(), i.floor() + 1.0]
                .map(|i| [j.floor(), j.floor() + 1.0].map(|j| gone(i, j)));
            (!around.concat().contains(&true)).then(|| flat(at))
        };
        let ground = Touchable::heights(height, low, high, 0.25);
        let Some(ground) = ground.pose(Mat4::IDENTITY, &[]) else {
            continue;
        };
        let mut core = [(); 3].map(|()| some(&mut cases, 1.3) - Vec3::Y * 0.3);
        if case % 2 == 0 {
            core[2] = core[1];
        }
        let thing = still(&Touchable::hull(&core, &[[0, 1, 2]], 0.0));
        let seen = lowest(solid, core, &ground);
        for level in [Level::Exact, Level::LIVE] {
            let gap = exact_or(&thing, &ground, level);
            assert!(
                -gap.gap.min(0.0) >= seen - 6e-3,
                "{case}, {level:?}: {gap:?}, {seen}"
            );
            assert!(seen > 0.0 || gap.gap > -0.3 || case > 0, "{case}: {gap:?}");
            sound(&gap, [&thing, &ground], "a thing under holed ground");
        }
        under += u16::from(seen > 0.0);
    }
    assert!(under > 80, "{under}");
}

fn exact_or(one: &Posed, other: &Posed, level: Level) -> Gap {
    touch(one, other, FAR, level).unwrap().skin
}

#[test]
fn wide_ground_is_met_as_closely_as_a_small_patch() {
    for wide in [1.0, 900.0] {
        let ground = still(&plain(wide, wide));
        let sunk = moved(&ball(0.1), Vec3::Y * -4e-4);
        for level in LEVELS {
            let gap = at_no_reach(&sunk, &ground, level);
            assert!(
                (gap.gap + 0.1004).abs() < 1e-6,
                "{wide}, {level:?}: {gap:?}"
            );
            let [from, to] = gap.at;
            let off = (from + gap.way * gap.gap).distance(to);
            assert!(off < 1e-6, "{wide}, {level:?}: {off} off, {gap:?}");
        }
    }
}

#[test]
fn a_fine_level_is_as_fine_as_it_says() {
    let mut cases = Cases::new(11);
    let mut deep = 0;
    for case in 0..60 {
        let half = some(&mut cases, 0.04).abs() + 0.02;
        let (turn, from) = (turned(&mut cases), some(&mut cases, 0.05));
        let ends = [from, from + some(&mut cases, 0.03)];
        let held = placed(&block(half), turn, Vec3::ZERO);
        let post = line(turn * ends[0], turn * ends[1], 0.01);
        let want = net_in_box(half, ends);
        let gap = touch(&post, &held, FAR, Level::Within(1e-6)).unwrap().skin;
        if want < -1e-3 {
            assert!(
                (gap.gap + 0.01 - want).abs() < 3e-6,
                "{case}: {gap:?}, not {want}"
            );
            deep += 1;
        }
    }
    assert!(deep > 15, "{deep}");
}

fn net_in_box(half: Vec3, [from, to]: [Vec3; 2]) -> f32 {
    let steps = (0..=20_000_u16).map(|i| f32::from(i) / 20_000.0);
    let into = steps.map(|part| super::into_box(from.lerp(to, part), half));
    into.fold(FAR, f32::min)
}

#[test]
fn fibres_end_at_a_seam_where_their_mask_does() {
    let at = [
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
    ];
    let vertices = at.map(|(x, z)| vertex(Vec3::new(x, 0.0, z), Vec3::Y));
    let square = Touchable::mesh(&vertices, &[0, 1, 2, 3, 4, 5]);
    let grown = |mask: &[f32]| still(&square.clone().with_coat(&upright(0.1), mask));
    let half = grown(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let bead = |x: f32, high: f32| moved(&ball(0.05), Vec3::new(x, high, x));
    let met = |x: f32, high: f32, thing: &Posed| {
        let bead = bead(x, high);
        let met = touch(&bead, thing, FAR, Level::Exact).unwrap();
        let tips = met.tips.unwrap();
        for gap in [tips, met.skin] {
            assert!(
                (gap.at[0] + gap.way * gap.gap).distance(gap.at[1]) < 1e-5,
                "{met:?}"
            );
        }
        (tips, met.skin)
    };
    let (tips, skin) = met(0.25, 0.09, &half);
    assert!(
        (tips.gap - 0.04).abs() < 1e-6 && (skin.gap - 0.04).abs() < 1e-6,
        "{tips:?}"
    );
    let (tips, skin) = met(0.75, 0.2, &half);
    assert!(
        (tips.gap - 0.05).abs() < 1e-6 && (skin.gap - 0.15).abs() < 1e-6,
        "{tips:?}"
    );
    let (tips, skin) = met(0.44, 0.07, &half);
    let beside = 0.06 * 2.0_f32.sqrt() - 0.05;
    assert!((tips.gap - beside.min(0.02)).abs() < 1e-5, "{tips:?}");
    assert!((skin.gap - 0.02).abs() < 1e-6, "{skin:?}");
    let (tips, skin) = met(0.47, 0.09, &half);
    let beside = 0.03 * 2.0_f32.sqrt() - 0.05;
    assert!((tips.gap - beside).abs() < 1e-5, "{tips:?}, not {beside}");
    assert!((skin.gap - 0.04).abs() < 1e-6, "{skin:?}");
    assert_eq!(tips.spots[1].triangle, 1);
    let (even, _) = met(0.25, 0.09, &grown(&[1.0; 6]));
    assert!((even.gap + 0.04).abs() < 1e-6, "{even:?}");
}

#[test]
fn a_solid_with_fibres_on_one_side_is_closed_at_its_seams() {
    let half = Vec3::splat(0.5);
    let bald = block(half);
    let (points, sides) = super::sides(half);
    let mask: Vec<f32> = sides
        .iter()
        .flat_map(|side| {
            let top = side
                .iter()
                .all(|i| points[usize::try_from(*i).unwrap()].y > 0.0);
            [f32::from(u8::from(top)); 3]
        })
        .collect();
    let rug = still(&bald.with_coat(&upright(0.1), &mask));
    let tips = |at: Vec3| {
        let met = touch(&moved(&ball(0.01), at), &rug, FAR, Level::Exact);
        met.unwrap().tips.unwrap().gap
    };
    assert!((tips(Vec3::Y * 0.8) - 0.19).abs() < 1e-5);
    assert!((tips(Vec3::NEG_Y * 0.8) - 0.29).abs() < 1e-5);
    assert!((tips(Vec3::X * 0.8) - 0.29).abs() < 1e-5);
    assert!((tips(Vec3::Y * 0.55) + 0.06).abs() < 1e-5);
    assert!((tips(Vec3::X * 0.3) + 0.21).abs() < 1e-5);
    assert!(tips(Vec3::new(0.55, 0.2, 0.0)) > 0.03);
}

#[test]
fn a_place_on_a_round_thing_comes_back_from_any_lean() {
    let lean = Mat3::from_cols(Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Z);
    let wheel = ball(1.0).pose(Mat4::from_mat3(lean), &[]).unwrap();
    let bead = moved(&ball(0.1), Vec3::X * 3.0);
    let gap = exact(&wheel, &bead);
    assert!(
        gap.at[0].distance(Vec3::X * 2.0_f32.sqrt()) < 1e-5,
        "{gap:?}"
    );
    sound(&gap, [&wheel, &bead], "a leant ball");
    let mut cases = Cases::new(7);
    for case in 0..200 {
        let axes = [(); 3].map(|()| some(&mut cases, 1.0));
        let axes = match case % 4 {
            0 => [axes[0], axes[0] * 2.0, axes[2]],
            1 => [Vec3::ZERO, axes[1], axes[2]],
            _ => axes,
        };
        let place = Mat4::from_mat3(Mat3::from_cols(axes[0], axes[1], axes[2]));
        let thing = capsule(0.5, 0.2).pose(place, &[]).unwrap();
        let bead = moved(&ball(0.1), turned(&mut cases) * Vec3::X * 3.0);
        sound(
            &exact(&thing, &bead),
            [&thing, &bead],
            &format!("case {case}"),
        );
    }
    let flipped = ball(1.0).pose(Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0)), &[]);
    let top = still(&ball(1.0)).nearest(Vec3::Z * 2.0).unwrap();
    assert!(flipped.unwrap().at(top).unwrap().at.distance(Vec3::NEG_Z) < 1e-6);
}
