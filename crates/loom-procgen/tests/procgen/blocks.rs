use std::collections::BTreeMap;

use glam::{IVec3, Vec3};
use loom_procgen::{Blocks, MeshData, Spot};

pub const BLOCKS: Blocks = Blocks {
    size: 1.0,
    soft: 0.18,
    strips: 2,
};

pub fn white(_: &Spot) -> [u8; 4] {
    [255; 4]
}

pub fn scattered(seed: u32, share: u32) -> impl Fn(IVec3) -> bool {
    move |at| {
        let mix = |h: u32, v: i32| {
            (h ^ v.cast_unsigned())
                .wrapping_mul(0x9E37_79B1)
                .rotate_left(13)
        };
        let h = mix(mix(mix(seed, at.x), at.y), at.z);
        (h ^ (h >> 15)) % 100 < share
    }
}

fn within(low: IVec3, high: IVec3, solid: impl Fn(IVec3) -> bool) -> impl Fn(IVec3) -> bool {
    move |at| at.cmpge(low).all() && at.cmplt(high).all() && solid(at)
}

/// Eight cubes of blocks from `low` up, `wide` blocks each, with 1 to 4 strips in an order that `turn` picks.
pub fn mixed(
    blocks: Blocks,
    low: IVec3,
    wide: i32,
    turn: u8,
) -> impl Iterator<Item = (Blocks, IVec3)> {
    (0..8_u8).map(move |i| {
        let on = IVec3::from([i & 1, i >> 1 & 1, i >> 2].map(i32::from));
        let strips = (i * turn + (i >> 2) + turn) % 4 + 1;
        (Blocks { strips, ..blocks }, low + on * wide)
    })
}

fn key(at: Vec3) -> [u32; 3] {
    at.to_array().map(|v| (v + 0.0).to_bits())
}

fn edges(meshes: &[MeshData]) -> BTreeMap<([u32; 3], [u32; 3]), i32> {
    let mut edges = BTreeMap::new();
    for mesh in meshes {
        for corners in mesh.index.chunks(3) {
            let at: Vec<_> = corners
                .iter()
                .map(|&i| key(mesh.at[usize::try_from(i).unwrap()]))
                .collect();
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (a, b) = (at[a], at[b]);
                if a != b {
                    let (edge, way) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                    *edges.entry(edge).or_insert(0) += way;
                }
            }
        }
    }
    edges
}

fn no_slivers(mesh: &MeshData, what: &str) {
    for corners in mesh.index.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|i| {
            let at = mesh.at[usize::try_from(corners[i]).unwrap()];
            at.as_dvec3()
        });
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        let height = (b - a).cross(c - a).length() / longest;
        assert!(height > longest * 1e-3, "{what}: {a} {b} {c}");
    }
}

fn no_lines(mesh: &MeshData, what: &str) {
    for corners in mesh.index.chunks(3) {
        let [a, b, c] = [0, 1, 2].map(|i| mesh.at[usize::try_from(corners[i]).unwrap()].as_dvec3());
        let area = (b - a).cross(c - a).length();
        assert!(area > 0.0, "{what}: {a} {b} {c}");
    }
}

pub fn closed(meshes: &[MeshData]) {
    let open = edges(meshes).values().filter(|&&sum| sum != 0).count();
    assert_eq!(open, 0, "{open} open edges");
}

fn step_of(at: f32) -> f64 {
    f64::from(at.abs().next_up()) - f64::from(at.abs())
}

pub fn sound(mesh: &MeshData) {
    let count = u32::try_from(mesh.at.len()).unwrap();
    assert!(mesh.index.iter().all(|&i| i < count));
    assert!(mesh.at.iter().all(|at| at.is_finite()));
    assert!(mesh.normal.iter().all(|n| (n.length() - 1.0).abs() < 1e-3));
}

