use super::triangle::{Triangle, between, nearest, over};
use super::{Gap, Level, Posed, Spot, Touch, Touchable, touch};
use crate::cases::Cases;
use glam::{DVec3, Mat4, Quat, Vec3};
use std::fmt::Display;

mod beneath;
mod close;
mod covered;
mod fibres;
mod outside;
mod places;
mod precise;
mod rounds;
mod seams;
pub(super) mod things;

use things::{
    ball, block, capsule, elbow, globe, hills, leaf, limb, moved, placed, plain, sides, some,
    still, torn, turned,
};

const FAR: f32 = f32::INFINITY;

fn exact(one: &Posed, other: &Posed) -> Gap {
    let met = touch(one, other, FAR, Level::Exact).unwrap();
    assert_eq!(met.tips, None);
    met.skin
}

fn skin_gap(one: &Posed, other: &Posed, reach: f32, level: Level) -> Gap {
    touch(one, other, reach, level).unwrap().skin
}

fn over_skin(one: &Posed, other: &Posed) -> f32 {
    let met = touch(one, other, FAR, Level::Exact).unwrap();
    met.skin.gap - met.tips.unwrap().gap
}

fn to_tips(at: Vec3, radius: f32, thing: &Posed) -> Gap {
    let met = touch(&moved(&ball(radius), at), thing, FAR, Level::Exact);
    met.unwrap().tips.unwrap()
}

#[track_caller]
fn close_to(got: f32, want: f32, within: f32, told: impl Display) {
    assert!((got - want).abs() < within, "{told}");
}

fn astray(gap: &Gap) -> f32 {
    (gap.at[0] + gap.way * gap.gap).distance(gap.at[1])
}

fn sound(gap: &Gap, [one, other]: [&Posed; 2], name: &str) {
    assert!((gap.way.length() - 1.0).abs() < 1e-4, "{name}: {gap:?}");
    assert!(astray(gap) < 2e-4, "{name}: {gap:?}");
    for ((spot, at), posed) in gap.spots.into_iter().zip(gap.at).zip([one, other]) {
        let there = posed.at(spot).unwrap().at;
        assert!(there.distance(at) < 2e-4, "{name}: {there}, not {at}");
    }
}

fn shares() -> impl Iterator<Item = [f64; 2]> + Clone {
    let part = |i: u8| f64::from(i) / 12.0;
    (0..=12_u8).flat_map(move |i| (0..=12 - i).map(move |j| [part(i), part(j)]))
}

#[test]
fn no_two_places_of_two_triangles_are_nearer_than_what_is_found() {
    let mut cases = Cases::new(292);
    let mut met = 0;
    for case in 0..1_500 {
        let mut any = |reach: f32| [(); 3].map(|()| some(&mut cases, reach).as_dvec3());
        let (mut one, mut other): (Triangle, Triangle) = (any(1.0), any(1.0));
        match case % 6 {
            0 => one[2] = one[1],
            1 => other = [other[0]; 3],
            2 => one = one.map(|at| at.with_y(0.25)),
            3 => {
                one = one.map(|at| at.with_y(0.25));
                other = other.map(|at| at.with_y(0.25));
            }
            4 => other = other.map(|at| at + DVec3::X * 1.5),
            _ => {}
        }
        let found = between(&one, &other);
        let [a, b] = found.shares;
        let apart = over(&one, a).distance(over(&other, b));
        assert!((apart - found.squared.sqrt()).abs() < 1e-3, "case {case}");
        let net = shares().map(|share| nearest(over(&one, share), &other).1);
        let sampled = net.fold(f64::INFINITY, f64::min).sqrt();
        assert!(apart <= sampled + 1e-4, "case {case}: {apart} {sampled}");
        assert!(sampled - apart < 0.3, "case {case}: {apart} {sampled}");
        met += u16::from(found.squared <= 0.0);
        for share in [a, b] {
            let [u, v] = share;
            assert!(u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6, "{share:?}");
        }
    }
    assert!(met > 100, "{met} pass through each other");
}

fn into_box(p: Vec3, half: Vec3) -> f32 {
    let off = p.abs() - half;
    off.max(Vec3::ZERO).length() + off.max_element().min(0.0)
}

