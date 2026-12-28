use super::things::{ball, capsule, from_core, joined, moved, placed, some, still, turned};
use super::{FAR, exact, sound};
use crate::cases::Cases;
use crate::touch::{Level, Posed, Touchable, touch};
use glam::{Mat3, Mat4, Quat, Vec3};

const LEVELS: [Level; 3] = [Level::Exact, Level::LIVE, Level::Within(0.05)];

#[test]
fn what_overlaps_does_so_at_every_level_and_reach() {
    let ends = [Vec3::X * 1.415, Vec3::Y * 1.415, Vec3::X * -0.9999];
    let bar = still(&Touchable::hull(&ends, &[[2, 2, 2], [0, 1, 1]], 0.0));
    let stone = still(&ball(1.0));
    for level in LEVELS {
        for reach in [0.0, 1e-3, 1.0, FAR] {
            for pair in [[&stone, &bar], [&bar, &stone]] {
                let gap = touch(pair[0], pair[1], reach, level).unwrap().skin;
                assert!((gap.gap + 1e-4).abs() < 1e-6, "{level:?}, {reach}: {gap:?}");
            }
        }
    }
    let mut cases = Cases::new(3101);
    let (mut deep, mut apart) = (0, 0);
    for case in 0..400_u16 {
        let round = cases.pick(&[0.01, 0.1, 1.0]);
        let mut any = |reach| some(&mut cases, reach);
        let core = [[any(1.0), any(1.0)], [any(1.0), any(1.0)]];
        let from = any(1.0) + Vec3::Z * 1.5;
        let near = from_core(&core, from);
        let off = (f32::from(case % 41) - 20.0) * 1e-4;
        let other = moved(&ball((near - round - off).max(0.0)), from);
        let thing = still(&joined(&core, round));
        let want = exact(&thing, &other).gap;
        for level in LEVELS {
            let gap = touch(&thing, &other, FAR, level).unwrap().skin;
            let name = format!("{case}, {level:?}: {gap:?}, not {want}");
            assert!((gap.gap < 0.0) == (want < 0.0), "{name}");
            let met = touch(&thing, &other, 0.0, level);
            assert!(want > 0.0 || met.is_some_and(|met| met.skin.gap <= 0.0));
            sound(&gap, [&thing, &other], &name);
        }
        deep += u16::from(want < 0.0);
        apart += u16::from(want > 0.0);
    }
    assert!(deep > 100 && apart > 100, "{deep} {apart}");
}

#[test]
fn two_balls_in_one_are_left_where_their_outsides_cross() {
    let beads = [Vec3::X * 0.03, Vec3::X * -0.03];
    let pair = still(&Touchable::hull(&beads, &[[0, 0, 0], [1, 1, 1]], 0.1));
    let ring = (0.1_f32 * 0.1 - 0.03 * 0.03).sqrt();
    let found = pair.at(pair.nearest(Vec3::ZERO).unwrap()).unwrap().at;
    assert!(found.x.abs() < 1e-6, "{found}");
    assert!((found.length() - ring).abs() < 1e-6, "{found}, not {ring}");
    for radius in [0.0, 1e-3, 0.02, 0.05, 0.2] {
        for level in LEVELS {
            let held = still(&ball(radius));
            let gap = touch(&pair, &held, FAR, level).unwrap().skin;
            let back = touch(&held, &pair, FAR, level).unwrap().skin;
            let want = -ring - radius;
            for gap in [gap, back] {
                assert!(
                    (gap.gap - want).abs() < 1e-6,
                    "{radius}: {gap:?}, not {want}"
                );
            }
            sound(&gap, [&pair, &held], "a ball in two");
            sound(&back, [&held, &pair], "two balls about one");
        }
    }
}

fn first_out(core: &[[Vec3; 2]], round: f32, from: Vec3, way: Vec3, most: f32) -> f32 {
    let mut far = 0.0;
    while far < most {
        let left = round - from_core(core, from + way * far);
        if left <= 0.0 {
            return far;
        }
        far += left.max(1e-5);
    }
    most
}