#[test]
fn a_flat_top_stays_at_its_height_and_costs_two_triangles_a_block() {
    let mesh = BLOCKS.mesh(IVec3::ZERO, [8, 4, 8], |at| at.y < 3, white);
    assert_eq!(mesh.index.len(), 8 * 8 * 2 * 3);
    assert!(mesh.at.iter().all(|at| (at.y - 3.0).abs() < 1e-6));
    assert!(mesh.normal.iter().all(|n| *n == Vec3::Y));
}

#[test]
fn fewer_strips_cost_less_and_stay_on_the_same_surface() {
    let step = |at: IVec3| at.y < 1 || (at.y < 2 && at.x < 4);
    let [plain, fine] = [1, 4].map(|strips| {
        let blocks = Blocks { strips, ..BLOCKS };
        blocks.mesh(IVec3::ZERO, [8, 3, 4], step, white)
    });
    assert!(plain.index.len() * 4 < fine.index.len());
    let held = |at: &Vec3| fine.at.iter().any(|near| near.distance(*at) < 1e-4);
    assert!(
        plain.at.iter().all(held),
        "each corner is one of the fine mesh's"
    );
}

#[test]
fn faces_look_outwards() {
    let ball = |at: IVec3| (at.as_vec3() - 3.5).length() < 3.0;
    let mesh = BLOCKS.mesh(IVec3::ZERO, [8, 8, 8], ball, white);
    sound(&mesh);
    let volume: f32 = mesh
        .index
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| mesh.at[usize::try_from(i).unwrap()]);
            a.dot(b.cross(c)) / 6.0
        })
        .sum();
    let blocks = (0..512)
        .filter(|i| ball(IVec3::new(i % 8, i / 8 % 8, i / 64)))
        .count();
    let blocks = f32::from(u16::try_from(blocks).unwrap());
    assert!((volume / blocks - 1.0).abs() < 0.05, "{volume} of {blocks}");
}

#[test]
fn an_outer_edge_is_cut_back_and_an_inner_one_filled() {
    let step = |at: IVec3| at.y < 1 || (at.y < 2 && at.x < 4);
    let mesh = BLOCKS.mesh(IVec3::ZERO, [8, 3, 4], step, white);
    let near = |x: f32, y: f32| {
        let far = |at: &Vec3| (at.x - x).hypot(at.y - y);
        mesh.at.iter().map(far).fold(f32::INFINITY, f32::min)
    };
    assert!(near(4.0, 2.0) > 0.05, "the outer edge is still sharp");
    assert!(near(4.0, 1.0) > 0.05, "the inner edge is still sharp");
    assert!(near(4.0, 1.5) < 0.35);
}

#[test]
fn any_closed_heap_of_blocks_gives_a_closed_mesh() {
    for (seed, share) in (0..12).zip([8, 20, 35, 50, 65, 80, 92].into_iter().cycle()) {
        for (soft, strips) in [(0.02, 2), (0.18, 1), (0.18, 2), (0.5, 4)] {
            let blocks = Blocks {
                soft,
                strips,
                ..BLOCKS
            };
            let solid = within(IVec3::ONE, IVec3::splat(8), scattered(seed, share));
            let mesh = blocks.mesh(IVec3::ZERO, [9, 9, 9], solid, white);
            sound(&mesh);
            closed(&[mesh]);
        }
    }
}

#[test]
fn pieces_side_by_side_leave_no_crack() {
    let solid = |at: IVec3| {
        let cave = (at.as_vec3() - Vec3::new(1.0, -3.0, 2.0)).length() < 4.0;
        let tunnel = at.y == 1 && at.z == 0;
        within(IVec3::splat(-7), IVec3::splat(7), scattered(5, 97))(at) && !cave && !tunnel
    };
    let mut pieces = Vec::new();
    for (x, y, z) in (0..8).map(|i| (i & 1, i >> 1 & 1, i >> 2 & 1)) {
        let low = IVec3::new(x, y, z) * 8 - 8;
        pieces.push(BLOCKS.mesh(low, [8, 8, 8], solid, white));
    }
    pieces.iter().for_each(sound);
    closed(&pieces);
}

