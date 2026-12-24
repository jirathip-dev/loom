use glam::{Vec2, Vec3};
use loom_core::{Arc, ArcHit, CellPos, NavGrid, Seed, StreamName, Streams, Struck, TileCost};

fn arc(from: Vec3, velocity: Vec3, gravity: f32) -> Arc {
    Arc {
        from,
        velocity,
        gravity,
    }
}

fn wall(x: i32, top: f32) -> impl Fn(CellPos) -> Option<f32> {
    move |cell| (cell.x == x).then_some(top)
}

fn on_flat(arc: Arc, blocker: impl Fn(CellPos) -> Option<f32>) -> Option<ArcHit> {
    arc.first_hit(10.0, 1.0, |_| 0.0, blocker)
}

#[test]
fn a_lob_lands_where_the_parabola_does_and_clears_only_low_walls() {
    let lob = arc(Vec3::new(0.5, 0.0, 0.5), Vec3::new(10.0, 10.0, 0.0), 10.0);
    let hit = on_flat(lob, |_| None).unwrap();
    assert!((hit.time - 2.0).abs() < 1e-4 && (hit.at.x - 20.5).abs() < 1e-3);
    assert_eq!(
        (hit.struck, hit.cell),
        (Struck::Ground, CellPos::new(20, 0))
    );
    assert_eq!(on_flat(lob, wall(10, 4.9)), Some(hit));
    let hit = on_flat(lob, wall(10, 5.1)).unwrap();
    assert_eq!(
        (hit.struck, hit.cell),
        (Struck::Blocker, CellPos::new(10, 0))
    );
    let on_top = on_flat(lob, wall(15, 3.5)).unwrap();
    assert!((on_top.at.y - 3.5).abs() < 1e-3, "{on_top:?}");
    assert!(on_top.at.x > 15.0 && on_top.at.x < 16.0);
    assert_eq!(lob.first_hit(1.9, 1.0, |_| 0.0, |_| None), None);
}

#[test]
fn a_fast_shot_never_tunnels_a_thin_wall_or_a_pinched_corner() {
    let shot = arc(Vec3::new(-0.5, 1.0, 0.5), Vec3::new(1e4, 0.0, 0.0), 0.0);
    let hit = shot.first_hit(0.5, 0.25, |_| 0.0, wall(4000, f32::INFINITY));
    assert_eq!(hit.map(|h| h.cell), Some(CellPos::new(4000, 2)));
    assert!((hit.unwrap().at.x - 1000.0).abs() < 1e-3);
    assert_eq!(on_flat(shot, wall(4000, 1.0)), None, "level with the top");
    let across = arc(Vec3::new(0.5, 1.0, 0.5), Vec3::new(1.0, 0.0, 1.0), 0.0);
    let beside = |cell| (cell == CellPos::new(0, 1)).then_some(2.0);
    assert_eq!(
        on_flat(across, beside).unwrap().at,
        Vec3::new(1.0, 1.0, 1.0)
    );
    let back = arc(Vec3::new(3.0, 1.0, 0.5), Vec3::new(-1.0, 0.0, 0.0), 0.0);
    assert_eq!(on_flat(back, wall(1, 2.0)).unwrap().at.x, 2.0);
}

#[test]
fn an_arc_aimed_at_a_point_on_rising_ground_hits_it() {
    let mut streams = Streams::new(Seed(176));
    let stream = streams.of(StreamName("aim"));
    let slope = |at: Vec2| at.x * 0.25;
    for _ in 0..200 {
        let mut draw = || stream.unit() * 40.0 - 20.0;
        let foot = Vec2::new(draw(), draw());
        let from = Vec3::new(foot.x, slope(foot) + 1.0, foot.y);
        let there = Vec2::new(draw(), draw());
        let to = Vec3::new(there.x, slope(there), there.y);
        let lob = Arc::landing(from, to, 1.5, 9.81).unwrap();
        assert!(lob.at(1.5).distance(to) < 1e-3);
        let hit = lob.first_hit(3.0, 0.5, slope, |_| None).unwrap();
        assert!(hit.at.distance(to) < 1e-2, "{hit:?} is not at {to}");
        assert_eq!(lob.first_hit(3.0, 0.5, slope, |_| None), Some(hit));
    }
}

