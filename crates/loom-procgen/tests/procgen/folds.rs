use std::cell::RefCell;

use glam::{IVec3, Vec3};
use loom_procgen::{Blocks, Spot};

use crate::blocks::{BLOCKS, mixed, scattered};

type Point = [f64; 3];

struct Triangle {
    at: [Point; 3],
    normal: Point,
    looks: [Point; 3],
    face: Point,
    low: Point,
    high: Point,
}

fn less(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn wide(at: Vec3) -> Point {
    at.to_array().map(f64::from)
}

impl Triangle {
    fn new(at: [Point; 3], looks: [Point; 3], face: Point) -> Self {
        let normal = cross(less(at[1], at[0]), less(at[2], at[0]));
        let length = dot(normal, normal).sqrt();
        let [low, high] = [f64::min, f64::max]
            .map(|most| [0, 1, 2].map(|i| most(most(at[0][i], at[1][i]), at[2][i])));
        Self {
            at,
            normal: normal.map(|v| v / length),
            looks,
            face,
            low,
            high,
        }
    }

    fn sides(&self) -> [(Point, Point); 3] {
        let [a, b, c] = self.at;
        [(a, b), (b, c), (c, a)]
    }

    fn pierced(&self, (from, to): (Point, Point)) -> bool {
        const NEAR: f64 = 1e-5;
        let height = |at| dot(self.normal, less(at, self.at[0]));
        let (start, end) = (height(from), height(to));
        if start * end >= 0.0 || start.abs().min(end.abs()) < NEAR {
            return false;
        }
        let part = start / (start - end);
        let at = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * part);
        self.sides().into_iter().all(|(a, b)| {
            let side = less(b, a);
            dot(cross(self.normal, side), less(at, a)) > NEAR * dot(side, side).sqrt()
        })
    }

    fn cuts(&self, other: &Self) -> bool {
        (0..3).all(|i| self.low[i] <= other.high[i] && other.low[i] <= self.high[i])
            && (self.sides().into_iter().any(|side| other.pierced(side))
                || other.sides().into_iter().any(|side| self.pierced(side)))
    }
}

fn triangles(
    blocks: Blocks,
    low: IVec3,
    count: [u16; 3],
    solid: impl Fn(IVec3) -> bool,
) -> Vec<Triangle> {
    let faces = RefCell::new(Vec::new());
    let mesh = blocks.mesh(
        low,
        count,
        |at| solid(at - low),
        |spot: &Spot| {
            faces.borrow_mut().push(wide(spot.face.as_vec3()));
            [255; 4]
        },
    );
    let faces = faces.into_inner();
    let made = mesh.index.chunks(3).map(|corners| {
        let corners = [0, 1, 2].map(|i| usize::try_from(corners[i]).unwrap());
        let looks = corners.map(|i| wide(mesh.normal[i]));
        Triangle::new(corners.map(|i| wide(mesh.at[i])), looks, faces[corners[0]])
    });
    made.collect()
}

fn unfolded(mut mesh: Vec<Triangle>, what: &str) {
    let turned = |t: &&Triangle| !dot(t.normal, t.face).total_cmp(&0.1).is_gt();
    let turned = mesh.iter().filter(turned).count();
    assert_eq!(
        turned, 0,
        "{what}: triangles that look away from their face"
    );
    let inward = |t: &&Triangle| {
        let away = |look: &Point| !dot(t.normal, *look).total_cmp(&0.1).is_gt();
        t.looks.iter().any(away)
    };
    let inward = mesh.iter().filter(inward).count();
    assert_eq!(inward, 0, "{what}: triangles with a normal that looks away");
    mesh.sort_by(|a, b| a.low[0].total_cmp(&b.low[0]));
    let cuts = mesh.iter().enumerate().map(|(i, a)| {
        let after = mesh[i + 1..].iter();
        let beside = after.take_while(|b| b.low[0] <= a.high[0]);
        beside.filter(|b| a.cuts(b)).count()
    });
    assert_eq!(cuts.sum::<usize>(), 0, "{what}: triangles that cut");
}

fn every_shape() -> impl Iterator<Item = Blocks> {
    [0.02, 0.18, 0.5].into_iter().flat_map(|soft| {
        (1..=4).map(move |strips| Blocks {
            soft,
            strips,
            ..BLOCKS
        })
    })
}

