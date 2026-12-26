use std::cell::RefCell;

use glam::{IVec3, Vec3};
use loom_procgen::{BlockHit, Blocks};

use crate::blocks::{BLOCKS, scattered};

struct Line {
    from: [f64; 3],
    ahead: [f64; 3],
    width: f64,
}

impl Line {
    fn new(blocks: Blocks, from: Vec3, towards: Vec3) -> Self {
        let ahead = towards.to_array().map(f64::from);
        let length = ahead.iter().map(|v| v * v).sum::<f64>().sqrt();
        Self {
            from: from.to_array().map(f64::from),
            ahead: ahead.map(|v| v / length),
            width: f64::from(blocks.size),
        }
    }

    fn block(&self, far: f64) -> [f64; 3] {
        [0, 1, 2].map(|i| ((self.from[i] + self.ahead[i] * far) / self.width).floor())
    }

    fn walk(&self, near: f64, far: f64, seen: &mut Vec<(f64, [f64; 3])>) {
        let (a, b) = (self.block(near), self.block(far));
        let crossed: f64 = [0, 1, 2].iter().map(|&i| (a[i] - b[i]).abs()).sum();
        if crossed == 0.0 {
            return;
        }
        if far - near < 1e-9 {
            if seen.last().is_some_and(|last| far - last.0 < 1e-8) {
                seen.pop();
            }
            seen.push((far, b));
            return;
        }
        let middle = f64::midpoint(near, far);
        self.walk(near, middle, seen);
        self.walk(middle, far, seen);
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "the values are whole and small"
)]
fn number(at: [f64; 3]) -> IVec3 {
    IVec3::from(at.map(|v| v as i32))
}

fn stepped(
    line: &Line,
    reach: f64,
    solid: impl Fn(IVec3) -> bool,
) -> Option<(f64, IVec3, Vec<IVec3>)> {
    let mut seen = vec![(0.0, line.block(0.0))];
    line.walk(0.0, reach, &mut seen);
    let met = seen.iter().position(|&(_, at)| solid(number(at)))?;
    let (far, at) = seen[met];
    let back = number(seen[met.saturating_sub(1)].1) - number(at);
    let ways = [IVec3::X, IVec3::Y, IVec3::Z].map(|axis| axis * back);
    let ways = ways.into_iter().filter(|way| *way != IVec3::ZERO);
    Some((far, number(at), ways.collect()))
}

fn agrees(blocks: Blocks, from: Vec3, towards: Vec3, solid: impl Fn(IVec3) -> bool) -> bool {
    let hit = blocks.hit(from, towards, 6.0, &solid);
    let small = stepped(&Line::new(blocks, from, towards), 6.0, &solid);
    let Some((far, block, ways)) = small else {
        assert_eq!(hit, None, "from {from} towards {towards}");
        return false;
    };
    let open = ways.iter().find(|way| !solid(block + **way));
    let face = open.or(ways.first()).copied().unwrap_or(IVec3::ZERO);
    let hit = hit.unwrap();
    assert_eq!(
        (hit.block, hit.face),
        (block, face),
        "from {from} towards {towards}"
    );
    assert!((f64::from(hit.at.distance(from)) - far).abs() < 1e-5);
    true
}

#[test]
fn a_ray_finds_the_block_and_face_small_steps_find() {
    let mut met = 0;
    for (size, turn) in [0.5, 1.0, 0.3]
        .into_iter()
        .flat_map(|size| (0..400_u16).map(move |turn| (size, turn)))
    {
        let blocks = Blocks { size, ..BLOCKS };
        let turn = f32::from(turn);
        let from = Vec3::new(turn.sin() * 3.0, turn.cos() * 2.0, (turn * 0.7).sin() * 3.0) + 0.013;
        let way = Vec3::new(
            (turn * 1.3).cos(),
            (turn * 0.9).sin(),
            (turn * 2.1).sin() + 0.01,
        );
        met += u32::from(agrees(blocks, from, way, scattered(9, 12)));
    }
    assert!(met > 600, "only {met} rays met a block");
}

