use crate::bendy::tapered;
use crate::{firm, none, slice};
use loom_physics::{Bound, Quat, Slice, Soft, SoftId, Vec3, World};

const ROWS: u8 = 16;

pub(crate) struct Sheet(Vec<[Bound; 2]>);

impl Sheet {
    pub(crate) fn of(soft: &Soft, slices: &[Slice]) -> Self {
        Self::across(soft, slices, Vec3::X)
    }

    pub(crate) fn across(soft: &Soft, slices: &[Slice], side: Vec3) -> Self {
        let each = slices.iter().zip(slices.iter().skip(1));
        let rows = each.flat_map(|(one, next)| {
            let way = (next.at - one.at).normalize();
            let across = (side - way * way.dot(side)).normalize();
            (0..=ROWS).map(move |row| {
                let share = f32::from(row) / f32::from(ROWS);
                let flat = [one, next].map(|own| (own.wide - own.thick).max(own.thick * 0.1));
                let wide = flat[0] + (flat[1] - flat[0]) * share;
                let half = across * (wide * 0.5);
                let at = one.at.lerp(next.at, share);
                [soft.bind(at - half), soft.bind(at + half)]
            })
        });
        Self(rows.collect())
    }

    pub(crate) fn at(&self, soft: &Soft) -> Vec<[Vec3; 2]> {
        let each = self.0.iter();
        each.map(|row| row.each_ref().map(|on| soft.at(on)))
            .collect()
    }
}

fn cut([a, b, c]: [Vec3; 3], [from, to]: [Vec3; 2]) -> bool {
    let up = (b - a).cross(c - a);
    let [high, low] = [from, to].map(|at| (at - a).dot(up));
    let at = from.lerp(to, high / (high - low));
    let within = |[one, next]: [Vec3; 2]| (next - one).cross(at - one).dot(up) >= 0.0;
    (high > 0.0) != (low > 0.0) && [[a, b], [b, c], [c, a]].into_iter().all(within)
}

pub(crate) fn crossed(world: &World, both: &[(SoftId, Sheet); 2]) -> bool {
    let [one, other] = both
        .each_ref()
        .map(|(id, sheet)| sheet.at(world.soft(*id).unwrap()));
    let faces = |rows: &[[Vec3; 2]]| -> Vec<[Vec3; 3]> {
        let each = rows.windows(2);
        each.flat_map(|two| {
            let [[a, b], [c, d]] = [two[0], two[1]];
            [[a, b, c], [b, d, c]]
        })
        .collect()
    };
    let edges = |rows: &[[Vec3; 2]]| -> Vec<[Vec3; 2]> {
        let along = rows.windows(2);
        let along = along.flat_map(|two| [0, 1].map(|end| [two[0][end], two[1][end]]));
        rows.iter().copied().chain(along).collect()
    };
    let through = |one: &[[Vec3; 2]], other: &[[Vec3; 2]]| {
        let edges = edges(other);
        let mut faces = faces(one).into_iter();
        faces.any(|face| edges.iter().any(|edge| cut(face, *edge)))
    };
    through(&one, &other) || through(&other, &one)
}

type Keys = [(f32, [f32; 6]); 9];

