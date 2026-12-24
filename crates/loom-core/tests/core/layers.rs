use loom_core::{
    CellPos, LayerCell, LayerId, LayeredNav, NavGrid, NavLink, Seed, Stream, StreamName, Streams,
    TileCost, canonical,
};

const GROUND: LayerId = LayerId(0);
const UPPER: LayerId = LayerId(1);

fn at(layer: LayerId, x: i32, z: i32) -> LayerCell {
    LayerCell::new(layer, CellPos::new(x, z))
}

fn link(from: LayerCell, to: LayerCell, price: u32, two_way: bool) -> NavLink {
    NavLink {
        from,
        to,
        price,
        two_way,
        open: true,
    }
}

fn flat(side: u32) -> NavGrid {
    NavGrid::new(CellPos::new(0, 0), side, side, 1.0, TileCost(10))
}

fn storeys(side: u32) -> LayeredNav {
    let mut nav = LayeredNav::default();
    assert_eq!(nav.add_layer(flat(side), 0.0), Some(GROUND));
    assert_eq!(nav.add_layer(flat(side), 3.0), Some(UPPER));
    nav
}

fn draw(stream: &mut Stream, n: u32) -> i32 {
    i32::try_from(stream.below(n)).unwrap()
}

fn rough(stream: &mut Stream, side: u32) -> NavGrid {
    let mut grid = flat(side);
    for x in 0..i32::try_from(side).unwrap() {
        for z in 0..i32::try_from(side).unwrap() {
            let price = [0, 0, 1, 6, 10, 10, 16][usize::try_from(stream.below(7)).unwrap()];
            grid.set_cost(CellPos::new(x, z), TileCost(price));
        }
    }
    grid
}

fn price(nav: &LayeredNav, path: &[LayerCell]) -> u32 {
    path.windows(2)
        .map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dz) = (a.cell.x.abs_diff(b.cell.x), a.cell.z.abs_diff(b.cell.z));
            let walk = (a.layer == b.layer && dx.max(dz) == 1).then(|| {
                let scale = if dx == dz { 14 } else { 10 };
                (u32::from(nav.layer(b.layer).unwrap().cost(b.cell).0) * scale / 10).max(1)
            });
            let linked = nav
                .links()
                .filter(|(_, l)| {
                    l.open && ((l.from, l.to) == (a, b) || l.two_way && (l.to, l.from) == (a, b))
                })
                .map(|(_, l)| l.price.max(1))
                .min();
            walk.into_iter().chain(linked).min().unwrap()
        })
        .sum()
}

#[test]
fn one_layer_without_links_routes_and_reaches_exactly_like_its_grid() {
    let mut streams = Streams::new(Seed(176));
    let stream = streams.of(StreamName("flat"));
    let mut routed = 0;
    for _ in 0..200 {
        let grid = rough(stream, 9);
        let mut nav = LayeredNav::default();
        nav.add_layer(grid.clone(), 0.0).unwrap();
        let start = CellPos::new(draw(stream, 9), draw(stream, 9));
        let goal = CellPos::new(draw(stream, 9), draw(stream, 9));
        let lift = |cell| LayerCell::new(GROUND, cell);
        let route = grid.find_path(start, goal);
        routed += u32::from(route.is_some());
        assert_eq!(
            nav.find_path(lift(start), lift(goal)),
            route.map(|cells| cells.into_iter().map(lift).collect())
        );
        let budget = stream.below(120);
        let (reach, flat) = (
            nav.reachable(lift(start), budget),
            grid.reachable(start, budget),
        );
        assert!(
            reach
                .cells()
                .eq(flat.cells().map(|(cell, cost)| (lift(cell), cost)))
        );
        for (cell, _) in flat.cells() {
            let path = flat.path_to(cell).unwrap().into_iter().map(lift).collect();
            assert_eq!(reach.path_to(lift(cell)), Some(path));
        }
    }
    assert!(routed > 60, "too few of the random grids had a route");
}