#[test]
fn a_ray_through_edges_and_corners_finds_what_small_steps_find() {
    let mut met = 0;
    let ways = (0..125).map(|i| IVec3::new(i % 5, i / 5 % 5, i / 25) - 2);
    for way in ways.filter(|way| *way != IVec3::ZERO) {
        for seed in 0..12 {
            let away = |at: IVec3| at != IVec3::ZERO && scattered(seed, 30)(at);
            for from in [Vec3::splat(0.5), Vec3::new(0.25, 0.5, 0.75)] {
                met += u32::from(agrees(BLOCKS, from, way.as_vec3(), away));
            }
        }
    }
    assert!(met > 1000, "only {met} rays met a block");
}

#[test]
fn a_ray_passes_a_block_it_only_touches() {
    let [near, far] = [IVec3::X, IVec3::new(2, 2, 0)];
    let solid = |at: IVec3| at == near || at == far;
    let hit = BLOCKS.hit(Vec3::splat(0.5), Vec3::new(1.0, 1.0, 0.0), 9.0, solid);
    let there = BlockHit {
        block: far,
        face: IVec3::NEG_X,
        at: Vec3::new(2.0, 2.0, 0.5),
    };
    assert_eq!(hit, Some(there));
}

#[test]
fn a_ray_through_an_edge_names_the_open_face() {
    let corner = IVec3::new(1, 1, 0);
    let from = Vec3::splat(0.5);
    let face = |beside: &[IVec3]| {
        let solid = |at: IVec3| at == corner || beside.contains(&at);
        let hit = BLOCKS.hit(from, corner.as_vec3(), 9.0, solid).unwrap();
        assert_eq!(hit.block, corner);
        hit.face
    };
    assert_eq!(face(&[]), IVec3::NEG_X);
    assert_eq!(face(&[IVec3::X]), IVec3::NEG_X);
    assert_eq!(face(&[IVec3::Y]), IVec3::NEG_Y);
    assert_eq!(face(&[IVec3::X, IVec3::Y]), IVec3::NEG_X);
}

#[test]
fn a_ray_far_out_or_with_a_long_reach_still_hits() {
    let hit = |x: f32, way: IVec3, reach: f32, block: i32| {
        let from = Vec3::new(x, 0.5, 0.5);
        let hit = BLOCKS.hit(from, way.as_vec3(), reach, |at| {
            at == IVec3::new(block, 0, 0)
        });
        hit.map(|hit| (hit.block.x, hit.face, hit.at.x))
    };
    let (east, west) = (IVec3::X, IVec3::NEG_X);
    assert_eq!(
        hit(70_000.5, east, 1.0, 70_001),
        Some((70_001, west, 70_001.0))
    );
    assert_eq!(
        hit(-70_000.5, west, 1.0, -70_002),
        Some((-70_002, east, -70_001.0))
    );
    assert_eq!(hit(70_000.5, east, 0.25, 70_001), None);
    assert_eq!(
        hit(0.5, east, 1e9, 100_000),
        Some((100_000, west, 100_000.0))
    );
}

#[test]
fn a_ray_ends_where_the_grid_ends() {
    let empty = |_| false;
    let edge = 2_147_483_520.0;
    let east = Vec3::new(edge, 0.5, 0.5);
    assert_eq!(BLOCKS.hit(east, Vec3::X, f32::MAX, empty), None);
    let west = Vec3::new(-edge, 0.5, 0.5);
    assert_eq!(BLOCKS.hit(west, Vec3::NEG_X, f32::MAX, empty), None);
    let last = |at: IVec3| at.x == i32::MAX;
    assert!(BLOCKS.hit(east, Vec3::X, 200.0, last).is_some());
    let end = Vec3::new(2_147_483_648.0, 0.5, 0.5);
    for way in [Vec3::X, Vec3::NEG_X] {
        assert_eq!(BLOCKS.hit(end, way, 1.0, |_| true), None, "past the end");
    }
    let start = Vec3::new(-2_147_483_648.0, 0.5, 0.5);
    let first = BLOCKS.hit(start, Vec3::X, 1.0, |_| true).unwrap();
    assert_eq!((first.block.x, first.face), (i32::MIN, IVec3::ZERO));
    for past in [Vec3::X * 3e9, Vec3::Y * -3e9, Vec3::Z * f32::MAX] {
        assert_eq!(BLOCKS.hit(past, Vec3::X, 1.0, |_| true), None);
    }
}