#[test]
fn a_ball_meets_a_block_as_the_distance_to_a_box_has_it() {
    let mut cases = Cases::new(1);
    let (mut deep, mut apart) = (0, 0);
    for case in 0..600 {
        let half = some(&mut cases, 0.4).abs() + 0.1;
        let radius = cases.pick(&[0.02, 0.1, 0.3]);
        let (turn, at) = (turned(&mut cases), some(&mut cases, 2.0));
        let from = some(&mut cases, 0.8);
        let (stone, held) = (ball(radius), block(half));
        let (stone, held) = (moved(&stone, at + turn * from), placed(&held, turn, at));
        let want = into_box(from, half) - radius;
        let name = format!("case {case}");
        let pair = [[&stone, &held], [&held, &stone]].map(|pair| {
            let gap = exact(pair[0], pair[1]);
            sound(&gap, pair, &name);
            assert!((gap.gap - want).abs() < 1e-4, "{name}: {gap:?}, not {want}");
            gap
        });
        assert!(
            (pair[0].way + pair[1].way).length() < 0.05 || want + radius < 0.0,
            "{name}"
        );
        deep += u16::from(want < 0.0);
        apart += u16::from(want > 0.0);
    }
    assert!(deep > 100 && apart > 100, "{deep} {apart}");
}

fn box_in_box(halves: [Vec3; 2], places: [Mat4; 2]) -> f32 {
    let mut deepest = 0.0_f32;
    for (own, other) in [(0, 1), (1, 0)] {
        let to = places[other].inverse() * places[own];
        let (points, triangles) = sides(halves[own]);
        for corners in triangles {
            let of = corners.map(|i| {
                to.transform_point3(points[usize::try_from(i).unwrap()])
                    .as_dvec3()
            });
            for share in shares() {
                deepest = deepest.max(-into_box(over(&of, share).as_vec3(), halves[other]));
            }
        }
    }
    deepest
}

#[test]
fn two_blocks_are_as_deep_in_each_other_as_the_deepest_of_their_places() {
    let mut cases = Cases::new(2);
    let mut deep = 0;
    for case in 0..250 {
        let halves = [(); 2].map(|()| some(&mut cases, 0.3).abs() + 0.1);
        let off = some(&mut cases, 0.5);
        let places =
            [Vec3::ZERO, off].map(|at| Mat4::from_rotation_translation(turned(&mut cases), at));
        let [one, other] = [0, 1].map(|i| block(halves[i]).pose(places[i], &[]).unwrap());
        let gap = exact(&one, &other);
        sound(&gap, [&one, &other], &format!("case {case}"));
        let seen = box_in_box(halves, places);
        if gap.gap < 0.0 {
            let short = -gap.gap - seen;
            assert!(
                (-2e-4..0.06).contains(&short),
                "case {case}: {gap:?}, {seen}"
            );
            deep += 1;
        } else {
            assert!(seen <= 1e-4, "case {case}: {gap:?}, {seen}");
        }
        let back = exact(&other, &one).gap;
        assert!((back - gap.gap).abs() < 1e-3, "case {case}: {back} {gap:?}");
    }
    assert!((80..240).contains(&deep), "{deep}");
}

#[test]
fn hard_shapes_meet_at_known_gaps() {
    let post = capsule(0.5, 0.1);
    let floor = still(&block(Vec3::new(2.0, 0.5, 2.0)));
    for (thing, high, want) in [
        (&post, 1.2, 0.1),
        (&post, 1.05, -0.05),
        (&post, 0.2, -0.6),
        (&ball(0.25), 0.8, 0.05),
        (&ball(0.25), 0.5, -0.25),
        (&ball(0.25), 0.4, -0.35),
        (&block(Vec3::splat(0.1)), 0.65, 0.05),
        (&block(Vec3::splat(0.1)), 0.58, -0.02),
    ] {
        let thing = moved(thing, Vec3::Y * high);
        let gap = exact(&thing, &floor);
        assert!((gap.gap - want).abs() < 1e-3, "{high}: {gap:?}, not {want}");
        assert!(gap.way.dot(Vec3::NEG_Y) > 0.999, "{high}: {gap:?}");
        sound(&gap, [&thing, &floor], "a hard shape");
    }
    let [left, right] = [0.0, 0.5].map(|x| moved(&post, Vec3::X * x));
    let gap = exact(&left, &right);
    assert!((gap.gap - 0.3).abs() < 1e-5 && gap.way.dot(Vec3::X) > 0.999);
}