#[test]
fn random_storeys_and_links_give_cheapest_routes_inside_any_budget() {
    let mut streams = Streams::new(Seed(177));
    let stream = streams.of(StreamName("storeys"));
    let mut climbed = 0;
    for _ in 0..60 {
        let mut nav = LayeredNav::default();
        for height in [0.0, 3.0] {
            nav.add_layer(rough(stream, 6), height).unwrap();
        }
        let mut anywhere = || {
            let layer = if stream.chance(0.5) { GROUND } else { UPPER };
            at(layer, draw(stream, 6), draw(stream, 6))
        };
        let start = anywhere();
        for i in 0..8 {
            nav.add_link(link(anywhere(), anywhere(), i * 9, i % 2 == 0))
                .unwrap();
        }
        let all = nav.reachable(start, u32::MAX);
        let near = nav.reachable(start, 40);
        assert_eq!(near, nav.reachable(start, 40));
        for layer in [GROUND, UPPER] {
            for i in 0..36 {
                let goal = at(layer, i % 6, i / 6);
                let cost = all.cost(goal);
                assert_eq!(near.cost(goal), cost.filter(|&c| c <= 40));
                for path in [nav.find_path(start, goal), all.path_to(goal)] {
                    assert_eq!(path.as_ref().map(|p| price(&nav, p)), cost);
                    climbed += u32::from(path.is_some() && layer != start.layer);
                }
            }
        }
    }
    assert!(climbed > 200, "too few routes changed layer");
}

#[test]
fn a_link_is_one_way_unless_told_and_carries_nobody_while_closed() {
    let mut nav = storeys(4);
    let (foot, head) = (at(GROUND, 3, 0), at(UPPER, 3, 0));
    let stair = nav.add_link(link(foot, head, 25, true)).unwrap();
    let up = nav.find_path(at(GROUND, 1, 0), head).unwrap();
    assert_eq!(up, [at(GROUND, 1, 0), at(GROUND, 2, 0), foot, head]);
    assert_eq!(nav.reachable(at(GROUND, 1, 0), 45).cost(head), Some(45));
    assert_eq!(nav.reachable(at(GROUND, 1, 0), 44).cost(head), None);
    assert!(nav.find_path(head, foot).is_some());

    assert!(nav.set_open(stair, false));
    assert_eq!(nav.find_path(foot, head), None);
    assert!(nav.set_open(stair, true));
    assert!(nav.find_path(foot, head).is_some());
    nav.set_cost(head, TileCost::IMPASSABLE);
    assert_eq!(nav.reachable(foot, u32::MAX).cost(head), None);

    assert!(nav.remove_link(stair).is_some() && nav.remove_link(stair).is_none());
    assert!(!nav.set_open(stair, true));
    let (ledge, below) = (at(UPPER, 0, 0), at(GROUND, 0, 0));
    let drop = nav.add_link(link(ledge, below, 0, false)).unwrap();
    assert_ne!(drop, stair, "an id is never reused");
    assert_eq!(nav.reachable(ledge, 1).cost(below), Some(1));
    assert_eq!(nav.find_path(below, ledge), None);
}

#[test]
fn a_link_cheaper_than_its_distance_is_worth_walking_away_from_the_goal_for() {
    let mut nav = storeys(12);
    let (back, goal) = (at(GROUND, 0, 0), at(GROUND, 11, 0));
    nav.add_link(link(back, goal, 1, false)).unwrap();
    let path = nav.find_path(at(GROUND, 3, 0), goal).unwrap();
    assert_eq!(price(&nav, &path), 31, "{path:?}");
}