fn every_kind(blocks: Blocks, low: IVec3) {
    let middle = (low + 2).to_array().map(f64::from);
    let width = f64::from(blocks.size);
    for kind in 0..256_u32 {
        let solid = |at: IVec3| {
            let at = at - 1;
            let held = at.cmpge(IVec3::ZERO).all() && at.cmple(IVec3::ONE).all();
            held && kind >> (at.x + 2 * at.y + 4 * at.z) & 1 == 1
        };
        let mut mesh = triangles(blocks, low, [4, 4, 4], solid);
        mesh.retain(|t| {
            let near = |i: usize| {
                t.low[i] < (middle[i] + 0.5) * width && t.high[i] > (middle[i] - 0.5) * width
            };
            (0..3).all(near)
        });
        unfolded(mesh, &format!("{blocks:?} at {low} kind {kind}"));
    }
}

#[test]
fn no_way_eight_blocks_can_meet_folds_the_surface() {
    for blocks in every_shape() {
        every_kind(blocks, IVec3::ZERO);
    }
}

fn far_out(low: IVec3) {
    for (size, blocks) in [1.0, 0.3, 0.75].into_iter().cycle().zip(every_shape()) {
        every_kind(Blocks { size, ..blocks }, low);
    }
}

#[test]
fn no_way_blocks_meet_folds_a_little_way_out() {
    far_out(IVec3::new(1022, -2046, 4096));
}

#[test]
fn no_way_blocks_meet_folds_where_the_strips_run_out() {
    far_out(IVec3::new(8190, 0, -16_386));
}

#[test]
fn no_way_blocks_meet_folds_far_out() {
    far_out(IVec3::splat(32_768));
}

#[test]
fn no_way_blocks_meet_folds_far_out_on_one_axis() {
    far_out(IVec3::new(0, 65_534, 0));
}

#[test]
fn no_way_blocks_meet_folds_where_a_place_is_barely_held() {
    far_out(IVec3::new(1 << 20, 0, -(1 << 23)));
}

fn every_kind_in_mixed_pieces(middle: IVec3) {
    for (soft, turn) in [0.02, 0.18, 0.5]
        .into_iter()
        .flat_map(|soft| (0..4).map(move |turn| (soft, turn)))
    {
        let blocks = Blocks { soft, ..BLOCKS };
        for kind in 0..256_u32 {
            let solid = |at: IVec3| {
                let at = at - middle + 1;
                let held = at.cmpge(IVec3::ZERO).all() && at.cmple(IVec3::ONE).all();
                held && kind >> (at.x + 2 * at.y + 4 * at.z) & 1 == 1
            };
            let pieces = mixed(blocks, middle - 2, 2, turn);
            let mesh = pieces
                .flat_map(|(blocks, low)| triangles(blocks, low, [2, 2, 2], |at| solid(at + low)));
            let what = format!("soft {soft} turn {turn} round {middle} kind {kind}");
            unfolded(mesh.collect(), &what);
        }
    }
}

#[test]
fn no_way_blocks_meet_folds_between_pieces_with_other_strips() {
    every_kind_in_mixed_pieces(IVec3::ZERO);
}

#[test]
fn no_way_blocks_meet_folds_between_such_pieces_a_little_way_out() {
    every_kind_in_mixed_pieces(IVec3::new(1024, -2044, 4098));
}

#[test]
fn no_way_blocks_meet_folds_between_such_pieces_where_the_strips_run_out() {
    every_kind_in_mixed_pieces(IVec3::new(8192, 0, -16_384));
}

#[test]
fn no_way_blocks_meet_folds_between_such_pieces_far_out() {
    every_kind_in_mixed_pieces(IVec3::new(32_768, 65_536, -32_768));
}

#[test]
fn a_lone_block_far_out_keeps_its_triangles_whole() {
    let blocks = Blocks {
        soft: 0.02,
        strips: 4,
        ..BLOCKS
    };
    let mesh = triangles(blocks, IVec3::splat(32_767), [3, 3, 3], |at| {
        at == IVec3::ONE
    });
    assert!(!mesh.is_empty());
    unfolded(mesh, "a lone block");
}

#[test]
fn three_blocks_that_touch_at_edges_look_outwards() {
    let held = [IVec3::ZERO, IVec3::new(1, 1, 0), IVec3::new(1, 0, 1)];
    let mesh = triangles(BLOCKS, IVec3::NEG_ONE, [4, 4, 4], |at| {
        held.contains(&(at - 1))
    });
    unfolded(mesh, "three blocks");
}

#[test]
fn heaps_of_blocks_do_not_fold() {
    for (seed, blocks) in (20..).zip(every_shape()) {
        for share in [25, 50, 75] {
            for low in [IVec3::ZERO, IVec3::new(-16_386, 40_000, 8190)] {
                let mesh = triangles(blocks, low, [5, 5, 5], scattered(seed, share));
                unfolded(
                    mesh,
                    &format!("{blocks:?} at {low} seed {seed} share {share}"),
                );
            }
        }
    }
}