#[test]
fn blocks_that_touch_at_an_edge_or_a_corner_mesh() {
    for other in [IVec3::new(1, 1, 0), IVec3::ONE] {
        let pair = |at: IVec3| at == IVec3::ONE || at == IVec3::ONE + other;
        let mesh = BLOCKS.mesh(IVec3::ZERO, [4, 4, 4], pair, white);
        sound(&mesh);
        closed(&[mesh]);
    }
}

#[test]
fn a_box_that_is_empty_full_or_flat_has_no_faces() {
    for count in [[4, 4, 4], [0, 4, 4]] {
        for full in [false, true] {
            let mesh = BLOCKS.mesh(IVec3::ZERO, count, |_| full, white);
            assert_eq!(mesh, MeshData::default());
        }
    }
}

#[test]
fn broken_sizes_fall_back() {
    let odd = Blocks {
        size: f32::NAN,
        soft: f32::NAN,
        strips: 0,
    };
    let mesh = odd.mesh(IVec3::ZERO, [3, 3, 3], |at| at == IVec3::ONE, white);
    sound(&mesh);
    closed(&[mesh]);
    assert_eq!(
        odd.block_at(Vec3::new(-0.5, 1.5, 2.0)),
        IVec3::new(-1, 1, 2)
    );
}

#[test]
fn a_box_at_the_ends_of_the_grid_meshes_without_a_panic() {
    for end in [i32::MIN, i32::MAX] {
        for low in [IVec3::new(end, 0, 0), IVec3::splat(end)] {
            for count in [[0, 1, 1], [1, 0, 1], [1, 1, 0], [0, 0, 0]] {
                assert_eq!(
                    BLOCKS.mesh(low, count, |_| true, white),
                    MeshData::default()
                );
            }
            let mesh = BLOCKS.mesh(low, [3, 3, 3], |_| true, white);
            let held = low.y == 0;
            assert_eq!(!mesh.index.is_empty(), held, "the grid's end is a face");
            sound(&mesh);
        }
    }
}

#[test]
fn a_long_thin_box_keeps_its_far_end() {
    let last = IVec3::new(65_534, 0, 0);
    let mesh = BLOCKS.mesh(IVec3::ZERO, [u16::MAX, 1, 1], |at| at == last, white);
    assert!(mesh.at.iter().all(|at| at.x >= 65_534.0));
    closed(&[mesh]);
}

#[test]
fn a_piece_is_the_same_shape_far_out() {
    let low = IVec3::new(4096, -8192, 2048);
    let solid = scattered(3, 45);
    let [here, there] =
        [IVec3::ZERO, low].map(|low| BLOCKS.mesh(low, [4, 4, 4], |at| solid(at - low), white));
    assert_eq!(here.index, there.index);
    let moved = here.at.iter().map(|at| *at + low.as_vec3());
    assert!(moved.eq(there.at.iter().copied()));
}

#[test]
fn far_out_edges_lose_strips_and_then_their_rounding() {
    for size in [1.0, 0.25, 8.0] {
        let blocks = Blocks { size, ..BLOCKS };
        let corners = |x: i32| {
            let low = IVec3::new(x, 0, 0);
            let mesh = blocks.mesh(low, [3, 3, 3], |at| at == low + 1, white);
            closed(std::slice::from_ref(&mesh));
            mesh.at.len()
        };
        let counts = [0, 16_384, 32_768, 65_536, 1 << 20].map(corners);
        assert_eq!(counts, [216, 216, 168, 24, 24], "blocks {size} m wide");
    }
}

#[test]
fn a_block_whose_far_end_is_square_keeps_its_near_end_round() {
    let [round_end, square_end, side] = [6 * 6, 2 * 2, 2 * 6 + 2];
    for x in [65_534, -65_535] {
        let block = IVec3::new(x, 0, 0);
        let mesh = BLOCKS.mesh(block - 1, [3, 3, 3], |at| at == block, white);
        assert_eq!(mesh.at.len(), round_end + square_end + 4 * side, "{x}");
        closed(&[mesh]);
    }
}

