use super::things::{ball, moved, still};
use super::{exact, sound};
use crate::touch::{Gap, Level, Posed, Touchable, touch};
use glam::{Vec2, Vec3};

const LEVELS: [Level; 4] = [
    Level::Exact,
    Level::Within(1e-6),
    Level::LIVE,
    Level::Within(0.05),
];

fn met(one: &Posed, other: &Posed, reach: f32, level: Level) -> Option<Gap> {
    touch(one, other, reach, level).map(|met| met.skin)
}

fn dots(at: &[Vec3]) -> Posed {
    let own: Vec<[u32; 3]> = (0..).map(|i| [i; 3]).take(at.len()).collect();
    still(&Touchable::hull(at, &own, 0.0))
}

fn flat(corners: [Vec3; 3]) -> Posed {
    still(&Touchable::hull(&corners, &[[0, 1, 2]], 0.0))
}

fn wide(high: f32) -> Posed {
    let edge = Vec2::splat(4e5);
    still(&Touchable::heights(|_| Some(high), -edge, edge, 9e5))
}

#[test]
fn a_shallow_part_is_inside_in_any_reach() {
    let ground = Touchable::heights(|_| Some(0.0), Vec2::splat(-1.0), Vec2::splat(1.0), 0.5);
    let ground = still(&ground);
    for (over, under) in [(1e-4, 1e-3), (1e-5, 2e-5), (1e-6, 1e-6), (1e-3, 1e-5)] {
        for aside in [0.0, 0.3] {
            let at = [Vec3::Y * over, Vec3::new(aside, -under, 0.0)];
            for at in [at, [at[1], at[0]]] {
                let thing = dots(&at);
                for level in LEVELS {
                    for reach in [0.0, 1e-5, 0.01, 1.0, f32::INFINITY] {
                        let gap = met(&thing, &ground, reach, level).unwrap();
                        let name = format!("{at:?}, {level:?}, {reach}");
                        assert!((gap.gap + under).abs() < 1e-7, "{name}: {gap:?}");
                        assert!(gap.way.y < -0.999, "{name}: {gap:?}");
                        let back = met(&ground, &thing, reach, level).unwrap();
                        assert!((back.gap + under).abs() < 1e-7, "{name}: {back:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn two_balls_far_out_are_as_far_apart_as_near_the_middle() {
    let bead = ball(0.01);
    for far in [0.0, 1e3, 9e5] {
        for out in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, 1.0, 0.0)] {
            for way in [Vec3::X, Vec3::Y, Vec3::Z] {
                let at = out * far;
                let pair = [moved(&bead, at), moved(&bead, at + way * 0.375)];
                let want = 0.355;
                for level in LEVELS {
                    let name = format!("{at}, {way}, {level:?}");
                    let near = met(&pair[0], &pair[1], 0.0, level);
                    assert_eq!(near, None, "{name}");
                    let gap = met(&pair[0], &pair[1], 1.0, level).unwrap();
                    assert!((gap.gap - want).abs() < 1e-6, "{name}: {gap:?}");
                    assert!(gap.way.distance(way) < 1e-6, "{name}: {gap:?}");
                }
            }
        }
    }
    let pair = [0.0, 0.4].map(|z| moved(&bead, Vec3::new(9e5, 0.0, z)));
    assert_eq!(met(&pair[0], &pair[1], 0.0, Level::Exact), None);
    let gap = exact(&pair[0], &pair[1]);
    assert!((gap.gap - 0.38).abs() < 1e-6, "{gap:?}");
    sound(&gap, [&pair[0], &pair[1]], "two balls far out");
}

#[test]
fn a_thing_wholly_under_wide_ground_is_found_however_long_it_is() {
    for long in [1.0, 1e3, 1e5] {
        for deep in [0.01, 1e-4] {
            let ends = [Vec3::Y * -deep, Vec3::new(long, -deep, 0.0)];
            let line = still(&Touchable::hull(&ends, &[[0, 1, 1]], 0.0));
            for level in LEVELS {
                for reach in [0.0, 1.0] {
                    let name = format!("{long}, {deep}, {level:?}, {reach}");
                    let gap = met(&line, &wide(0.0), reach, level).expect(&name);
                    assert!((gap.gap + deep).abs() < 1e-7, "{name}: {gap:?}");
                }
            }
        }
    }
}

#[test]
fn a_sliver_is_met_whichever_corner_comes_first() {
    for thin in [1e-5, 1e-8] {
        let corners = [
            Vec3::X * -1000.0,
            Vec3::X * 1000.0,
            Vec3::new(1000.0, 0.0, thin),
        ];
        let at = Vec3::new(500.0, 0.0, thin * 0.4);
        let pin = Touchable::hull(&[at - Vec3::Y, at + Vec3::Y], &[[0, 1, 1]], 0.0);
        let bead = moved(&ball(0.0), at + Vec3::Y * 0.5);
        for order in [
            [0, 1, 2],
            [1, 2, 0],
            [2, 0, 1],
            [0, 2, 1],
            [2, 1, 0],
            [1, 0, 2],
        ] {
            let sliver = flat(order.map(|i: usize| corners[i]));
            for level in LEVELS {
                let gap = met(&sliver, &still(&pin), 0.0, level).unwrap();
                assert!(gap.gap.abs() < 1e-12, "{thin}, {order:?}: {gap:?}");
            }
            let gap = exact(&sliver, &bead);
            assert!((gap.gap - 0.5).abs() < 1e-7, "{thin}, {order:?}: {gap:?}");
            assert!((gap.at[0].z - at.z).abs() < thin * 1e-3, "{gap:?}");
        }
    }
}

#[test]
fn a_spot_of_a_wide_triangle_comes_back_where_it_was() {
    let ground = flat([
        Vec3::new(-5e5, 0.0, -5e5),
        Vec3::new(5e5, 0.0, -5e5),
        Vec3::new(0.0, 0.0, 5e5),
    ]);
    for x in [0.01, 0.37, -12.34, 1234.5] {
        let bead = moved(&ball(0.1), Vec3::new(x, 0.5, 0.02));
        for level in LEVELS {
            let gap = met(&ground, &bead, 1.0, level).unwrap();
            let back = ground.at(gap.spots[0]).unwrap().at;
            let off = back.distance(Vec3::new(x, 0.0, 0.02));
            assert!(off < 1e-6 * x.abs().max(1.0), "{x}: {back}");
        }
        let spot = ground.nearest(Vec3::new(x, 1.0, 0.02)).unwrap();
        assert!((ground.at(spot).unwrap().at.x - x).abs() < 1e-6 * x.abs().max(1.0));
    }
}