const HEADS: [Keys; 2] = [
    [
        (1.0, [0.0, 0.0, 0.45, 0.05, -0.05, 0.0]),
        (2.5, [0.225, 0.03, 0.3, 0.12, 0.05, 0.05]),
        (3.4, [0.225, 0.02, 0.2, 0.16, 0.0, 0.05]),
        (4.0, [0.217, 0.0, 0.1, 0.1, -0.22, 0.02]),
        (4.55, [0.217, 0.0, 0.1, 0.1, -0.2, 0.0]),
        (4.8, [0.195, 0.08, 0.3, 0.02, 0.18, 0.16]),
        (5.6, [0.225, 0.02, 0.4, 0.14, 0.02, 0.04]),
        (6.6, [0.232, 0.02, 0.3, 0.2, 0.05, 0.06]),
        (8.0, [0.045, 0.0, 0.15, 0.04, 0.0, 0.0]),
    ],
    [
        (1.2, [0.0, 0.0, -0.35, -0.04, 0.0, 0.0]),
        (2.7, [-0.15, 0.02, -0.2, -0.1, 0.05, 0.05]),
        (3.1, [-0.15, 0.02, 0.1, -0.08, 0.05, 0.04]),
        (3.5, [-0.18, 0.04, 0.5, -0.04, 0.16, 0.08]),
        (4.4, [-0.165, 0.03, 0.3, -0.06, 0.1, 0.05]),
        (4.75, [-0.15, 0.1, 0.1, 0.02, 0.2, 0.2]),
        (5.6, [-0.165, 0.0, -0.4, -0.12, 0.0, 0.04]),
        (6.6, [-0.165, 0.02, -0.25, -0.18, 0.04, 0.06]),
        (8.0, [-0.03, 0.0, -0.1, -0.03, 0.0, 0.0]),
    ],
];

fn keyed(keys: &Keys, at: f32) -> [f32; 6] {
    let mut now = keys[0].1;
    for two in keys.windows(2) {
        let [(from, one), (to, next)] = [two[0], two[1]];
        if at > from {
            let far = ((at - from) / (to - from)).min(1.0);
            let share = far * far * far * (far * (far * 6.0 - 15.0) + 10.0);
            now = std::array::from_fn(|own| one[own] + (next[own] - one[own]) * share);
        }
    }
    now
}

fn head(who: usize, at: f32) -> impl Fn(Vec3) -> Vec3 {
    let [lean, bow, turn, tilt, nod, squash] = keyed(&HEADS[who], at);
    let (way, size) = [(-1.0, 1.0), (1.0, 0.93)][who];
    let neck = Vec3::Y * 0.208 * size;
    let own = Quat::from_rotation_z(-tilt) * Quat::from_rotation_y(turn);
    let own = own * Quat::from_rotation_x(nod);
    let body = Quat::from_rotation_z(-lean) * Quat::from_rotation_x(bow);
    let wider = (1.0 - squash).sqrt().recip();
    let squashed = Vec3::new(wider, 1.0 - squash, wider);
    let seat = Vec3::new(way * 0.104, 0.0011 * way - 0.0057, 0.0);
    let facing = Quat::from_rotation_y(way * -0.16);
    move |at| seat + facing * (body * ((neck + own * (at - neck)) * squashed))
}

fn inner(who: usize) -> Vec<Slice> {
    let cuts = [
        (0.02, 0.306, -0.006, 0.024, 0.007),
        (0.026, 0.338, -0.013, 0.036, 0.0065),
        (0.033, 0.37, -0.016, 0.042, 0.006),
        (0.04, 0.4, -0.011, 0.04, 0.0055),
        (0.046, 0.421, 0.006, 0.032, 0.005),
        (0.05, 0.427, 0.028, 0.012, 0.005),
    ];
    let (way, size) = [(1.0, 1.0), (-1.0, 0.93)][who];
    let own = |(x, y, z, wide, thick): (f32, f32, f32, f32, f32)| {
        slice(Vec3::new(x * way, y, z) * size, wide * size, thick * size)
    };
    cuts.map(own).to_vec()
}

struct Played {
    crossed: usize,
    jerk: f32,
    ends: Vec<Vec3>,
}

