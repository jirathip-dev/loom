use super::things::{block, joined, some, still};
use super::{FAR, into_box, shares, sound};
use crate::cases::Cases;
use crate::touch::triangle::over;
use crate::touch::{Gap, Level, Posed, Touchable, touch};
use glam::Vec3;

const LEVELS: [Level; 3] = [Level::Exact, Level::LIVE, Level::Within(0.05)];

fn allowed(level: Level, deep: f32) -> f32 {
    match level {
        Level::Exact => 1e-4_f32.max(deep * 1e-3),
        Level::Within(most) => most,
    }
}

fn both_ways(pair: [&Posed; 2], level: Level, reach: f32, name: &str) -> [Gap; 2] {
    [pair, [pair[1], pair[0]]].map(|pair| {
        let gap = touch(pair[0], pair[1], reach, level).unwrap().skin;
        sound(&gap, pair, name);
        gap
    })
}

#[test]
fn a_sheet_between_two_balls_is_as_deep_as_its_deepest_place() {
    let pair = still(&joined(&[[Vec3::X * 0.06; 2], [Vec3::X * -0.06; 2]], 0.1));
    let corners = [
        Vec3::ZERO,
        Vec3::new(0.03, 0.06, -0.01),
        Vec3::new(0.03, 0.06, 0.01),
    ];
    let sheet = still(&Touchable::hull(&corners, &[[0, 1, 2]], 0.0));
    for level in LEVELS {
        for reach in [0.0, FAR] {
            for gap in both_ways([&pair, &sheet], level, reach, "a sheet in two balls") {
                let off = (gap.gap + 0.08).abs();
                assert!(off <= allowed(level, 0.08), "{level:?}, {reach}: {gap:?}");
            }
        }
    }
}

#[test]
fn a_corner_just_inside_a_solid_is_not_lost_to_one_on_its_edge() {
    let cube = still(&block(Vec3::splat(0.5)));
    let corners = [
        Vec3::new(0.4995, -0.5, -0.5),
        Vec3::new(0.4995, -0.4996, -0.49),
        Vec3::new(0.4995, -0.4996, -0.48),
    ];
    let sheet = still(&Touchable::hull(&corners, &[[0, 1, 2]], 0.0));
    for level in LEVELS {
        for reach in [0.0, FAR] {
            for gap in both_ways([&cube, &sheet], level, reach, "a sheet at an edge") {
                assert!((gap.gap + 4e-4).abs() < 1e-6, "{level:?}, {reach}: {gap:?}");
            }
        }
    }
}

struct Part {
    core: Vec<[Vec3; 3]>,
    round: f32,
    posed: Posed,
}

impl Part {
    fn new(core: Vec<[Vec3; 3]>, round: f32) -> Self {
        let sides: Vec<[u32; 3]> = (0..)
            .step_by(3)
            .map(|i| [i, i + 1, i + 2])
            .take(core.len())
            .collect();
        let posed = still(&Touchable::hull(&core.concat(), &sides, round));
        Self { core, round, posed }
    }

    fn places(&self) -> impl Iterator<Item = Vec3> {
        let of = self.core.iter().map(|of| of.map(Vec3::as_dvec3));
        of.flat_map(|of| shares().map(move |share| over(&of, share).as_vec3()))
    }

    fn deepest(&self, other: &Self) -> f32 {
        if other.round <= 0.0 {
            return 0.0;
        }
        let deep = self.places().filter_map(|at| {
            let near = other.core.iter().map(|of| off(at, *of)).fold(FAR, f32::min);
            let way_out = || other.posed.at(other.posed.nearest(at).unwrap()).unwrap().at;
            (near < other.round).then(|| way_out().distance(at) + self.round)
        });
        deep.fold(0.0, f32::max)
    }
}

fn off(at: Vec3, of: [Vec3; 3]) -> f32 {
    let of = of.map(Vec3::as_dvec3);
    crate::touch::narrow(crate::touch::triangle::nearest(at.as_dvec3(), &of).1.sqrt())
}

#[test]
fn no_place_is_deeper_under_what_overlaps_than_the_one_found() {
    let mut cases = Cases::new(3121);
    let mut deep = 0;
    for case in 0..150_u16 {
        let mut any = |reach| some(&mut cases, reach);
        let core = (0..2 + case % 4).map(|i| {
            let [a, b, c] = [any(0.1), any(0.1), any(0.1)];
            match (case / 4 + i) % 3 {
                0 => [a; 3],
                1 => [a, b, b],
                _ => [a, b, c],
            }
        });
        let thing = Part::new(core.collect(), 0.1);
        let [a, b, c] = [any(0.15), any(0.15), any(0.15)];
        let other = match case % 3 {
            0 => Part::new(vec![[a, b, c]], 0.0),
            1 => Part::new(vec![[a; 3]], 0.07),
            _ => Part::new(vec![[a, b, b]], 0.03),
        };
        let seen = thing.deepest(&other).max(other.deepest(&thing));
        if seen <= 0.0 {
            continue;
        }
        deep += 1;
        for level in LEVELS {
            let name = format!("{case}, {level:?}");
            for gap in both_ways([&thing.posed, &other.posed], level, FAR, &name) {
                let short = seen + gap.gap;
                assert!(
                    short <= allowed(level, seen) + 1e-6,
                    "{name}: {gap:?}, not {seen}"
                );
                assert!(short > -0.03, "{name}: {gap:?}, but {seen}");
            }
        }
    }
    assert!(deep > 80, "{deep}");
}

#[test]
fn what_has_a_corner_inside_is_inside_at_every_level() {
    let half = Vec3::splat(0.5);
    let cube = still(&block(half));
    let mut cases = Cases::new(3122);
    let (mut held, mut crossed) = (0, 0);
    for case in 0..1_500 {
        let thin = cases.pick(&[1e-4, 1e-3, 1e-2]);
        let edge = Vec3::new(cases.pick(&[0.5, 0.4995, 0.0]), -0.5, 0.45);
        let near = Vec3::new(thin, thin, 0.1);
        let corners = [(); 3].map(|()| edge + some(&mut cases, 1.0) * near);
        let sheet = still(&Touchable::hull(&corners, &[[0, 1, 2]], 0.0));
        let deep = corners.map(|at| -into_box(at, half));
        let deep = deep.into_iter().fold(0.0, f32::max);
        let want = touch(&cube, &sheet, 0.0, Level::Exact).map_or(0.0, |met| met.skin.gap);
        for level in LEVELS {
            let name = format!("{case}, {level:?}, {deep}, {want}");
            for pair in [[&cube, &sheet], [&sheet, &cube]] {
                let gap = touch(pair[0], pair[1], FAR, level).unwrap().skin.gap;
                assert!(deep < 1e-6 || gap < 0.0, "{name}: {gap}");
                assert!(
                    -gap.min(0.0) >= deep - allowed(level, deep),
                    "{name}: {gap}"
                );
                assert!(
                    gap < 0.0 || -want <= allowed(level, 0.0) / 3.0 + 1e-6,
                    "{name}: {gap}"
                );
                assert!(gap > -4e-5 || want < 0.0, "{name}: {gap}");
            }
        }
        held += u16::from(deep > 1e-6);
        crossed += u16::from(deep <= 0.0 && want < -1e-5);
    }
    assert!(held > 500 && crossed > 20, "{held} {crossed}");
}
