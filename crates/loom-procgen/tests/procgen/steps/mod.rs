use glam::{DVec2, DVec3, Vec2, Vec3};
use loom_core::{Around, Body, Footing, Gait, Wish};
use loom_procgen::Steps;

use crate::cases::Cases;
use crate::plain::eased;

mod banks;
mod edges;

const GROUND: Steps = Steps {
    tile: 1.0,
    soft: 0.16,
};

fn hill([x, z]: [i32; 2]) -> f32 {
    match (x, z) {
        (3, _) => 0.5,
        (4, 0..=2) => 1.0,
        (_, -2) => -0.5,
        _ => 0.0,
    }
}

fn go(body: &mut Body, ground: &dyn Fn(Vec2) -> f32, velocity: Vec2, ticks: u8) {
    let jump = false;
    let pace = (&Gait::default(), 1.0 / 60.0);
    walk(body, ground, Wish { velocity, jump }, pace, ticks);
}

fn walk(
    body: &mut Body,
    ground: &dyn Fn(Vec2) -> f32,
    wish: Wish,
    (gait, dt): (&Gait, f32),
    ticks: u8,
) {
    let around = Around {
        ground,
        water: &|_| None,
        solids: &[],
    };
    for _ in 0..ticks {
        body.step(wish, gait, &around, dt);
    }
}

const fn grey(_: Vec3, _: Vec3) -> [u8; 4] {
    [128, 128, 128, 255]
}

struct Plain {
    tile: f64,
    soft: f64,
    seed: f64,
}

impl Plain {
    fn level(&self, x: f64, z: f64) -> f64 {
        (x * 7.0 + z * 13.0 + x * z * self.seed).rem_euclid(9.0) / 4.0
    }

    fn nearby(&self, along: f64) -> [(f64, f64); 2] {
        let whole = (along / self.tile).floor();
        let part = along / self.tile - whole;
        let (side, inside) = if part < 0.5 {
            (-1.0, part)
        } else {
            (1.0, 1.0 - part)
        };
        let other = eased(((self.soft - inside) / (2.0 * self.soft)).max(0.0));
        [(whole, 1.0 - other), (whole + side, other)]
    }

    fn height(&self, at: DVec2) -> f64 {
        let near = self.nearby(at.y);
        let row = |(x, share): (f64, f64)| {
            share
                * near
                    .iter()
                    .map(|(z, by)| by * self.level(x, *z))
                    .sum::<f64>()
        };
        self.nearby(at.x).map(row).iter().sum()
    }

    fn normal(&self, at: DVec2) -> DVec3 {
        let by = self.tile * self.soft / 4.0;
        let fall = |way: DVec2| self.height(at - way * by) - self.height(at + way * by);
        DVec3::new(fall(DVec2::X), 2.0 * by, fall(DVec2::Y)).normalize()
    }