#[test]
fn only_the_outside_of_a_piece_gets_more_strips_than_asked() {
    let one = Blocks {
        strips: 1,
        ..BLOCKS
    };
    let corners = |block: IVec3| {
        let mesh = one.mesh(IVec3::ZERO, [3, 3, 3], |at| at == block, white);
        mesh.at.len()
    };
    assert_eq!(corners(IVec3::ONE), 6 * 4 * 4);
    assert!(corners(IVec3::ZERO) > 6 * 4 * 4);
}

#[test]
fn two_blocks_in_pieces_with_different_strips_leave_no_crack() {
    let pair = [IVec3::ZERO, IVec3::X];
    for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
        for (near, far) in (1..=4).flat_map(|near| (1..=4).map(move |far| (near, far))) {
            let solid = |at: IVec3| pair.map(|on| on.x * axis).contains(&at);
            let pieces = [(near, IVec3::ZERO), (far, axis)].map(|(strips, low)| {
                let blocks = Blocks { strips, ..BLOCKS };
                blocks.mesh(low, [1, 1, 1], solid, white)
            });
            pieces.iter().for_each(sound);
            closed(&pieces);
        }
    }
}

#[test]
fn heaps_in_pieces_with_different_strips_leave_no_crack() {
    let places = [0, 8190, 16_384, 32_768, 65_536, 1 << 24];
    for (at, seed) in places
        .into_iter()
        .flat_map(|at| (0..8).map(move |i| (at, i)))
    {
        let low = IVec3::new(at - 4, -4, 4 - at);
        let share = [20, 40, 60, 85][usize::try_from(seed % 4).unwrap()];
        let soft = [0.02, 0.18, 0.5][usize::try_from(seed % 3).unwrap()];
        let solid = within(low + 1, low + 7, scattered(seed, share));
        let blocks = Blocks { soft, ..BLOCKS };
        let turn = u8::try_from(seed % 4).unwrap();
        let pieces = mixed(blocks, low, 4, turn)
            .map(|(blocks, low)| blocks.mesh(low, [4, 4, 4], &solid, white));
        let pieces: Vec<_> = pieces.collect();
        pieces.iter().for_each(sound);
        closed(&pieces);
    }
}

#[test]
fn a_large_piece_meets_small_ones_with_other_strips() {
    let solid = within(IVec3::ONE, IVec3::new(15, 7, 7), scattered(11, 55));
    let coarse = Blocks {
        strips: 1,
        ..BLOCKS
    };
    let mut pieces = vec![coarse.mesh(IVec3::ZERO, [8, 8, 8], &solid, white)];
    for (blocks, low) in mixed(BLOCKS, IVec3::new(8, 0, 0), 4, 1) {
        pieces.push(blocks.mesh(low, [4, 4, 4], &solid, white));
    }
    pieces.iter().for_each(sound);
    closed(&pieces);
}

#[test]
fn no_triangle_is_a_line_far_out() {
    let mut met = 0;
    for far in (13..=25).flat_map(|p| [-1, 0].map(|by| (1 << p) + by)) {
        for far in [far, -far] {
            for (axis, count) in [
                (IVec3::X, [3, 1, 3]),
                (IVec3::Y, [3, 3, 1]),
                (IVec3::Z, [1, 3, 3]),
            ] {
                for (strips, size) in [(1, 0.3), (2, 1.0), (4, 0.75)] {
                    let low = axis * far - IVec3::new(0, 0, 1);
                    let high = low + IVec3::from(count.map(i32::from));
                    let blocks = Blocks {
                        size,
                        strips,
                        ..BLOCKS
                    };
                    let solid = within(low, high, |_| true);
                    let mesh = blocks.mesh(low, count, solid, white);
                    no_slivers(&mesh, &format!("{blocks:?} at {low}"));
                    closed(std::slice::from_ref(&mesh));
                    met += mesh.index.len();
                }
            }
        }
    }
    assert!(met > 0);
    let low = IVec3::new(8_388_607, 0, -1);
    let slab = within(low, low + IVec3::new(3, 1, 3), |_| true);
    let mesh = BLOCKS.mesh(low, [3, 1, 3], slab, white);
    assert!(mesh.index.len() > 2);
    no_slivers(&mesh, "the slab");
}