#[test]
fn a_ray_with_nowhere_to_go_ends() {
    let full = |_| true;
    assert_eq!(BLOCKS.hit(Vec3::ZERO, Vec3::ZERO, 5.0, full), None);
    assert_eq!(BLOCKS.hit(Vec3::NAN, Vec3::X, 5.0, full), None);
    assert_eq!(BLOCKS.hit(Vec3::ZERO, Vec3::X, f32::NAN, full), None);
    assert_eq!(BLOCKS.hit(Vec3::ZERO, Vec3::X, f32::INFINITY, full), None);
    let inside = BLOCKS.hit(Vec3::splat(0.5), Vec3::Y, 0.0, full).unwrap();
    assert_eq!((inside.block, inside.face), (IVec3::ZERO, IVec3::ZERO));
}

#[test]
fn a_ray_far_out_enters_a_block_it_only_clips() {
    let clipped = IVec3::new(1_000_000_000, 1, 0);
    let from = Vec3::new(1e9, 0.5, 0.5);
    let hit = BLOCKS.hit(from, Vec3::new(1.0, 0.50025, 0.0), 2.0, |at| at == clipped);
    let hit = hit.unwrap();
    assert_eq!((hit.block, hit.face), (clipped, IVec3::NEG_Y));
}

fn walked_in_quarters(from: [i64; 3], ahead: [i64; 3], width: i64) -> Vec<(IVec3, IVec3)> {
    let mut block = from.map(|v| v.div_euclid(width));
    let mut seen = Vec::new();
    for _ in 0..24 {
        let far = [0, 1, 2].map(|i| {
            let wall = (block[i] + i64::from(ahead[i] > 0)) * width;
            (
                i128::from((wall - from[i]).abs()),
                i128::from(ahead[i].abs()),
            )
        });
        let sooner = |a: (i128, i128), b: (i128, i128)| a.0 * b.1 < b.0 * a.1;
        let first =
            |i: usize| ahead[i] != 0 && !(0..3).any(|j| ahead[j] != 0 && sooner(far[j], far[i]));
        let on = [0, 1, 2].map(|i| if first(i) { ahead[i].signum() } else { 0 });
        for i in 0..3 {
            block[i] += on[i];
        }
        let whole = |at: [i64; 3]| IVec3::from(at.map(|v| i32::try_from(v).unwrap()));
        seen.push((whole(block), whole(on.map(|v| -v))));
    }
    seen
}

#[test]
fn a_ray_enters_the_blocks_that_whole_numbers_say() {
    let mut state = 1_u32;
    let mut next = |most: i64| {
        state = state.wrapping_mul(0x9E37_79B1).rotate_left(11) ^ 0x5bd1;
        i64::from(state >> 4) % most
    };
    for turn in 0..3000 {
        let far = [0, 70_000, 1 << 24, 1_000_000_000][turn % 4];
        let from = [far * 4, next(64), next(64) - 32];
        let ahead = [0; 3].map(|_| (next(9) - 4) * 4096 + next(5) - 2);
        if ahead == [0; 3] {
            continue;
        }
        let width = [4_u8, 3, 2][turn % 3];
        let whole = |at: [i64; 3]| IVec3::from(at.map(|v| i32::try_from(v).unwrap())).as_vec3();
        let start =
            whole(from.map(|v| v.div_euclid(4))) + whole(from.map(|v| v.rem_euclid(4))) / 4.0;
        let towards = whole(ahead);
        let blocks = Blocks {
            size: f32::from(width) / 4.0,
            ..BLOCKS
        };
        let seen = walked_in_quarters(from, ahead, i64::from(width));
        for (step, &(block, back)) in seen.iter().enumerate().step_by(5) {
            let hit = blocks.hit(start, towards, 1e6, |at| at == block);
            let hit =
                hit.unwrap_or_else(|| panic!("missed {block}, step {step}, {from:?} {ahead:?}"));
            let first = [IVec3::X, IVec3::Y, IVec3::Z].map(|axis| axis * back);
            let first = first.into_iter().find(|way| *way != IVec3::ZERO);
            assert_eq!((hit.block, Some(hit.face)), (block, first));
        }
    }
}