    fn lines(&self, low: i32, count: i32) -> Vec<f64> {
        let into = [0.0, 0.33, 0.67, 1.0].map(|share| share * self.soft);
        let tile = |i| {
            into.into_iter()
                .chain([0.5])
                .flat_map(move |by| [f64::from(i) + by, f64::from(i + 1) - by])
        };
        let mut all: Vec<f64> = (low..low + count).flat_map(tile).collect();
        all.sort_by(f64::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        all
    }
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "a level is a small quarter"
)]
fn a_ground_of_steps_is_its_tiles_mixed_across_each_soft_edge() {
    let mut cases = Cases::new(201);
    for _ in 0..200 {
        let (tile, soft) = (
            cases.pick(&[0.5, 1.0, 2.5]),
            cases.pick(&[-1.0, 0.1, 0.16, 0.5, 3.0]),
        );
        let (steps, seed) = (Steps { tile, soft }, cases.below(5).into());
        let plain = Plain {
            tile: tile.into(),
            soft: f64::from(soft).clamp(0.02, 0.5),
            seed,
        };
        let level = |[x, z]: [i32; 2]| plain.level(x.into(), z.into()) as f32;
        let low = [0, 0].map(|_| i32::from(cases.below(9)) - 4);
        let mesh = steps.mesh(low, [2, 3], level, grey);
        let (across, along) = (plain.lines(low[0], 2), plain.lines(low[1], 3));
        assert_eq!(mesh.at.len(), across.len() * along.len());
        for (i, at) in mesh.at.iter().enumerate() {
            let want = DVec2::new(across[i % across.len()], along[i / across.len()]);
            let (over, uv) = (Vec2::new(at.x, at.z), mesh.uv[i].as_dvec2());
            assert!(uv.distance(want) < 1e-4, "{uv} not {want}");
            let place = over.as_dvec2();
            assert!(
                place.distance(want * plain.tile) < 1e-4,
                "{place} not {want}"
            );
            let off = f64::from(at.y) - plain.height(place);
            let lean = mesh.normal[i].as_dvec3() - plain.normal(place);
            assert!(
                off.abs() < 1e-3 && lean.length() < 5e-3,
                "{off} {lean} {steps:?} {want}"
            );
            let own = steps.tile_at(over);
            assert_eq!(
                DVec2::from(own.map(f64::from)),
                (place / plain.tile).floor()
            );
            let middle = DVec2::from(own.map(|i| (f64::from(i) + 0.5) * plain.tile));
            assert!(steps.centre(own).as_dvec2().distance(middle) < 1e-5);
        }
    }
}

#[test]
fn two_pieces_share_their_edge_and_every_triangle_faces_up() {
    let left = GROUND.mesh([0, -3], [4, 6], hill, grey);
    let right = GROUND.mesh([4, -3], [4, 6], hill, grey);
    let edge = |at: &[Vec3], normal: &[Vec3]| -> Vec<[u32; 6]> {
        let pairs = at
            .iter()
            .zip(normal)
            .filter(|(p, _)| p.x.to_bits() == 4.0_f32.to_bits());
        let bits = pairs.map(|(p, n)| [p.x, p.y, p.z, n.x, n.y, n.z].map(f32::to_bits));
        bits.collect()
    };
    let shared = edge(&left.at, &left.normal);
    assert!(shared.len() > 6 && shared == edge(&right.at, &right.normal));
    let place = |i: u32| usize::try_from(i).map(|i| left.at[i]);
    for corners in left.index.as_chunks::<3>().0 {
        let [Ok(a), Ok(b), Ok(c)] = corners.map(place) else {
            panic!("an index past usize");
        };
        assert!((b - a).cross(c - a).y > 0.0);
    }
    assert_eq!(left, GROUND.mesh([0, -3], [4, 6], hill, grey));
}

#[test]
fn a_body_climbs_one_step_with_a_jump_and_never_by_walking() {
    let ground = |at: Vec2| GROUND.height(hill, at);
    let velocity = Vec2::X * 3.0;
    let go = |jump: bool| {
        let mut body = Body::new(Vec3::new(1.5, 0.0, 4.5));
        for (jump, ticks) in [(false, 10), (jump, 1), (false, 79)] {
            let pace = (&Gait::default(), 1.0 / 60.0);
            walk(&mut body, &ground, Wish { velocity, jump }, pace, ticks);
        }
        body
    };
    assert!(go(false).at.x < 3.0, "{:?}", go(false));
    assert!(go(true).at.x > 3.0, "{:?}", go(true));
    assert_eq!(go(true).footing, Footing::Ground);
}

#[test]
fn broken_sizes_still_make_ground() {
    let sizes = [f32::NAN, 0.0, -1.0, f32::INFINITY];
    for (tile, soft) in sizes.into_iter().flat_map(|t| sizes.map(|s| (t, s))) {
        let steps = Steps { tile, soft };
        let mesh = steps.mesh([0, 0], [3, 3], hill, grey);
        assert!(mesh.at.iter().chain(&mesh.normal).all(|v| v.is_finite()));
        assert_ne!(mesh.index.len(), 0);
    }
    assert_eq!(GROUND.mesh([0, 0], [0, 4], hill, grey).index.len(), 0);
}