#[test]
fn blocks_an_f32_cannot_tell_apart_leave_no_lines_behind() {
    let low = IVec3::new(1 << 24, 0, 0);
    let one = Blocks {
        strips: 1,
        ..BLOCKS
    };
    let mesh = one.mesh(low, [2, 2, 2], |at| at == low, white);
    assert_ne!(mesh.index.len(), 0);
    no_lines(&mesh, "one block");

    let sizes = [1.0, 0.3, 0.75, 3.1];
    for (turn, far) in (0..).zip((22..=30).flat_map(|p| [1, -1].map(|way| way * (1 << p)))) {
        for (axes, share) in [
            (IVec3::X, 50),
            (IVec3::Y, 85),
            (IVec3::Z, 97),
            (IVec3::new(1, 0, -1), 60),
        ] {
            let low = axes * far - 4;
            let solid = within(low + 1, low + 7, scattered(turn, share));
            let blocks = Blocks {
                size: sizes[usize::try_from(turn % 4).unwrap()],
                ..BLOCKS
            };
            let pieces: Vec<_> = mixed(blocks, low, 4, 1)
                .map(|(blocks, low)| blocks.mesh(low, [4, 4, 4], &solid, white))
                .collect();
            for mesh in &pieces {
                sound(mesh);
                no_lines(mesh, &format!("{blocks:?} at {low}"));
            }
            closed(&pieces);
        }
    }
}

#[test]
fn the_middle_of_a_block_lies_in_it_wherever_an_f32_does() {
    let wide = Blocks {
        size: 0.75,
        ..BLOCKS
    };
    let far = IVec3::new(8_388_609, 0, 0);
    let middle = wide.centre(far);
    assert_eq!(middle, Vec3::new(6_291_457.0, 0.375, 0.375));
    assert_eq!(wide.block_at(middle), far);

    let (mut held, mut lost) = (0, 0);
    for size in [1.0, 0.75, 0.3, 0.7, 3.1, 1.0_f32.next_down()] {
        let blocks = Blocks { size, ..BLOCKS };
        for near in (0..31).map(|p| 1_i32 << p) {
            for on in (0..40).flat_map(|by| [near.saturating_add(by), -near - by]) {
                let middle = blocks.centre(IVec3::new(on, 0, 0)).x;
                let (low, width) = (f64::from(on), f64::from(size));
                let inside = |at: f32| {
                    let at = f64::from(at);
                    at >= low * width && at < (low + 1.0) * width
                };
                let around = [middle, middle.next_up(), middle.next_down()];
                assert_eq!(
                    inside(middle),
                    around.into_iter().any(inside),
                    "{size} {on}"
                );
                assert!((f64::from(middle) - (low + 0.5) * width).abs() <= step_of(middle));
                if inside(middle) {
                    held += 1;
                    assert_eq!(blocks.block_at(Vec3::splat(middle)).x, on, "{size}");
                } else {
                    lost += 1;
                }
            }
        }
    }
    assert!(held > 10_000 && lost > 100, "{held} {lost}");
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "a place in the world is single precision, so the cast only rounds"
)]
fn rounded(at: f64) -> f32 {
    at as f32
}