#[test]
fn a_misfit_layer_or_link_is_refused_and_extreme_prices_stay_bounded() {
    let mut nav = storeys(2);
    let coarse = NavGrid::new(CellPos::new(0, 0), 2, 2, 2.0, TileCost(10));
    assert_eq!(nav.add_layer(coarse, 0.0), None);
    assert_eq!(nav.add_layer(flat(2), f32::NAN), None);
    let (a, b) = (at(GROUND, 0, 0), at(UPPER, 1, 1));
    assert_eq!(nav.add_link(link(a, at(LayerId(2), 0, 0), 1, true)), None);
    nav.add_link(link(a, b, u32::MAX, true)).unwrap();
    nav.add_link(link(at(GROUND, i32::MIN, i32::MAX), b, 1, true))
        .unwrap();
    assert_eq!(nav.find_path(a, b), Some(vec![a, b]));
    assert_eq!(nav.reachable(a, u32::MAX).cost(b), Some(u32::MAX));
    assert_eq!(nav.reachable(at(GROUND, 1, 0), u32::MAX).cost(b), None);
    assert_eq!(nav.reachable(at(LayerId(9), 0, 0), 9).cells().len(), 0);
    let before = nav.clone();
    nav.set_cost(at(LayerId(9), 0, 0), TileCost::IMPASSABLE);
    nav.set_cost(at(UPPER, 2, 0), TileCost::IMPASSABLE);
    assert_eq!(nav, before);
    nav.fill_rect(UPPER, a.cell, b.cell, TileCost::IMPASSABLE);
    assert!(!nav.walkable(b) && nav.walkable(a));
}

#[test]
fn layers_and_links_survive_a_save_with_the_same_canonical_bytes() {
    let mut nav = storeys(3);
    let id = nav
        .add_link(link(at(GROUND, 0, 0), at(UPPER, 2, 2), 7, true))
        .unwrap();
    nav.set_open(id, false);
    let back: LayeredNav = serde_json::from_str(&serde_json::to_string(&nav).unwrap()).unwrap();
    assert_eq!(back, nav);
    let (mut a, mut b) = (Vec::new(), Vec::new());
    canonical(&nav, &mut a).unwrap();
    canonical(&back, &mut b).unwrap();
    assert_eq!(a, b);
    nav.set_open(id, true);
    b.clear();
    canonical(&nav, &mut b).unwrap();
    assert_ne!(a, b);
}

#[test]
fn a_sphere_shrinks_with_height_and_sight_needs_every_layer_between() {
    let mut nav = storeys(11);
    nav.add_layer(flat(11), 6.0).unwrap();
    let centre = at(GROUND, 5, 5);
    let ball = nav.sphere(centre, 5.0, false);
    assert!(ball.is_sorted());
    let upper: Vec<_> = ball.iter().filter(|c| c.layer == UPPER).collect();
    assert_eq!(upper.len(), 49, "a radius of 4 is left 3 up");
    assert!(ball.iter().all(|c| c.layer != LayerId(2)));
    assert!(
        ball.iter()
            .all(|&c| { nav.sphere(c, 5.0, false).contains(&centre) && nav.visible(c, centre) })
    );

    nav.set_cost(at(LayerId(2), 6, 5), TileCost::IMPASSABLE);
    assert!(nav.visible(centre, at(UPPER, 7, 5)), "a wall above both");
    nav.set_cost(at(UPPER, 6, 5), TileCost::IMPASSABLE);
    let seen = nav.sphere(centre, 7.0, true);
    assert!(seen.contains(&at(GROUND, 7, 5)));
    assert!(!seen.contains(&at(UPPER, 7, 5)));
    assert!(!seen.contains(&at(LayerId(2), 7, 5)));
    assert!(seen.contains(&at(LayerId(2), 3, 5)));
    for radius in [f32::NAN, f32::INFINITY, -1.0] {
        assert_eq!(nav.sphere(centre, radius, false), []);
    }
    assert_eq!(nav.sphere(centre, f32::MAX, false).len(), 3 * 121);
}