#[test]
fn no_way_out_of_joined_capsules_is_shorter_than_the_one_found() {
    let mut cases = Cases::new(3103);
    let mut held = 0;
    for case in 0..300 {
        let joint = some(&mut cases, 0.05);
        let mut core = [(); 4].map(|()| [joint + some(&mut cases, 0.08), some(&mut cases, 0.3)]);
        if case % 3 == 0 {
            core = core.map(|[from, _]| [from, from]);
        }
        let core = &core[..=case % 4];
        let from = if case % 5 == 0 { core[0][0] } else { joint };
        let thing = still(&joined(core, 0.1));
        let at = thing.at(thing.nearest(from).unwrap()).unwrap().at;
        let round = from_core(core, at);
        assert!((round - 0.1).abs() < 1e-6, "{case}: {at}, {round}");
        if from_core(core, from) >= 0.1 {
            continue;
        }
        let found = at.distance(from);
        let mut least = found + 1e-5;
        for _ in 0..1_500 {
            let way = some(&mut cases, 1.0).normalize_or(Vec3::X);
            least = least.min(first_out(core, 0.1, from, way, least));
        }
        assert!(least >= found - 1e-5, "{case}: {found}, not {least}");
        held += 1;
    }
    assert!(held > 200, "{held}");
}

fn round_of(place: Mat4, radius: f32) -> f32 {
    let axes = Mat3::from_mat4(place);
    let sides = [axes.x_axis, axes.y_axis, axes.z_axis].map(Vec3::length);
    radius * sides.into_iter().fold(0.0, f32::max)
}

fn leant(cases: &mut Cases) -> Mat4 {
    let lean = Mat3::from_cols(
        Vec3::X + some(cases, 0.4),
        Vec3::Y + some(cases, 0.8),
        Vec3::Z + some(cases, 0.4),
    );
    Mat4::from_quat(turned(cases)) * Mat4::from_mat3(lean)
}

#[test]
fn a_place_on_a_capsule_stays_on_its_outside_as_it_leans() {
    let post = capsule(0.5, 0.1);
    let side = still(&post).nearest(Vec3::X).unwrap();
    let lean = Mat4::from_mat3(Mat3::from_cols(Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Z));
    let start = still(&post);
    let now = post.pose(lean, &[]).unwrap().after(&start, 0.5);
    let now = now.at(side).unwrap();
    let want = Vec3::new(0.1, -0.1, 0.0);
    assert!(now.at.distance(want) < 1e-6, "{now:?}");
    assert!(now.faces.distance(want.normalize()) < 1e-6, "{now:?}");
    assert!(now.moves.distance(Vec3::Y * -0.2) < 1e-5, "{now:?}");
    let mut cases = Cases::new(3105);
    for case in 0..200 {
        let half = Vec3::Y * 0.5;
        let places = [leant(&mut cases), leant(&mut cases)];
        let [was, now] = places.map(|place| post.pose(place, &[]).unwrap());
        let spot = was.nearest(some(&mut cases, 1.5)).unwrap();
        for (posed, place) in [(&was, places[0]), (&now, places[1])] {
            let core = [half, -half].map(|end| place.transform_point3(end));
            let found = posed.at(spot).unwrap();
            let far = from_core(&[core], found.at);
            let round = round_of(place, 0.1);
            assert!((far - round).abs() < 1e-5, "{case}: {far}, not {round}");
            let on = found.at - found.faces * round;
            let [u, v] = spot.share;
            let part = narrow_part(core, on);
            assert!(
                (part - crate::touch::narrow(u + v)).abs() < 1e-4,
                "{case}: {part}"
            );
        }
        let gone = now.clone().after(&was, 0.25).at(spot).unwrap();
        let step = now.at(spot).unwrap().at - was.at(spot).unwrap().at;
        assert!(gone.moves.distance(step * 4.0) < 1e-4, "{case}: {gone:?}");
    }
}

fn narrow_part([from, to]: [Vec3; 2], at: Vec3) -> f32 {
    (at - from).dot(to - from) / to.distance_squared(from)
}

#[test]
fn a_place_on_a_rounded_block_stays_on_its_outside_as_it_leans() {
    let (points, sides) = super::sides(Vec3::splat(0.5));
    let thing = Touchable::hull(&points, &sides, 0.1);
    let mut cases = Cases::new(3106);
    for case in 0..150 {
        let spot = still(&thing).nearest(some(&mut cases, 2.0)).unwrap();
        let place = leant(&mut cases);
        let now = thing.pose(place, &[]).unwrap();
        let found = now.at(spot).unwrap();
        let round = round_of(place, 0.1);
        let core = still(&Touchable::hull(
            &points
                .iter()
                .map(|at| place.transform_point3(*at))
                .collect::<Vec<_>>(),
            &sides,
            0.0,
        ));
        let far = exact(&moved(&ball(0.0), found.at), &core).gap;
        assert!((far - round).abs() < 1e-5, "{case}: {far}, not {round}");
    }
}

fn bent(thing: &Touchable, ends: [Vec3; 2]) -> Posed {
    let own = [ends[0], ends[1], ends[1]].map(|at| super::vertex(at, Vec3::Y));
    thing.bent(Mat4::IDENTITY, &own).unwrap()
}