#[test]
fn broken_or_endless_flights_end_without_a_hit() {
    let up = arc(Vec3::ONE, Vec3::Y, 0.0);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for broken in [
            arc(Vec3::splat(bad), Vec3::Y, 1.0),
            arc(Vec3::ONE, Vec3::new(0.0, bad, 0.0), 1.0),
            arc(Vec3::ONE, Vec3::Y, bad),
        ] {
            assert_eq!(on_flat(broken, |_| Some(9.0)), None);
        }
        assert_eq!(up.first_hit(bad, 1.0, |_| 9.0, |_| None), None);
        assert_eq!(up.first_hit(1.0, bad, |_| 9.0, |_| None), None);
        assert_eq!(Arc::landing(Vec3::ZERO, Vec3::ONE, bad, 1.0), None);
        assert_eq!(on_flat(up, |_| Some(bad)).is_some(), bad == f32::INFINITY);
    }
    let huge = arc(Vec3::ONE, Vec3::splat(f32::MAX), f32::MAX);
    assert_eq!(
        huge.first_hit(f32::MAX, f32::MIN_POSITIVE, |_| 0.0, |_| None),
        None
    );
    let endless = arc(Vec3::ONE, Vec3::new(1e9, 0.0, 1e9), 0.0);
    assert_eq!(endless.first_hit(1e9, 1e-3, |_| 0.0, |_| None), None);
    let struck_within = |time| up.first_hit(time, 1.0, |_| 0.0, |_| Some(2.0));
    assert_eq!(struck_within(0.0).map(|h| h.time), Some(0.0));
    assert_eq!(struck_within(-1.0), None);
}

#[test]
fn an_upward_pull_counts_as_none_wherever_the_arc_is_asked() {
    let to = Vec3::new(4.0, 0.0, 0.0);
    for gravity in [-10.0, -0.0, f32::MIN] {
        let aimed = Arc::landing(Vec3::ZERO, to, 2.0, gravity).unwrap();
        assert_eq!(aimed.at(2.0), to);
        assert_eq!(Some(aimed), Arc::landing(Vec3::ZERO, to, 2.0, 0.0));

        let shot = |gravity| arc(Vec3::new(0.5, 1.0, 0.5), Vec3::new(3.0, -0.5, 0.0), gravity);
        assert_eq!(shot(gravity).at(1.5), shot(0.0).at(1.5));
        let hit = on_flat(shot(gravity), |_| None).unwrap();
        assert_eq!(Some(hit), on_flat(shot(0.0), |_| None));
        assert!(hit.at.distance(shot(gravity).at(hit.time)) < 1e-4);
    }
}

#[test]
fn a_ground_hit_names_the_cell_that_holds_it_from_either_side() {
    let sizes = [0.1, 0.8, 0.9, 1.0, 1.6];
    for (size, step) in sizes.into_iter().flat_map(|s| (1..40).map(move |i| (s, i))) {
        let grid = NavGrid::new(CellPos::new(0, 0), 1, 1, size, TileCost(10));
        let terrace = CellPos::new(step, 0);
        let ground = |at: Vec2| f32::from(u8::from(grid.world_to_cell(at) == terrace));
        let middle = grid.cell_to_world(terrace);
        for way in [-1.0, 1.0] {
            let start = Vec3::new(middle.x - way * size * 5.0, 0.5, middle.y);
            let shot = arc(start, Vec3::new(way * size, 0.0, 0.0), 0.0);
            let hit = shot.first_hit(10.0, size, ground, |_| None).unwrap();
            assert_eq!((hit.struck, hit.cell), (Struck::Ground, terrace), "{hit:?}");
            assert_eq!(grid.world_to_cell(Vec2::new(hit.at.x, hit.at.z)), terrace);
            let post = |cell| (cell == terrace).then_some(2.0);
            let hit = shot.first_hit(10.0, size, ground, post).unwrap();
            assert_eq!((hit.struck, hit.cell), (Struck::Blocker, terrace));
        }
    }
}

#[test]
fn a_longer_limit_never_changes_what_a_flight_hits() {
    let lob = arc(Vec3::new(0.5, 1.0, 0.5), Vec3::new(10.0, 5.0, 0.0), 10.0);
    let ridge = |at: Vec2| {
        if (9.05..9.95).contains(&at.x) {
            3.0
        } else {
            0.0
        }
    };
    let hit = lob.first_hit(2.0, 1.0, ridge, |_| None).unwrap();
    assert!(hit.at.x > 9.0 && hit.at.x < 10.0, "{hit:?}");
    for limit in [10.0, 100.0, 1e3, 1e6, f32::MAX] {
        assert_eq!(lob.first_hit(limit, 1.0, ridge, |_| None), Some(hit));
    }
}