#[test]
fn what_is_wholly_inside_is_as_deep_as_its_furthest_place_from_the_outside() {
    let hall = still(&block(Vec3::splat(2.0)));
    let crate_ = moved(&block(Vec3::splat(0.25)), Vec3::X * 1.0);
    for reach in [FAR, 0.1] {
        let gap = skin_gap(&crate_, &hall, reach, Level::Exact);
        assert!((gap.gap + 1.25).abs() < 2e-3, "{gap:?}");
        assert!(gap.way.dot(Vec3::NEG_X) > 0.999, "{gap:?}");
    }
    let sunk = moved(&ball(0.1), Vec3::Y * -2.0);
    let gap = skin_gap(&sunk, &still(&plain(1.0, 0.5)), 0.1, Level::Exact);
    assert!((gap.gap + 2.1).abs() < 1e-4, "{gap:?}");
    assert!(gap.way.dot(Vec3::NEG_Y) > 0.999, "{gap:?}");
}

#[test]
fn a_sheet_has_no_inside_and_a_solid_does() {
    let (vertices, indices) = leaf();
    let sheet = Touchable::mesh(&vertices, &indices);
    let bead = ball(0.01);
    let behind = Vec3::new(0.0, 0.4, -0.3);
    let gap = exact(&moved(&bead, behind), &still(&sheet)).gap;
    assert!((0.29..0.34).contains(&gap), "{gap}");
    let (vertices, indices) = globe(0.1, 3);
    let paw = Touchable::mesh(&vertices, &indices);
    let through = moved(&paw, Vec3::new(0.0, 0.4, 0.025));
    let pierced = exact(&through, &still(&sheet));
    assert!((-0.1..-0.09).contains(&pierced.gap), "{pierced:?}");
    sound(&pierced, [&through, &still(&sheet)], "a leaf through a paw");
    let crossed = placed(&sheet, Quat::from_rotation_y(1.0), Vec3::ZERO);
    assert!(exact(&crossed, &still(&sheet)).gap.abs() < 1e-5);
}

fn pairs(cases: &mut Cases) -> Vec<(&'static str, [Posed; 2])> {
    let (limb, _) = limb();
    let (vertices, indices) = leaf();
    let leaf = Touchable::mesh(&vertices, &indices);
    let ground = still(&hills());
    let bent = |cases: &mut Cases, reach: f32| {
        let palette = elbow(f32::from(cases.below(200)) / 100.0);
        let place = Mat4::from_rotation_translation(turned(cases), some(cases, reach));
        limb.pose(place, &palette).unwrap()
    };
    let hard = [
        block(Vec3::new(0.3, 0.1, 0.2)),
        ball(0.2),
        capsule(0.2, 0.1),
    ];
    let hard = hard.map(|thing| placed(&thing, turned(cases), some(cases, 0.4)));
    let [slab, stone, post] = hard;
    vec![
        ("limb on limb", [bent(cases, 0.3), bent(cases, 0.3)]),
        ("limb on leaf", [bent(cases, 0.4), still(&leaf)]),
        ("limb on ground", [bent(cases, 0.5), ground.clone()]),
        ("limb on block", [bent(cases, 0.5), slab.clone()]),
        ("stone on limb", [stone, bent(cases, 0.4)]),
        ("post on ground", [post.clone(), ground.clone()]),
        ("block on ground", [slab, ground]),
        ("post on leaf", [post, still(&leaf)]),
    ]
}

