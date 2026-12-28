use super::things::{
    ball, block, capsule, from_core, joined, moved, placed, sides, some, still, turned, vertex,
};
use super::{FAR, exact, sound};
use crate::cases::Cases;
use crate::touch::{Gap, Level, Posed, Touchable, touch};
use glam::{Mat4, Quat, Vec2, Vec3};

const LEVELS: [Level; 3] = [Level::Exact, Level::LIVE, Level::Within(0.05)];
const AXES: [Vec3; 6] = [
    Vec3::X,
    Vec3::Y,
    Vec3::Z,
    Vec3::NEG_X,
    Vec3::NEG_Y,
    Vec3::NEG_Z,
];

fn at_level(one: &Posed, other: &Posed, level: Level) -> Gap {
    touch(one, other, FAR, level).unwrap().skin
}

fn inside_out(half: Vec3) -> Touchable {
    let (points, triangles) = sides(half);
    let turned: Vec<_> = triangles.iter().map(|[a, b, c]| [*a, *c, *b]).collect();
    Touchable::hull(&points, &turned, 0.0)
}

#[test]
fn blocks_that_rest_on_each_other_leave_square_to_the_faces_that_meet() {
    let half = Vec3::new(0.05, 0.035, 0.06);
    let small = half * 0.4;
    let tilt = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    let laid = [
        (half, Vec3::ZERO, &LEVELS[..]),
        (half, Vec3::new(0.02, 0.01, -0.015), &LEVELS[1..]),
        (half, Vec3::splat(0.001), &LEVELS),
        (small, Vec3::ZERO, &LEVELS[1..]),
        (small, Vec3::new(0.003, 0.0, 0.005), &LEVELS[1..]),
    ];
    for (turn, way) in [Quat::IDENTITY, tilt]
        .into_iter()
        .flat_map(|turn| AXES.map(|way| (turn, way)))
    {
        for (i, (own, lean, levels)) in laid.into_iter().enumerate() {
            let off = way * way.abs().dot(half + own) + lean - way * lean.dot(way);
            let made = if i % 2 == 0 { block } else { inside_out };
            let one = placed(&made(half), turn, Vec3::ZERO);
            let other = placed(&made(own), turn, turn * off);
            for level in levels {
                let name = format!("{way}, {lean}, {level:?}, {turn}");
                for (pair, side) in [([&one, &other], 1.0), ([&other, &one], -1.0)] {
                    let gap = at_level(pair[0], pair[1], *level);
                    assert!(gap.gap.abs() < 1e-6, "{name}: {gap:?}");
                    assert!(gap.way.dot(turn * way) * side > 0.999, "{name}: {gap:?}");
                    sound(&gap, pair, &name);
                }
            }
        }
    }
}

#[test]
fn blocks_that_meet_at_edges_and_corners_leave_each_other() {
    let cube = block(Vec3::splat(0.5));
    let on_edge = Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);
    let across = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * on_edge;
    let high = Vec3::Y * 2.0_f32.sqrt();
    let on_corner = Quat::from_rotation_arc(Vec3::ONE.normalize(), Vec3::Y);
    let tall = Vec3::Y * 3.0_f32.sqrt();
    for (turns, off) in [
        ([on_edge, across], high),
        ([on_corner, on_corner], tall),
        ([Quat::IDENTITY; 2], Vec3::ONE),
        ([Quat::IDENTITY; 2], Vec3::new(1.0, 1.0, 0.0)),
    ] {
        let one = placed(&cube, turns[0], Vec3::ZERO);
        let gap = exact(&one, &placed(&cube, turns[1], off));
        assert!(gap.gap.abs() < 1e-6, "{off}: {gap:?}");
        let further = placed(&cube, turns[1], off + gap.way * 0.01);
        let after = exact(&one, &further).gap;
        assert!(after > 4e-3, "{off}: {gap:?}, then {after}");
    }
}

#[test]
fn a_capsule_right_through_a_block_is_touched_on_its_outside() {
    let post = [[Vec3::Y, Vec3::NEG_Y]];
    for half in [Vec3::splat(0.5), Vec3::new(2.0, 0.5, 2.0)] {
        for lean in [0.0, 1e-4, 0.05, 0.6] {
            let turn = Quat::from_rotation_z(lean);
            let core = post.map(|ends| ends.map(|end| turn * end));
            let pair = [still(&joined(&core, 0.1)), still(&block(half))];
            for level in LEVELS {
                let name = format!("{half}, {lean}, {level:?}");
                let gap = at_level(&pair[0], &pair[1], level);
                let round = from_core(&core, gap.at[0]);
                assert!((round - 0.1).abs() < 1e-5, "{name}: {gap:?}, {round}");
                let within = match level {
                    Level::Exact => 1e-3,
                    Level::Within(most) => most,
                };
                assert!((gap.gap + 0.6).abs() < within, "{name}: {gap:?}");
                sound(&gap, [&pair[0], &pair[1]], &name);
                let back = at_level(&pair[1], &pair[0], level);
                let round = from_core(&core, back.at[1]);
                assert!((round - 0.1).abs() < 1e-5, "{name}: {back:?}, {round}");
            }
        }
    }
}