#[test]
fn a_sphere_keeps_every_cell_exactly_on_its_edge() {
    let within = |layer, radius_tenths: i32, rise_tenths: i32| {
        (0..39 * 39)
            .map(move |i| at(layer, i / 39, i % 39))
            .filter(move |c| {
                let flat2 = (c.cell.x - 19).pow(2) + (c.cell.z - 19).pow(2);
                flat2 * 100 <= radius_tenths.pow(2) - rise_tenths.pow(2)
            })
    };
    let tenths = |v: i32| f32::from(i16::try_from(v).unwrap()) / 10.0;
    let hundredths = |v: i32| f32::from(i16::try_from(v).unwrap()) / 100.0;
    let whole = (0..=11).flat_map(|rise| (0..=19).map(move |radius| (radius * 10, rise * 10)));
    let fractions = [(41, 9), (41, 40), (52, 48), (58, 42), (101, 99), (33, 33)];
    let cases: Vec<_> = whole.chain(fractions).collect();
    for size in [1, 7, 8, 9, 10, 16] {
        for base in [0, 1000] {
            for &(radius, rise) in &cases {
                let grid = || NavGrid::new(CellPos::new(0, 0), 39, 39, tenths(size), TileCost(10));
                let mut nav = LayeredNav::default();
                nav.add_layer(grid(), hundredths(base)).unwrap();
                nav.add_layer(grid(), hundredths(base + rise * size))
                    .unwrap();
                for (from, to) in [(GROUND, UPPER), (UPPER, GROUND)] {
                    let mut expected: Vec<_> = within(from, radius, 0)
                        .chain(within(to, radius, rise))
                        .collect();
                    expected.sort();
                    assert_eq!(
                        nav.sphere(at(from, 19, 19), tenths(radius), false),
                        expected,
                        "size {size}, base {base}, radius {radius}, rise {rise}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_sphere_leaves_out_what_is_just_past_its_edge() {
    for (size, height) in [(0.8, 2.4), (0.9, 2.7), (1.0, 3.0), (1.6, 4.8)] {
        let grid = || NavGrid::new(CellPos::new(0, 0), 11, 11, size, TileCost(10));
        let mut nav = LayeredNav::default();
        nav.add_layer(grid(), 0.0).unwrap();
        nav.add_layer(grid(), height).unwrap();
        let above = |radius| {
            let ball = nav.sphere(at(GROUND, 5, 5), radius, false);
            ball.iter().filter(|c| c.layer == UPPER).count()
        };
        assert_eq!([above(2.9999), above(3.0)], [0, 1], "size {size}");
        assert_eq!([above(4.9999), above(5.0)], [45, 49], "size {size}");
    }
    let mut high = LayeredNav::default();
    high.add_layer(flat(1), 1000.0).unwrap();
    high.add_layer(flat(1), 1003.0).unwrap();
    let reached = [2.9995, 3.0].map(|r| high.sphere(at(GROUND, 0, 0), r, false).len());
    assert_eq!(reached, [1, 2], "a thousand up");
}

#[test]
fn a_layer_hides_nothing_where_it_has_no_cells() {
    let patch = |x, z, side| NavGrid::new(CellPos::new(x, z), side, side, 1.0, TileCost(10));
    let mut nav = LayeredNav::default();
    nav.add_layer(flat(10), 0.0).unwrap();
    let (here, there) = (at(GROUND, 1, 1), at(GROUND, 5, 1));
    let alone = nav.sphere(here, 3.0, true);
    let wing = nav.add_layer(patch(100, 100, 5), 0.0).unwrap();
    assert!(nav.visible(here, there));
    assert_eq!(nav.sphere(here, 3.0, true), alone);
    assert!(nav.visible(here, at(wing, 100, 100)), "a gap is clear");

    let balcony = nav.add_layer(patch(10, 3, 5), 3.0).unwrap();
    let roof = nav.add_layer(flat(10), 6.0).unwrap();
    assert!(nav.visible(at(GROUND, 5, 5), at(balcony, 10, 5)));
    assert!(nav.visible(at(GROUND, 1, 5), at(roof, 3, 5)));
    assert!(!nav.visible(at(GROUND, 5, 5), at(balcony, 9, 5)));
    assert!(!nav.visible(at(GROUND, 10, 5), at(balcony, 10, 5)));
    nav.set_cost(at(balcony, 11, 5), TileCost::IMPASSABLE);
    assert!(nav.visible(at(GROUND, 5, 5), at(balcony, 10, 5)));
    assert!(!nav.visible(at(GROUND, 5, 5), at(balcony, 12, 5)));
}

#[test]
fn sight_past_a_partial_layer_matches_the_same_walls_on_a_full_one() {
    let mut streams = Streams::new(Seed(182));
    let stream = streams.of(StreamName("partial"));
    let sparse = |stream: &mut Stream, grid: &mut NavGrid, min: i32, max: i32| {
        for _ in 0..4 {
            let cell = CellPos::new(
                min + draw(stream, (max - min).unsigned_abs()),
                min + draw(stream, (max - min).unsigned_abs()),
            );
            grid.set_cost(cell, TileCost::IMPASSABLE);
        }
    };
    let (mut clear, mut hidden) = (0, 0);
    for _ in 0..40 {
        let mut ground = flat(9);
        sparse(stream, &mut ground, 0, 9);
        let (min, side) = (draw(stream, 6), 1 + stream.below(5));
        let mut patch = NavGrid::new(CellPos::new(min, min), side, side, 1.0, TileCost(10));
        sparse(stream, &mut patch, min, min + 5);
        let mut padded = flat(9);
        for i in 0..81 {
            let cell = CellPos::new(i / 9, i % 9);
            let local = cell.x.min(cell.z) >= min
                && cell.x.max(cell.z) < min + i32::try_from(side).unwrap();
            if local {
                padded.set_cost(cell, patch.cost(cell));
            }
        }
        let mut nav = LayeredNav::default();
        nav.add_layer(ground.clone(), 0.0).unwrap();
        let middle = nav.add_layer(patch.clone(), 3.0).unwrap();
        let roof = nav.add_layer(flat(9), 6.0).unwrap();
        for i in 0..81 * 81 {
            let (a, b) = (
                CellPos::new(i / 729, i / 81 % 9),
                CellPos::new(i / 9 % 9, i % 9),
            );
            let expected = ground.visible(a, b) && padded.visible(a, b);
            let (low, high) = (LayerCell::new(GROUND, a), LayerCell::new(roof, b));
            assert_eq!(nav.visible(low, high), expected, "{a:?} to {b:?}");
            assert_eq!(nav.visible(high, low), expected, "{b:?} to {a:?}");
            let onto = LayerCell::new(middle, b);
            assert_eq!(
                nav.visible(low, onto),
                expected && patch.cost(b).walkable(),
                "{a:?} onto {b:?}"
            );
            clear += u32::from(expected);
            hidden += u32::from(!expected);
        }
    }
    assert!(clear > 10_000 && hidden > 10_000, "{clear} and {hidden}");
}

#[test]
fn sight_between_the_ends_of_the_world_walks_only_the_layers() {
    let far = i32::MAX - 1;
    let mut nav = LayeredNav::default();
    for (x, height) in [(i32::MIN, 0.0), (far, 6.0), (-1, 3.0)] {
        nav.add_layer(
            NavGrid::new(CellPos::new(x, x), 2, 2, 1.0, TileCost(10)),
            height,
        )
        .unwrap();
    }
    let (low, high) = (at(GROUND, i32::MIN, i32::MIN), at(UPPER, far, far));
    assert!(nav.visible(low, high) && nav.visible(high, low));
    nav.set_cost(at(LayerId(2), -1, -1), TileCost::IMPASSABLE);
    assert!(!nav.visible(low, high) && !nav.visible(high, low));
}