#[test]
fn a_ray_reaches_a_wall_that_lies_exactly_at_its_end() {
    let triples = [
        (3, 4, 5),
        (5, 12, 13),
        (8, 15, 17),
        (7, 24, 25),
        (44, 117, 125),
        (88, 105, 137),
    ];
    for (a, b, c) in
        triples.map(|(a, b, c): (u8, u8, u8)| (f32::from(a), f32::from(b), f32::from(c)))
    {
        for part in [32.0, 64.0, 128.0, 512.0] {
            for (x, y) in [(a, b), (b, a), (-a, b), (a, -b)] {
                let from = Vec3::new(-x / part, -y / part + 0.5, 0.5);
                let reach = c / part;
                let past = if x > 0.0 { 0 } else { -1 };
                let ends = |reach| {
                    let hit = BLOCKS.hit(from, Vec3::new(x, y, 0.0), reach, |at| at.x == past);
                    hit.map(|hit| (hit.block, hit.at))
                };
                let there = Some((IVec3::new(past, 0, 0), Vec3::new(0.0, 0.5, 0.5)));
                assert_eq!(ends(reach), there, "from {from}");
                assert_eq!(ends(reach.next_down()), None, "from {from}");
            }
        }
    }
    let from = Vec3::new(0.625, 0.5, 0.5);
    let last = IVec3::new(2, 4, 0);
    let hit = BLOCKS.hit(from, Vec3::new(44.0, 117.0, 0.0), 3.906_25, |at| at == last);
    assert_eq!(hit.map(|hit| hit.block), Some(last));
}

#[test]
fn a_ray_ends_short_of_a_wall_the_least_bit_past_its_reach() {
    let hit = |x: f32| BLOCKS.hit(Vec3::new(x, 0.5, 0.5), Vec3::X, 1.0, |at| at == IVec3::X);
    assert_eq!(hit(-1e-15), None);
    assert_eq!(hit(0.0).map(|hit| hit.block), Some(IVec3::X));
    assert_eq!(hit(1e-15).map(|hit| hit.block), Some(IVec3::X));

    let ways = [(1_u8, 0_u8, 1_u8), (3, 4, 5), (5, 12, 13), (44, 117, 125)];
    for (across, up, reach) in ways.map(|(a, b, c)| (f32::from(a), f32::from(b), f32::from(c))) {
        let blocks = Blocks {
            size: across,
            ..BLOCKS
        };
        for (side, block) in [(1.0, 1), (-1.0, -2)] {
            for scale in [1.0, 2.0_f32.powi(-60), 2.0_f32.powi(60)] {
                let way = Vec3::new(across * side, 0.0, up) * scale;
                let ends = |ahead: f32, reach: f32| {
                    let from = Vec3::new(ahead * side, 0.5, 0.5);
                    blocks.hit(from, way, reach, |at| at.x == block).is_some()
                };
                assert!(ends(0.0, reach), "{way}: a wall at the reach counts");
                assert!(!ends(0.0, reach.next_down()), "{way}");
                for bit in [f32::from_bits(1), 1e-30, 1e-15] {
                    assert!(ends(bit, reach), "{way} {bit}: just within");
                    assert!(!ends(-bit, reach), "{way} {bit}: just past");
                    assert!(ends(-bit, reach.next_up()), "{way} {bit}");
                    assert!(!ends(bit, reach.next_down()), "{way} {bit}");
                }
            }
        }
    }
}

#[test]
fn a_ray_asks_about_each_block_once() {
    let asked = |way: Vec3, last: IVec3| {
        let asked = RefCell::new(Vec::new());
        let hit = BLOCKS.hit(Vec3::splat(0.5), way, 9.0, |at| {
            asked.borrow_mut().push(at);
            at == last
        });
        assert_eq!(hit.map(|hit| hit.block), Some(last));
        asked.into_inner()
    };
    assert_eq!(asked(Vec3::X, IVec3::X), [IVec3::ZERO, IVec3::X]);
    for way in (0..27).map(|i| IVec3::new(i % 3, i / 3 % 3, i / 9) - 1) {
        if way != IVec3::ZERO {
            let all = asked(way.as_vec3(), way * 3);
            let twice = all.iter().enumerate().any(|(i, at)| all[..i].contains(at));
            assert!(!twice, "{all:?}");
        }
    }
}

#[test]
fn a_place_just_short_of_a_wall_is_in_the_block_before_it() {
    let size = 1.0_f32.next_down();
    let (from, wall) = (2_130_706_304.0_f32, 2_130_706_431);
    let rounded = f64::from(from) / f64::from(size);
    assert!(
        rounded >= f64::from(wall),
        "the division alone finds the wall"
    );
    let blocks = Blocks { size, ..BLOCKS };
    let before = IVec3::splat(wall - 1);
    assert_eq!(blocks.block_at(Vec3::splat(from)), before);
    let hit = blocks.hit(Vec3::splat(from), Vec3::X, 0.0, |_| true);
    assert_eq!(hit.map(|hit| hit.block), Some(before));
}