#[test]
fn a_place_of_joined_capsules_is_on_the_outside_of_them_all() {
    let mut cases = Cases::new(3);
    let (mut deep, mut crook) = (0, 0);
    for case in 0..400 {
        let mut any = |reach| some(&mut cases, reach);
        let joint = any(0.2);
        let core = [[joint, any(1.0)], [joint, any(1.0)], [joint, any(1.0)]];
        let core = &core[..=case % 3];
        if core.iter().any(|[from, to]| from.distance(*to) < 0.05) {
            continue;
        }
        let thing = still(&joined(core, 0.1));
        let (small, wide) = (any(0.3), any(0.3).abs() + 0.05);
        let turn = turned(&mut cases);
        let others = [
            moved(&ball(0.05), joint + small * 0.5),
            placed(&block(wide), turn, small),
            placed(&capsule(0.4, 0.07), turn, small),
        ];
        for (other, level) in others.iter().zip(LEVELS.into_iter().cycle().skip(case % 3)) {
            let gap = at_level(&thing, other, level);
            let round = from_core(core, gap.at[0]);
            let name = format!("{case}, {level:?}");
            assert!((round - 0.1).abs() < 1e-5, "{name}: {gap:?}, {round}");
            sound(&gap, [&thing, other], &name);
            deep += u16::from(gap.gap < -0.1);
            crook += u16::from(gap.gap < 0.0 && gap.gap >= -0.1);
        }
        let at = joint + small * 0.3;
        let found = thing.at(thing.nearest(at).unwrap()).unwrap();
        let round = from_core(core, found.at);
        assert!((round - 0.1).abs() < 1e-5, "{case}: {found:?}, {round}");
    }
    assert!(deep > 100 && crook > 100, "{deep} {crook}");
}

#[test]
fn a_bead_in_a_crook_is_as_deep_as_the_way_out_of_it() {
    for angle in [90.0_f32, 40.0, 8.0] {
        let half = (angle * 0.5).to_radians();
        let arms = [half, -half].map(|turn| Vec2::from_angle(turn) * 3.0);
        let core = arms.map(|arm| [Vec3::ZERO, arm.extend(0.0)]);
        let thing = still(&joined(&core, 0.1));
        let bead = moved(&ball(0.0), Vec3::X * 0.05);
        let gap = exact(&thing, &bead);
        let round = from_core(&core, gap.at[0]);
        assert!((round - 0.1).abs() < 1e-5, "{angle}: {gap:?}, {round}");
        sound(&gap, [&thing, &bead], "a bead in a crook");
        let least = 0.1 - from_core(&core, Vec3::X * 0.05);
        assert!(gap.gap <= -least + 1e-6, "{angle}: {gap:?}, not {least}");
    }
}

#[test]
fn a_solid_whose_seam_comes_apart_has_no_inside() {
    let (points, triangles) = sides(Vec3::splat(0.5));
    let corners = triangles.concat();
    let torn = corners
        .iter()
        .map(|i| vertex(points[usize::try_from(*i).unwrap()], Vec3::Y));
    let torn: Vec<_> = torn.collect();
    let indices: Vec<u32> = (0..36).collect();
    let thing = Touchable::mesh(&torn, &indices);
    let bead = still(&ball(0.0));
    let bent = |by: &dyn Fn(usize, Vec3) -> Vec3| {
        let own = torn.iter().enumerate().map(|(i, one)| crate::Vertex {
            at: by(i / 3, one.at.into()).to_array(),
            ..*one
        });
        let own: Vec<_> = own.collect();
        exact(&bead, &thing.bent(Mat4::IDENTITY, &own).unwrap()).gap
    };
    let low = |face: usize| (6..8).contains(&face);
    let whole = bent(&|_, at| at * Vec3::new(1.0, 2.0, 1.0));
    assert!((whole + 0.5).abs() < 1e-6, "{whole}");
    let open = bent(&|face, at| at - Vec3::Y * f32::from(u8::from(low(face))));
    assert!((open - 0.5).abs() < 1e-6, "{open}");
    let split = bent(&|face, at| at + Vec3::Y * 0.01 * f32::from(u8::from(face == 0)));
    assert!(split > 0.0, "{split}");
    let hair = bent(&|face, at| at + Vec3::Y * 3e-8 * f32::from(u8::from(low(face))));
    assert!((hair + 0.5).abs() < 1e-6, "{hair}");
}

#[test]
fn two_solids_that_shared_a_seam_stay_solid_when_they_part() {
    let (points, triangles) = sides(Vec3::splat(0.5));
    let mut vertices = Vec::new();
    for shift in [Vec3::ZERO, Vec3::X] {
        let corner = |i: &u32| points[usize::try_from(*i).unwrap()] + shift;
        let corners = triangles.as_flattened().iter();
        vertices.extend(corners.map(|i| vertex(corner(i), Vec3::Y)));
    }
    let indices: Vec<u32> = (0..72).collect();
    let thing = Touchable::mesh(&vertices, &indices);
    for one in &mut vertices[36..] {
        one.at[0] += 3.0;
    }
    let apart = thing.bent(Mat4::IDENTITY, &vertices).unwrap();
    for x in [0.0, 4.0] {
        let gap = exact(&moved(&ball(0.0), Vec3::X * x), &apart).gap;
        assert!((gap + 0.5).abs() < 1e-6, "{x}: {gap}");
    }
}
