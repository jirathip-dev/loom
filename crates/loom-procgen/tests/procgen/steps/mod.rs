use glam::{Vec2, Vec3};
use loom_core::{Around, Body, Footing, Gait, Wish};
use loom_procgen::Steps;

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

const fn grey(_: Vec3, _: Vec3) -> [u8; 4] {
    [128, 128, 128, 255]
}

#[test]
fn a_tile_is_flat_at_its_own_height_and_meets_its_neighbour_halfway() {
    for tile in [[0, 0], [3, 1], [4, 2], [0, -2]] {
        let centre = GROUND.centre(tile);
        assert_eq!(GROUND.tile_at(centre), tile);
        for off in [Vec2::ZERO, Vec2::splat(0.33), Vec2::new(-0.33, 0.2)] {
            let height = GROUND.height(hill, centre + off);
            assert!((height - hill(tile)).abs() < 1e-5, "{tile:?} {off}");
        }
    }
    let edge = GROUND.height(hill, Vec2::new(3.0, 0.5));
    assert!((edge - 0.25).abs() < 1e-5, "{edge}");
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
    let around = Around {
        ground: &ground,
        water: &|_| None,
        solids: &[],
    };
    let gait = Gait::default();
    let start = Vec3::new(1.5, 0.0, 4.5);
    let go = |jumps: bool| {
        let mut body = Body::new(start);
        for tick in 0..90 {
            let jump = jumps && tick == 10;
            let velocity = Vec2::X * 3.0;
            body.step(Wish { velocity, jump }, &gait, &around, 1.0 / 60.0);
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