#[test]
fn a_ray_enters_on_the_wall_it_came_through() {
    let first = |at| at == IVec3::ZERO;
    let from = Vec3::new(-0.5, 0.5, 0.5);
    let hit = BLOCKS.hit(from, Vec3::X * 49.0, 9.0, first).unwrap();
    assert_eq!(hit.at, Vec3::new(0.0, 0.5, 0.5));
    assert_eq!(BLOCKS.block_at(hit.at), hit.block);
}

#[test]
fn a_ray_keeps_how_far_it_lies_from_a_wall_however_far_it_came() {
    let turns = [
        |v: Vec3| v,
        |v: Vec3| Vec3::new(v.z, v.x, v.y),
        |v: Vec3| Vec3::new(v.y, v.z, v.x),
        |v: Vec3| Vec3::new(v.y, v.x, v.z),
    ];
    for size in [1.0, 0.3, 3.1, 1e20] {
        let blocks = Blocks { size, ..BLOCKS };
        for part in [0.25, 3e-3, 1e-7, 1e-20, 1e-30] {
            let off = size * part;
            for (slower, scale) in [1.0, 2.0, 4.0]
                .into_iter()
                .flat_map(|slower| [1.0, 0.7, 1e-20, 1e15].map(|scale| (slower, scale)))
            {
                let from = Vec3::new(off, size / slower, 0.5 * size);
                let way = Vec3::new(slower, -1.0, 0.0) * scale;
                let there = Vec3::new(size, off / slower, 0.5 * size);
                for (turn, side) in turns
                    .into_iter()
                    .flat_map(|turn| [(turn, 1.0), (turn, -1.0)])
                {
                    let past = blocks.block_at(turn(Vec3::new(1.5 * side, 0.5, 0.5)) * size);
                    let mirror = Vec3::new(side, 1.0, 1.0);
                    let [from, way, there] = [from, way, there].map(|v| turn(v * mirror));
                    let hit = blocks.hit(from, way, 2.0 * size, |at| at == past);
                    assert_eq!(hit.map(|hit| hit.at), Some(there), "{from} {way} {size}");
                }
            }
        }
    }
}

#[test]
fn a_place_a_ray_enters_lies_in_the_block_it_hit() {
    let mut state = 7_u32;
    let mut next = |most: u16| {
        state = state.wrapping_mul(0x9E37_79B1).rotate_left(11) ^ 0x5bd1;
        f32::from(u16::try_from(state >> 16).unwrap() % most)
    };
    let mut met = 0;
    for turn in 0..6000_u16 {
        let size = [1.0, 0.3, 0.7, 0.75, 3.1][usize::from(turn % 5)];
        let blocks = Blocks { size, ..BLOCKS };
        let far = [0.0, 1000.0, -40_000.0][usize::from(turn % 3)];
        let from = Vec3::new(next(97) / 32.0 + far, next(97) / 32.0, next(89) / 11.0);
        let way = Vec3::new(next(99) - 49.0, next(99) - 49.0, next(7) - 3.0);
        let start = blocks.block_at(from);
        let solid = |at: IVec3| at != start && scattered(3, 20)(at);
        let Some(hit) = blocks.hit(from, way, 12.0, solid) else {
            continue;
        };
        met += 1;
        let found = blocks.block_at(hit.at).to_array();
        for axis in 0..3 {
            let (block, wall) = (hit.block[axis], hit.face[axis]);
            let width = f64::from(size);
            let at = f64::from(hit.at[axis]);
            let past = found[axis] - block;
            let top = at >= (f64::from(block) + 1.0) * width;
            assert!(
                past == 0 || (past == 1 && top && way[axis] < 0.0),
                "{from} {way} {size}: {hit:?} is in {found:?}"
            );
            let near = f64::from(block + i32::from(wall > 0)) * width;
            let step = f64::from(hit.at[axis].abs().next_up() - hit.at[axis].abs());
            assert!(
                wall == 0 || (at - near).abs() <= step,
                "{hit:?} is off its wall"
            );
        }
    }
    assert!(met > 3000, "only {met} rays met a block");
}