fn played([from, until]: [f32; 2], rate: f32, rough: bool) -> Played {
    let mut world = World::default();
    let both = [0, 1].map(|who| {
        let slices = inner(who);
        let mut soft = Soft::bendy(slices.clone(), Vec3::X, 90.0, 10);
        (soft.firmness, soft.damping, soft.rough) = (1.5e6, 7.0, rough);
        let sheet = Sheet::of(&soft, &slices);
        (world.add_soft(soft.held(slices[0].at)), sheet)
    });
    let mut played = Played {
        crossed: 0,
        jerk: 0.0,
        ends: Vec::new(),
    };
    let mut last: Vec<Vec<Vec3>> = Vec::new();
    let steps = (1_u16..).map(|step| from + f32::from(step) / rate);
    for at in steps.take_while(|at| *at < until) {
        for (who, (id, _)) in both.iter().enumerate() {
            world.lead(*id, &head(who, at), 0.05);
        }
        world.step(rate.recip(), &none);
        if at < from + 0.4 {
            continue;
        }
        played.crossed += usize::from(crossed(&world, &both));
        let each = both.iter();
        let now = each.flat_map(|(id, sheet)| sheet.at(world.soft(*id).unwrap()));
        last.push(now.flatten().collect());
        if let [.., a, b, c, d] = last.as_slice() {
            let own = (0..d.len()).map(|on| (d[on] - a[on] + (b[on] - c[on]) * 3.0).length());
            played.jerk = own.fold(played.jerk, f32::max);
        }
    }
    played.jerk *= rate.powi(3);
    played.ends = last.pop().unwrap();
    played
}

const MEETINGS: [[f32; 2]; 2] = [[1.6, 3.5], [4.4, 7.6]];

#[test]
fn two_long_ears_stay_on_their_own_side_in_both_meetings_and_do_so_again() {
    for meeting in MEETINGS {
        for rate in [24.0, 60.0, 96.0, 144.0] {
            let own = played(meeting, rate, false);
            assert_eq!(own.crossed, 0, "{meeting:?} at {rate}");
            let again = played(meeting, rate, false);
            assert_eq!(own.ends, again.ends, "{meeting:?} at {rate}");
        }
        let through = played(meeting, 96.0, true);
        assert!(through.crossed > 60, "they never came near: {meeting:?}");
    }
}

#[test]
fn two_long_ears_come_together_and_part_without_a_jolt() {
    for (meeting, most) in MEETINGS.into_iter().zip([2000.0, 6000.0]) {
        let jerk = played(meeting, 96.0, false).jerk;
        assert!(jerk < most, "{meeting:?}: {jerk}");
    }
}

pub(crate) fn kinds() -> [(&'static str, Soft, Vec<Slice>); 6] {
    let even = |wide: f32, thick: f32| [(wide, thick); 3];
    let made = |sizes: [(f32, f32); 3], density: f32, links: u8, firmness: f32| {
        let long = 0.3;
        let slices = sizes.into_iter().zip([0.0, 0.5, 1.0]);
        let slices = slices.map(|((wide, thick), at)| slice(Vec3::Y * (at * long), wide, thick));
        let soft = firm(tapered(long, sizes, density, links), firmness);
        (soft, slices.collect::<Vec<_>>())
    };
    let ears = [(0.05, 0.014), (0.08, 0.012), (0.03, 0.008)];
    let all = [
        ("a strap", made(even(0.05, 0.004), 300.0, 8, 4e6)),
        ("a blade", made(even(0.006, 5e-4), 700.0, 8, 5e9)),
        ("a tapered ear", made(ears, 100.0, 8, 4e5)),
        ("a stem", made(even(0.004, 0.004), 500.0, 6, 5e7)),
        ("one link", made(even(0.03, 0.003), 300.0, 1, 4e6)),
        ("many links", made(even(0.03, 0.003), 300.0, 32, 4e6)),
    ];
    all.map(|(name, (soft, slices))| (name, soft, slices))
}

pub(crate) fn pair(
    one: &(&str, Soft, Vec<Slice>),
    other: &(&str, Soft, Vec<Slice>),
) -> (World, [(SoftId, Sheet); 2]) {
    let mut world = World::default();
    let mut add = |(_, soft, slices): &(&str, Soft, Vec<Slice>)| {
        let sheet = Sheet::of(soft, slices);
        (world.add_soft(soft.clone().held(Vec3::ZERO)), sheet)
    };
    let both = [add(one), add(other)];
    (world, both)
}

pub(crate) fn tilted(at: Vec3, tilt: f32, spin: f32) -> impl Fn(Vec3) -> Vec3 {
    let turn = Quat::from_rotation_y(spin) * Quat::from_rotation_z(tilt);
    move |own| at + turn * own
}