#[test]
fn a_block_is_drawn_from_wall_to_wall_round_its_middle_where_a_ray_meets_it() {
    let mut whole = 0;
    for size in [0.3, 0.7, 0.75, 1.0, 3.1, 1e-20, 1e20] {
        let blocks = Blocks { size, ..BLOCKS };
        for far in (20..31).flat_map(|p| [0, 1, 4, 5].map(|by| (1_i32 << p) + by)) {
            for block in [IVec3::X, IVec3::Y, IVec3::Z, IVec3::ONE]
                .into_iter()
                .flat_map(|axes| [axes * far, axes * -far])
            {
                let what = format!("{size} {block}");
                let walls = |by: i32| {
                    let on = (block + by).to_array().map(f64::from);
                    Vec3::from(on.map(|on| rounded(on * f64::from(size))))
                };
                let (low, high) = (walls(0), walls(1));
                let mesh = blocks.mesh(block, [1; 3], |at| at == block, white);
                closed(std::slice::from_ref(&mesh));
                for at in &mesh.at {
                    assert!(at.cmpge(low).all() && at.cmple(high).all(), "{what}: {at}");
                }
                let middle = blocks.centre(block);
                assert!(
                    middle.cmpge(low).all() && middle.cmple(high).all(),
                    "{what}"
                );
                if low.cmpeq(high).any() {
                    continue;
                }
                whole += 1;
                let [first, last] = [Vec3::min, Vec3::max]
                    .map(|most| mesh.at.iter().copied().reduce(most).unwrap());
                assert_eq!((first, last), (low, high), "{what}");
                if blocks.block_at(middle) == block {
                    let from = middle.with_y(high.y + 2.0 * (high.y - low.y));
                    let reach = from.y - low.y;
                    let hit = blocks.hit(from, Vec3::NEG_Y, reach, |at| at == block);
                    let at = hit.unwrap().at;
                    assert_eq!((at.x, at.z), (middle.x, middle.z), "{what}");
                    assert!((at.y - high.y).abs() <= at.y.abs().next_up() - at.y.abs());
                }
            }
        }
    }
    assert!(whole > 1000, "only {whole} blocks had room");
    let blocks = Blocks {
        size: 0.3,
        ..BLOCKS
    };
    let block = IVec3::new(16_777_220, 0, 0);
    let mesh = blocks.mesh(block, [1; 3], |at| at == block, white);
    assert_eq!(mesh.index.len(), 6 * 2 * 3, "every face is there");
}

#[test]
fn a_block_of_any_width_has_a_finite_place() {
    let most = f32::MAX / 4_294_967_296.0;
    for size in [f32::MAX, most.next_up(), most, 1e20, 1e-30] {
        let blocks = Blocks { size, ..BLOCKS };
        for block in [IVec3::ONE, IVec3::splat(i32::MAX), IVec3::splat(i32::MIN)] {
            assert!(blocks.centre(block).is_finite(), "{size} {block}");
            let low = block.saturating_sub(IVec3::ONE);
            let mesh = blocks.mesh(low, [3, 3, 3], |at| at == block, white);
            sound(&mesh);
            assert!(mesh.uv.iter().all(|uv| uv.is_finite()));
            closed(std::slice::from_ref(&mesh));
            assert_eq!(mesh.index.is_empty(), block != IVec3::ONE);
        }
        assert_eq!(blocks.block_at(blocks.centre(IVec3::ONE)), IVec3::ONE);
    }
    let [widest, past] = [most, f32::MAX].map(|size| Blocks { size, ..BLOCKS });
    let one = |blocks: Blocks| blocks.mesh(IVec3::ZERO, [3; 3], |at| at == IVec3::ONE, white);
    assert_eq!(one(widest), one(past), "a wider block counts as the widest");
}

#[test]
fn pieces_where_the_strips_run_out_leave_no_crack() {
    for edge in [16_384, 32_768, 65_536, 131_072, 1 << 24] {
        let first = IVec3::new(edge - 4, -4, edge - 4);
        let solid = within(first + 1, first + 7, scattered(7, 60));
        let mut pieces = Vec::new();
        for (x, y, z) in (0..8).map(|i| (i & 1, i >> 1 & 1, i >> 2 & 1)) {
            let low = first + IVec3::new(x, y, z) * 4;
            pieces.push(BLOCKS.mesh(low, [4, 4, 4], &solid, white));
        }
        pieces.iter().for_each(sound);
        closed(&pieces);
    }
}
