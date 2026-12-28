use super::things::{ball, globe, moved, sides, some, still, upright, vertex};
use super::{FAR, exact};
use crate::cases::Cases;
use crate::touch::tips::tips;
use crate::touch::triangle::{nearest, over};
use crate::touch::{Gap, Level, Posed, Touchable, touch};
use crate::{Coat, Skin, Vertex};
use glam::{Mat4, Quat, Vec3};
use std::collections::BTreeMap;

fn to_tips(at: Vec3, thing: &Posed) -> Gap {
    let met = touch(&moved(&ball(0.0), at), thing, FAR, Level::Exact);
    met.unwrap().tips.unwrap()
}

fn square() -> (Vec<Vertex>, Vec<u32>) {
    let at = [
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 1.0),
    ];
    let vertices = at.map(|(x, z)| vertex(Vec3::new(x, 0.0, z), Vec3::Y));
    (vertices.to_vec(), (0..6).collect())
}

fn shifted(vertices: &[Vertex], by: impl Fn(usize) -> Vec3) -> Vec<Vertex> {
    let own = vertices.iter().enumerate().map(|(i, one)| Vertex {
        at: (Vec3::from(one.at) + by(i)).to_array(),
        ..*one
    });
    own.collect()
}

#[test]
fn no_fibres_hang_between_the_sides_of_a_torn_seam() {
    let (vertices, indices) = square();
    for mask in [
        [0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        [0.4, 0.4, 0.4, 1.0, 0.7, 1.0],
    ] {
        let thing = Touchable::mesh(&vertices, &indices).with_coat(&upright(0.1), &mask);
        let middle = Vec3::new(1.5, 0.0, 0.5);
        for (by, least) in [(2.0, 0.7), (0.02, 0.0)] {
            let own = shifted(&vertices, |i| Vec3::X * f32::from(u8::from(i > 2)) * by);
            let torn = thing.bent(Mat4::IDENTITY, &own).unwrap();
            let middle = Vec3::new(0.5 + by * 0.5, 0.03, 0.5);
            let gap = to_tips(middle, &torn);
            assert!(gap.gap > least + 6e-3, "{by}: {gap:?}");
        }
        assert!(to_tips(middle, &still(&thing)).gap > 0.0);
        let one_end = shifted(&vertices, |i| Vec3::X * f32::from(u8::from(i == 3)) * 2.0);
        let torn = thing.bent(Mat4::IDENTITY, &one_end).unwrap();
        let gap = to_tips(Vec3::new(1.5, 0.0, 0.1), &torn);
        assert!(gap.gap > 0.2, "{gap:?}");
    }
}

fn torn_block() -> (Vec<Vertex>, Vec<u32>) {
    let (points, triangles) = sides(Vec3::splat(0.5));
    let corner = |i: &u32| points[usize::try_from(*i).unwrap()];
    let vertices = triangles.iter().flat_map(|side| {
        let [a, b, c] = side.each_ref().map(corner);
        let up = (b - a).cross(c - a).normalize();
        [a, b, c].map(|at| vertex(at, up))
    });
    (vertices.collect(), (0..36).collect())
}

#[test]
fn two_furred_solids_that_part_are_each_closed() {
    let (one, _) = torn_block();
    let other = shifted(&one, |_| Vec3::new(1.0, 1.0, 0.0));
    let both = [one, other].concat();
    let mask: Vec<f32> = (0_u8..72).map(|i| f32::from(i / 6 % 4) / 3.0).collect();
    let indices: Vec<u32> = (0..72).collect();
    let thing = Touchable::mesh(&both, &indices).with_coat(&upright(0.1), &mask);
    let away = shifted(&both, |i| Vec3::X * f32::from(u8::from(i >= 36)) * 3.0);
    let apart = thing.bent(Mat4::IDENTITY, &away).unwrap();
    for middle in [Vec3::ZERO, Vec3::new(4.0, 1.0, 0.0)] {
        let gap = to_tips(middle, &apart);
        assert!(gap.gap <= -0.5 + 1e-6, "{middle}: {gap:?}");
    }
    let between = to_tips(Vec3::new(2.0, 0.5, 0.0), &apart);
    assert!(between.gap > 1.2, "{between:?}");
}

#[test]
fn a_seam_is_as_open_wherever_its_mesh_is() {
    let (vertices, indices) = torn_block();
    let bead = still(&ball(0.0));
    for (away, open) in [(0.0, 0.01), (1e5, 0.01), (1e5, 1e-5), (-9e5, 0.01)] {
        for along in [Vec3::X, Vec3::Z] {
            let own = shifted(&vertices, |_| along * away);
            let thing = Touchable::mesh(&own, &indices);
            let back = Mat4::from_translation(along * -away);
            let whole = thing.bent(back, &own).unwrap();
            assert!((exact(&bead, &whole).gap + 0.5).abs() < 1e-6, "{away}");
            let split = shifted(&own, |i| Vec3::Y * open * f32::from(u8::from(i / 6 == 3)));
            let split = thing.bent(back, &split).unwrap();
            let gap = exact(&bead, &split).gap;
            assert!((gap - 0.5).abs() < 0.02, "{away}, {open}, {along}: {gap}");
        }
    }
}

#[test]
fn a_seam_whose_sides_name_their_joints_in_another_order_stays_closed() {
    let (vertices, indices) = torn_block();
    let own = shifted(&vertices, |_| Vec3::X * 300.0);
    let skins: Vec<Skin> = (0..36_u8)
        .map(|i| {
            let (joints, weights) = if i / 6 % 2 == 0 {
                ([0, 1, 2, 0], [0.2, 0.3, 0.5, 0.0])
            } else {
                ([2, 0, 1, 0], [0.5, 0.2, 0.3, 0.0])
            };
            Skin { joints, weights }
        })
        .collect();
    let thing = Touchable::skinned(&own, &skins, &indices);
    let mut cases = Cases::new(3104);
    for case in 0..100 {
        let pivot = Mat4::from_translation(Vec3::X * 300.0);
        let palette = [(); 3].map(|()| {
            let turn = Quat::from_scaled_axis(some(&mut cases, 0.4));
            pivot * Mat4::from_quat(turn) * pivot.inverse()
        });
        let posed = thing.pose(Mat4::IDENTITY, &palette).unwrap();
        let gap = exact(&moved(&ball(0.0), Vec3::X * 300.0), &posed).gap;
        assert!(gap < -0.3, "{case}: {gap}");
    }
}

fn reordered(own: &[Vertex], pulls: [f32; 3], other: impl Fn(u8) -> bool) -> Touchable {
    let [a, b, c] = pulls;
    let skin = |side: u8| {
        let (joints, weights) = if other(side) {
            ([2, 0, 1, 0], [c, a, b, 0.0])
        } else {
            ([0, 1, 2, 0], [a, b, c, 0.0])
        };
        Skin { joints, weights }
    };
    let skins: Vec<Skin> = (0..36_u8).map(|i| skin(i / 3)).collect();
    let indices: Vec<u32> = (0..36).collect();
    Touchable::skinned(own, &skins, &indices)
}

fn is_whole(own: &[Vertex], posed: &Posed) {
    let corners = posed.skin().body().triangles.iter().flatten();
    let mut places = BTreeMap::new();
    for (vertex, at) in own.iter().zip(corners) {
        let first = places.entry(vertex.at.map(f32::to_bits)).or_insert(*at);
        assert_eq!(first, at, "{vertex:?}");
    }
    assert_eq!(places.len(), 8);
}

#[test]
fn no_way_up_slips_through_a_seam_that_is_only_rounded_apart() {
    let (own, _) = torn_block();
    let bead = still(&ball(0.01));
    for along in [Vec3::X, Vec3::Y, Vec3::Z] {
        let palette = [2.0, -3.0, 1.0].map(|by| Mat4::from_translation(along * by));
        for odd in 0..12 {
            let thing = reordered(&own, [0.2, 0.3, 0.5], |side| side == odd);
            let furred = thing.clone().with_coat(&upright(0.1), &[]);
            let posed = thing.pose(Mat4::IDENTITY, &palette).unwrap();
            for level in [Level::Exact, Level::LIVE] {
                for pair in [[&bead, &posed], [&posed, &bead]] {
                    let met = touch(pair[0], pair[1], 0.0, level);
                    let gap = met.expect("a bead in a block").skin.gap;
                    assert!((gap + 0.51).abs() < 0.005, "{along}, {odd}: {gap}");
                }
                let furred = furred.pose(Mat4::IDENTITY, &palette).unwrap();
                let met = touch(&bead, &furred, 0.0, level).unwrap();
                let tips = met.tips.unwrap().gap;
                assert!(tips < -0.6, "{along}, {odd}: {tips}");
            }
            is_whole(&own, &posed);
        }
    }
}

#[test]
fn a_seam_is_whole_however_large_what_cancels_in_it_is() {
    let (own, _) = torn_block();
    let mut cases = Cases::new(3110);
    for case in 0..3_000_u16 {
        let mut part = || f32::from(cases.below(1_000) + 1);
        let pulls = [part(), part(), part()];
        let pulls = pulls.map(|pull| pull / pulls.iter().sum::<f32>());
        let far = cases.pick(&[1.0, 30.0, 1_000.0]);
        let palette = [(); 3].map(|()| {
            let turn = Quat::from_scaled_axis(some(&mut cases, 3.0));
            Mat4::from_rotation_translation(turn, some(&mut cases, far))
        });
        let odd = u8::try_from(case % 12).unwrap();
        let thing = reordered(&own, pulls, |side| side == odd);
        let place = Mat4::from_rotation_translation(
            Quat::from_scaled_axis(some(&mut cases, 3.0)),
            some(&mut cases, 10.0),
        );
        is_whole(&own, &thing.pose(place, &palette).unwrap());
    }
}

#[test]
fn a_mask_is_mixed_before_it_is_too_short_to_grow() {
    let own = [Vec3::ZERO, Vec3::Z, Vec3::X].map(|at| vertex(at, Vec3::Y));
    let coat = upright(0.1);
    let grown = |mask: &[f32; 3]| still(&Touchable::mesh(&own, &[0, 1, 2]).with_coat(&coat, mask));
    let middle = Vec3::new(1.0, 0.0, 1.0) / 3.0;
    let mixed = grown(&[0.049, 0.051, 0.051]);
    let met = touch(
        &moved(&ball(0.0), middle + Vec3::Y * 0.2),
        &mixed,
        FAR,
        Level::Exact,
    );
    let met = met.unwrap();
    let tall = met.skin.gap - met.tips.unwrap().gap;
    assert!((tall - 0.1 * 0.151 / 3.0).abs() < 1e-6, "{tall}");
    let mut cases = Cases::new(3107);
    let (mut bare, mut tall) = (0, 0);
    for case in 0..60 {
        let mut any = || f32::from(cases.below(101)) / 1_000.0;
        let mask = [any(), any(), any()];
        let thing = grown(&mask);
        let roots = Coat {
            density: 40.0,
            seed: case,
            ..coat
        };
        for root in roots.roots(&own, &[0, 1, 2], &mask) {
            let [z, x] = root.share;
            let gap = to_tips(Vec3::new(x, root.length * 0.1, z), &thing);
            assert!(gap.gap.abs() < 1e-6, "{mask:?}, {root:?}: {gap:?}");
            tall += 1;
        }
        for [z, x] in super::shares() {
            let [z, x] = [z, x].map(crate::touch::narrow);
            let share = mask[0] * (1.0 - z - x) + mask[1] * z + mask[2] * x;
            if share < 0.0499 {
                let gap = to_tips(Vec3::new(x, 0.0, z), &thing);
                assert!(gap.gap.abs() < 1e-6, "{mask:?}, {x}, {z}: {gap:?}");
                bare += 1;
            }
        }
    }
    assert!(bare > 500 && tall > 500, "{bare} {tall}");
}

#[test]
fn tips_of_any_mask_are_closed_and_know_the_skin_under_them() {
    let (block, _) = torn_block();
    let (round, faces) = globe(0.5, 1);
    let (thin, thick) = (0.05, 0.05_f32.next_down());
    let mut cases = Cases::new(3108);
    for case in 0..300 {
        let kinds = [0.0, 0.02, thick, thin, 0.06, 0.4, 0.7, 1.0];
        let mut mask =
            |count: usize| -> Vec<f32> { (0..count).map(|_| cases.pick(&kinds)).collect() };
        let (faces, places, growth) = if case % 2 == 0 {
            let all: Vec<usize> = (0..36).collect();
            let place = |one: &Vertex| {
                block
                    .iter()
                    .position(|other| other.at.map(f32::to_bits) == one.at.map(f32::to_bits))
            };
            let places: Vec<usize> = block.iter().map(|one| place(one).unwrap()).collect();
            (all.as_chunks::<3>().0.to_vec(), places, mask(36))
        } else {
            let of = |i: &u32| usize::try_from(*i).unwrap();
            let faces: Vec<usize> = faces.iter().map(of).collect();
            let all = (0..round.len()).collect();
            (faces.as_chunks::<3>().0.to_vec(), all, mask(round.len()))
        };
        let found = tips(&faces, &places, &growth);
        let key = |i: usize| {
            let tip = found.corners[i];
            let [a, b, c] = tip.of.map(|at| places[at]);
            (a, b, c, tip.share.map(f64::to_bits), tip.grown.to_bits())
        };
        let mut open = BTreeMap::new();
        for [a, b, c] in &found.faces {
            for (from, to) in [(*a, *b), (*b, *c), (*c, *a)] {
                *open.entry((key(from), key(to))).or_insert(0) += 1;
                *open.entry((key(to), key(from))).or_insert(0) -= 1;
            }
        }
        assert!(open.values().all(|count| *count == 0), "{case}: {growth:?}");
        let points = if case % 2 == 0 { &block } else { &round };
        let at = |face: [usize; 3], share| {
            let of = face.map(|i| Vec3::from(points[i].at).as_dvec3());
            over(&of, share)
        };
        for (i, face) in found.faces.iter().enumerate() {
            let Some(under) = found.under.get(i) else {
                continue;
            };
            for (corner, share) in face.iter().zip([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]) {
                let tip = found.corners[*corner];
                let on = under.at(share);
                let off = at(faces[on.triangle], on.share).distance(at(tip.of, tip.share));
                assert!(off < 1e-6, "{case}: {off}");
            }
        }
    }
}

#[test]
fn a_crook_in_mixed_fur_names_the_skin_under_what_it_meets() {
    let (round, faces) = globe(0.3, 2);
    let mut cases = Cases::new(3109);
    let mut buried = 0;
    for case in 0..150 {
        let mask: Vec<f32> = (0..round.len())
            .map(|_| cases.pick(&[0.0, 0.03, 0.2, 1.0]))
            .collect();
        let cheek = Touchable::mesh(&round, &faces).with_coat(&upright(0.05), &mask);
        let ends = [(); 3].map(|()| some(&mut cases, 0.3) + Vec3::X * 0.3);
        let arms = Touchable::hull(&ends, &[[0, 1, 1], [0, 2, 2]], 0.1);
        let pair = [still(&arms), still(&cheek)];
        for level in [Level::Exact, Level::LIVE] {
            let met = touch(&pair[0], &pair[1], FAR, level).unwrap();
            let gap = met.tips.unwrap();
            let [own, there] = [0, 1].map(|i| pair[i].at(gap.spots[i]).unwrap().at);
            assert!(own.distance(gap.at[0]) < 1e-5, "{case}: {gap:?}");
            assert!(there.distance(gap.at[1]) < 0.08, "{case}: {gap:?}");
            buried += u16::from(gap.gap < -0.1);
        }
    }
    assert!(buried > 50, "{buried}");
}

fn patches() -> [[Vec3; 3]; 4] {
    let round = [Vec3::X, Vec3::NEG_Z, Vec3::NEG_X, Vec3::Z];
    [0, 1, 2, 3].map(|i| [Vec3::ZERO, round[i], round[(i + 1) % 4]])
}

fn patchwork(grown: [[f32; 3]; 4]) -> Posed {
    let own = patches().concat();
    let own: Vec<Vertex> = own.iter().map(|at| vertex(*at, Vec3::Y)).collect();
    let indices: Vec<u32> = (0..12).collect();
    let mask = grown.concat();
    still(&Touchable::ground(&own, &indices).with_coat(&upright(0.1), &mask))
}

#[test]
fn fibres_of_many_heights_round_one_vertex_leave_nothing_down_to_the_skin() {
    let near = |grown: [[f32; 3]; 4], at: Vec3| {
        let tops = patches().into_iter().zip(grown);
        let far = tops.map(|(top, tall)| {
            let lifted = |i: usize| (top[i] + Vec3::Y * tall[i] * 0.1).as_dvec3();
            let top = [0, 1, 2].map(lifted);
            nearest(at.as_dvec3(), &top).1.sqrt()
        });
        crate::touch::narrow(far.fold(f64::INFINITY, f64::min))
    };
    let told = |grown: [[f32; 3]; 4], at: Vec3| {
        let moss = patchwork(grown);
        for (level, most) in [(Level::Exact, 1e-4), (Level::LIVE, 5e-3)] {
            let gap = touch(&moved(&ball(0.0), at), &moss, FAR, level);
            let gap = gap.unwrap().tips.unwrap().gap;
            let want = -near(grown, at);
            assert!((gap - want).abs() < most, "{grown:?}, {at}: {gap}, {want}");
        }
    };
    let level = [0.5, 0.6, 0.7, 1.0].map(|one| [one; 3]);
    for at in [Vec3::new(0.001, 0.01, -0.001), Vec3::Y * 0.01] {
        assert!((near(level, at) - 0.04).abs() < 2e-5);
        for turn in 0..4 {
            let mut grown = level;
            grown.rotate_left(turn);
            told(grown, at);
        }
    }
    let mut cases = Cases::new(3111);
    for case in 0..200 {
        let mut any = || cases.pick(&[0.45, 0.5, 0.6, 0.7, 0.85, 1.0]);
        let grown = [(); 4].map(|()| {
            let one = any();
            if case % 2 == 0 {
                [one; 3]
            } else {
                [one, any(), any()]
            }
        });
        let off = some(&mut cases, 0.02);
        told(grown, off.with_y(off.y.abs() + 0.01));
    }
}