#[test]
fn a_rougher_look_is_never_wrong_by_more_than_it_says() {
    let mut cases = Cases::new(5);
    let (mut deep, mut apart, mut worst) = (0, 0, 0.0_f32);
    for case in 0..30 {
        for (name, pair) in pairs(&mut cases) {
            let [one, other] = &pair;
            let name = format!("{name}, case {case}");
            let true_gap = exact(one, other);
            sound(&true_gap, [one, other], &name);
            deep += u16::from(true_gap.gap < 0.0);
            apart += u16::from(true_gap.gap > 0.0);
            for within in [0.001, 0.005, 0.05] {
                let rough = skin_gap(one, other, FAR, Level::Within(within));
                sound(&rough, [one, other], &name);
                let off = (rough.gap - true_gap.gap).abs();
                assert!(off <= within + 3e-4, "{name}: {off} off, not {within}");
                worst = worst.max(off / within);
            }
        }
    }
    assert!(deep > 40 && apart > 40, "{deep} {apart}");
    assert!(worst > 0.1, "it never was rough: {worst}");
}

fn bits(met: &Touch) -> Vec<u64> {
    let gaps = [Some(met.skin), met.tips].into_iter().flatten();
    let of = |spot: Spot| {
        [
            vec![spot.triangle.into()],
            spot.share.map(f64::to_bits).to_vec(),
            bits_of(&spot.out.to_array()),
        ]
    };
    gaps.flat_map(|gap| {
        let places = gap.at.map(|at| bits_of(&at.to_array())).concat();
        let spots = gap.spots.map(|spot| of(spot).concat()).concat();
        [
            vec![gap.gap.to_bits().into()],
            bits_of(&gap.way.to_array()),
            places,
            spots,
        ]
        .concat()
    })
    .collect()
}

fn bits_of(of: &[f32]) -> Vec<u64> {
    of.iter().map(|part| part.to_bits().into()).collect()
}

#[test]
fn the_same_input_gives_the_same_bits() {
    let run = |level| -> Vec<Vec<u64>> {
        let pairs = pairs(&mut Cases::new(6));
        let met = pairs.iter().map(|(_, [a, b])| touch(a, b, FAR, level));
        met.map(|met| bits(&met.unwrap())).collect()
    };
    for level in [Level::Exact, Level::LIVE] {
        assert_eq!(run(level), run(level));
    }
}

#[test]
fn nothing_is_given_past_its_reach() {
    let floor = still(&block(Vec3::new(1.0, 0.5, 1.0)));
    let stone = moved(&ball(0.25), Vec3::Y);
    for (reach, found) in [
        (0.2, false),
        (0.249, false),
        (0.251, true),
        (f32::NAN, false),
    ] {
        let met = touch(&stone, &floor, reach, Level::Exact);
        assert_eq!(met.is_some(), found, "{reach}");
    }
    assert!(touch(&stone, &floor, 0.251, Level::LIVE).is_some());
}

#[test]
fn a_level_that_is_no_length_is_exact() {
    let (thing, _) = limb();
    let one = still(&thing);
    let other = moved(&thing, Vec3::new(0.1, 0.4, 0.05));
    let want = touch(&one, &other, FAR, Level::Exact);
    for odd in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(touch(&one, &other, FAR, Level::Within(odd)), want, "{odd}");
    }
}

#[test]
fn far_from_the_middle_of_the_world_the_search_still_ends() {
    let away = Vec3::new(9e5, 0.0, -9e5);
    let one = moved(&block(Vec3::splat(3.0)), away);
    let other = moved(&capsule(2.0, 1.0), away + Vec3::new(3.5, 0.0, 0.5));
    let gap = exact(&one, &other).gap;
    assert!((gap + 0.5).abs() < 1.0, "{gap}");
}

#[test]
fn a_mesh_with_a_seam_is_still_solid() {
    let torn = torn(Vec3::splat(0.5));
    let indices: Vec<u32> = (0..36).collect();
    let inside = moved(&ball(0.1), Vec3::X * 0.3);
    let whole = Touchable::mesh(&torn, &indices);
    assert!((exact(&inside, &still(&whole)).gap + 0.3).abs() < 1e-4);
    let open = Touchable::mesh(&torn, &indices[..33]);
    assert!(exact(&inside, &still(&open)).gap > 0.0);
}