#[test]
fn a_place_on_a_capsule_goes_where_its_caller_bends_it() {
    let post = capsule(0.5, 0.1);
    let spot = still(&post).nearest(Vec3::X).unwrap();
    for angle in [0.3, 1.5, 3.0] {
        let turn = Quat::from_rotation_z(angle);
        let now = bent(&post, [turn * Vec3::Y, turn * Vec3::Y * -0.5]);
        let found = now.at(spot).unwrap();
        let on = turn * Vec3::new(0.1, 0.25, 0.0);
        assert!(found.at.distance(on) < 1e-6, "{angle}: {found:?}, not {on}");
        let same = placed(&post, turn, Vec3::ZERO).at(spot).unwrap();
        assert!(same.faces.distance(found.faces) < 1e-6, "{angle}");
    }
    let shrunk = bent(&post, [Vec3::Y; 2]).at(spot).unwrap();
    assert!(
        (shrunk.at.distance(Vec3::Y) - 0.1).abs() < 1e-6,
        "{shrunk:?}"
    );
}

#[test]
fn a_crook_is_as_deep_from_either_side_and_at_either_level() {
    let mut cases = Cases::new(3110);
    let mut deep = 0;
    for case in 0..400_u32 {
        let count = 3 + u32::from(cases.below(6));
        let spread = cases.pick(&[0.05, 0.15, 0.4]);
        let points: Vec<Vec3> = (0..count).map(|_| some(&mut cases, spread)).collect();
        let faces = (0..count).map(|i| [i, (i + 1) % count, (i + 1 + case % 2) % count]);
        let thing = still(&Touchable::hull(&points, &faces.collect::<Vec<_>>(), 0.1));
        let from = some(&mut cases, spread * 0.5);
        let ends = [some(&mut cases, 0.2), some(&mut cases, 0.2)];
        let bead = moved(&ball(0.0), from);
        let way_out = thing.at(thing.nearest(from).unwrap()).unwrap().at;
        let into = exact(&thing, &bead).gap;
        assert!(
            (into.abs() - way_out.distance(from)).abs() < 3e-6,
            "{case}: {into}"
        );
        for other in [bead, still(&joined(&[ends], 0.05))] {
            let want = exact(&thing, &other);
            let back = exact(&other, &thing);
            assert!(
                (back.gap - want.gap).abs() < 1e-5,
                "{case}: {want:?}, {back:?}"
            );
            let live = touch(&thing, &other, FAR, Level::LIVE).unwrap().skin;
            assert!(
                (live.gap - want.gap).abs() < 5e-3,
                "{case}: {want:?}, {live:?}"
            );
            sound(&live, [&thing, &other], "a crook");
            deep += u16::from(want.gap < -0.1);
        }
    }
    assert!(deep > 150, "{deep}");
}

#[test]
fn no_way_out_of_overlapping_rounded_blocks_is_shorter_than_the_one_found() {
    let mut cases = Cases::new(3111);
    let mut inside = 0;
    for case in 0..150 {
        let halves = [(); 2].map(|()| some(&mut cases, 0.2).abs() + 0.05);
        let middles = [some(&mut cases, 0.15), some(&mut cases, 0.15)];
        let (mut points, mut faces) = (Vec::new(), Vec::new());
        for ((half, middle), first) in halves.into_iter().zip(middles).zip([0, 8]) {
            let (corners, sides) = super::sides(half);
            points.extend(corners.into_iter().map(|at| at + middle));
            faces.extend(
                sides
                    .into_iter()
                    .map(|side| side.map(|corner| corner + first)),
            );
        }
        let thing = still(&Touchable::hull(&points, &faces, 0.05));
        let off = |at: Vec3| {
            let own = halves.into_iter().zip(middles);
            let own = own.map(|(half, middle)| super::into_box(at - middle, half));
            own.fold(FAR, f32::min) - 0.05
        };
        let from = some(&mut cases, 0.2);
        if off(from) >= 0.0 {
            continue;
        }
        let at = thing.at(thing.nearest(from).unwrap()).unwrap().at;
        assert!(off(at).abs() < 1e-6, "{case}: {at}, {}", off(at));
        let found = at.distance(from);
        for _ in 0..3_000 {
            let way = some(&mut cases, 1.0).normalize_or(Vec3::X);
            let mut far = 0.0;
            while far < found - 1e-5 {
                let left = -off(from + way * far);
                assert!(left > 0.0, "{case}: {found}, not {far}");
                far += left.max(1e-5);
            }
        }
        inside += u16::from(off(from) < -0.05);
    }
    assert!(inside > 30, "{inside}");
}
