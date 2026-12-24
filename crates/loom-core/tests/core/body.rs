use glam::{Vec2, Vec3};
use loom_core::{Around, Body, Footing, Gait, Solid, Wish};

const TICK: f32 = 1.0 / 60.0;

struct World<'a> {
    ground: Box<dyn Fn(Vec2) -> f32 + 'a>,
    water: fn(Vec2) -> Option<f32>,
    solids: Vec<Solid>,
    gait: Gait,
    dt: f32,
}

fn flat(_: Vec2) -> f32 {
    0.0
}

impl<'a> World<'a> {
    fn of(ground: impl Fn(Vec2) -> f32 + 'a) -> Self {
        Self {
            ground: Box::new(ground),
            water: |_| None,
            solids: Vec::new(),
            gait: Gait::default(),
            dt: TICK,
        }
    }

    fn walk(&self, body: &mut Body, velocity: Vec2, ticks: usize) {
        for _ in 0..ticks {
            self.tick(body, velocity, false);
        }
    }

    fn tick(&self, body: &mut Body, velocity: Vec2, jump: bool) {
        let around = Around {
            ground: &self.ground,
            water: &self.water,
            solids: &self.solids,
        };
        body.step(Wish { velocity, jump }, &self.gait, &around, self.dt);
    }

    fn with(mut self, solids: Vec<Solid>) -> Self {
        self.solids = solids;
        self
    }
}

fn over(body: &Body) -> Vec2 {
    Vec2::new(body.at.x, body.at.z)
}

fn cliff(way: Vec2, from: f32) -> impl Fn(Vec2) -> f32 {
    move |at| if at.dot(way) > from { 3.0 } else { 0.0 }
}

fn ledge(height: f32) -> impl Fn(Vec2) -> f32 {
    move |at| if at.x > 1.0 { height } else { 0.0 }
}

#[test]
fn it_walks_up_a_small_step_and_stops_at_a_tall_one() {
    let low = World::of(ledge(0.3));
    let mut body = Body::new(Vec3::ZERO);
    low.walk(&mut body, Vec2::X * 3.0, 60);
    assert!(
        body.at.x > 2.0 && (body.at.y - 0.3).abs() < 1e-4,
        "{body:?}"
    );
    let tall = World::of(ledge(0.6));
    let mut body = Body::new(Vec3::ZERO);
    tall.walk(&mut body, Vec2::X * 3.0, 60);
    let edge = 1.0 - Gait::default().radius;
    assert!(
        body.at.x <= edge + 1e-3 && body.at.x > edge - 0.1,
        "{body:?}"
    );
    assert!(body.at.y.abs() < 1e-6);
}

#[test]
fn it_does_not_creep_up_a_tall_step_with_a_soft_edge() {
    let soft = |at: Vec2| {
        let share = ((at.x - 0.8) / 0.4).clamp(0.0, 1.0);
        0.5 * share * share * (3.0 - 2.0 * share)
    };
    let mut world = World::of(soft);
    (world.gait.radius, world.gait.step) = (0.24, 0.3);
    for way in [Vec2::X, Vec2::new(0.8, 0.6), Vec2::new(0.4, -0.9)] {
        let mut body = Body::new(Vec3::ZERO);
        world.walk(&mut body, way * 3.7, 240);
        assert!(body.at.x < 1.0 && body.at.y < 0.2, "{body:?}");
    }
}

#[test]
fn a_jump_clears_a_ledge_that_a_walk_does_not() {
    let world = World::of(ledge(0.8));
    let mut body = Body::new(Vec3::new(0.5, 0.0, 0.0));
    world.tick(&mut body, Vec2::X * 3.0, true);
    assert_eq!(body.footing, Footing::Air);
    world.walk(&mut body, Vec2::X * 3.0, 70);
    assert_eq!(body.footing, Footing::Ground);
    assert!(
        body.at.x > 1.3 && (body.at.y - 0.8).abs() < 1e-4,
        "{body:?}"
    );
}

#[test]
fn it_slides_along_a_wall_and_round_a_post() {
    let world = World::of(ledge(3.0));
    let mut body = Body::new(Vec3::ZERO);
    world.walk(&mut body, Vec2::new(3.0, 2.0), 90);
    assert!(body.at.z > 2.0 && body.at.x < 1.0, "{body:?}");
    let mut open = World::of(flat);
    open.solids = vec![Solid::post(Vec2::new(2.0, 0.05), 0.4, [0.0, 3.0])];
    let mut body = Body::new(Vec3::ZERO);
    for _ in 0..120 {
        open.tick(&mut body, Vec2::X * 3.0, false);
        let (gap, _) = open.solids[0].gap(Vec2::new(body.at.x, body.at.z));
        assert!(gap > Gait::default().radius - 0.01, "{gap}");
    }
    assert!(body.at.x > 3.0, "{body:?}");
}

#[test]
fn it_stands_on_a_box_it_lands_on() {
    let mut world = World::of(flat);
    let half = Vec2::splat(0.5);
    let along = Vec2::new(1.0, 1.0);
    world.solids = vec![Solid::block(Vec2::ZERO, half, along, [0.0, 0.7])];
    let mut body = Body::new(Vec3::new(0.0, 2.0, 0.0));
    body.footing = Footing::Air;
    world.walk(&mut body, Vec2::ZERO, 90);
    assert_eq!(body.footing, Footing::Ground);
    assert!((body.at.y - 0.7).abs() < 1e-4, "{body:?}");
    world.walk(&mut body, Vec2::X * 3.0, 60);
    assert!(body.at.x > 1.0 && body.at.y.abs() < 1e-4, "{body:?}");
}

#[test]
fn it_swims_in_deep_water_and_wades_in_shallow() {
    let mut pond = World::of(|at| if at.x > 1.0 { -3.0 } else { 0.0 });
    pond.water = |at| (at.x > 1.0).then_some(-0.1);
    let mut body = Body::new(Vec3::ZERO);
    pond.walk(&mut body, Vec2::X * 3.0, 240);
    assert_eq!(body.footing, Footing::Water);
    let line = -0.1 - Gait::default().wade;
    assert!((body.at.y - line).abs() < 0.05, "{body:?}");
    let speed = body.velocity.x;
    assert!((speed - 3.0 * Gait::default().swim).abs() < 0.05, "{speed}");
    let mut brook = World::of(|_| -0.4);
    brook.water = |_| Some(0.0);
    let mut body = Body::new(Vec3::new(0.0, -0.4, 0.0));
    brook.walk(&mut body, Vec2::X * 3.0, 30);
    assert_eq!(body.footing, Footing::Ground);
}

#[test]
fn it_swims_in_water_just_deeper_than_it_wades_however_it_got_there() {
    let Gait { wade, swim, .. } = Gait::default();
    for depth in [0.81, 0.9, 1.1, 1.19, 1.21, 1.25] {
        let mut world = World::of(|_| -depth);
        world.water = |_| Some(0.0);
        for (high, footing) in [
            (-depth, Footing::Ground),
            (1.0, Footing::Air),
            (-wade, Footing::Water),
        ] {
            let mut body = Body::new(Vec3::Y * high);
            body.footing = footing;
            world.walk(&mut body, Vec2::X * 3.0, 60);
            for _ in 0..240 {
                world.tick(&mut body, Vec2::X * 3.0, false);
                assert_eq!(body.footing, Footing::Water, "{depth} {high} {body:?}");
            }
            let slow = (body.velocity.x - 3.0 * swim).abs() < 1e-3;
            let floats = (body.at.y + wade).abs() < 1e-2;
            assert!(slow && floats, "{depth} {high} {body:?}");
        }
    }
}

#[test]
fn it_swims_from_wading_depth_down_any_beach_and_walks_out_again() {
    let Gait { wade, radius, .. } = Gait::default();
    for slope in [0.02, 0.05, 0.08, 0.12, 0.2, 0.5] {
        let mut beach = World::of(|at| -slope * at.x);
        beach.water = |_| Some(0.0);
        let mut body = Body::new(Vec3::ZERO);
        for (speed, far) in [(3.0, 2.0 / slope), (-3.0, 0.3 / slope)] {
            while (far - body.at.x) * speed > 0.0 {
                beach.tick(&mut body, Vec2::X * speed, false);
                let over = slope * body.at.x - wade;
                if over.abs() > 0.1 + slope * radius {
                    let swims = body.footing == Footing::Water;
                    assert_eq!(swims, over > 0.0, "{slope} {body:?}");
                }
            }
        }
    }
}

#[test]
fn it_walks_down_steps_without_leaving_the_ground_and_falls_off_a_cliff() {
    let stairs = World::of(|at| -0.3 * at.x.floor());
    let mut body = Body::new(Vec3::new(0.5, 0.0, 0.0));
    for _ in 0..120 {
        stairs.tick(&mut body, Vec2::X * 3.0, false);
        assert_eq!(body.footing, Footing::Ground);
    }
    let cliff = World::of(ledge(-4.0));
    let mut body = Body::new(Vec3::ZERO);
    cliff.walk(&mut body, Vec2::X * 3.0, 40);
    assert_eq!(body.footing, Footing::Air);
    cliff.walk(&mut body, Vec2::X * 3.0, 90);
    assert!((body.at.y + 4.0).abs() < 1e-4, "{body:?}");
}

#[test]
fn it_walks_back_from_the_edge_of_a_cliff() {
    for drop in [-0.4, -0.5, -1.0, -4.0] {
        let world = World::of(ledge(drop));
        let mut held = 0;
        for ticks in 0..30 {
            let mut body = Body::new(Vec3::ZERO);
            let mut walk = |speed: f32, ticks: usize| {
                world.walk(&mut body, Vec2::X * speed, ticks);
                body
            };
            walk(3.0, ticks);
            let still = walk(0.0, 20);
            if still.at.x <= 1.0 || still.at.y < 0.0 {
                continue;
            }
            held += 1;
            let back = walk(-3.0, 60);
            assert!(back.at.x < -1.0 && back.at.y == 0.0, "{still:?} {back:?}");
        }
        assert!(held > 0, "{drop}");
    }
}

#[test]
fn it_walks_off_a_lowbeside_a_wall_and_is_not_pushed_into_either() {
    let radius = Gait::default().radius;
    for (gap, falls) in [(0.45, false), (0.7, true)] {
        let block = |x: f32, half: f32, high: f32| {
            let half = Vec2::new(half, 3.0);
            Solid::block(Vec2::new(x, 0.0), half, Vec2::X, [0.0, high])
        };
        let (low, tall) = (block(-1.0, 1.0, 1.0), block(gap + 0.5, 0.5, 5.0));
        for solids in [vec![low, tall], vec![tall, low]] {
            let world = World::of(flat).with(solids);
            let mut body = Body::new(Vec3::new(-1.0, 1.0, 0.0));
            for _ in 0..120 {
                let before = body.at.x;
                world.tick(&mut body, Vec2::X * 3.0, false);
                assert!((body.at.x - before).abs() < 0.053, "{before} {body:?}");
                assert!(tall.gap(over(&body)).0 > radius - 3e-3, "{body:?}");
                let clear = low.gap(over(&body)).0 > radius - 3e-3;
                assert!(clear || body.at.y >= 1.0, "{body:?}");
            }
            assert_eq!(body.footing, Footing::Ground);
            assert_eq!(body.at.y < 0.5, falls, "{body:?}");
        }
    }
}

#[test]
fn ground_raised_over_its_feet_lifts_it_out_or_lets_it_leave() {
    let world = World::of(|at| if at.x.abs() < 0.5 { 1.0 } else { 0.0 });
    let mut body = Body::new(Vec3::new(0.3, 0.0, 0.0));
    world.walk(&mut body, Vec2::X * 3.0, 60);
    assert!(body.at.x > 0.7, "{body:?}");
}

#[test]
fn broken_numbers_never_reach_the_body() {
    let mut world = World::of(|at| if at.x > 1.0 { f32::NAN } else { 0.0 });
    world.solids = vec![
        Solid::post(Vec2::splat(f32::NAN), 1.0, [0.0, 1.0]),
        Solid::post(Vec2::ZERO, f32::INFINITY, [0.0, 1.0]),
    ];
    let mut body = Body::new(Vec3::ZERO);
    for velocity in [
        Vec2::X * 3.0,
        Vec2::splat(f32::NAN),
        Vec2::splat(f32::INFINITY),
    ] {
        world.walk(&mut body, velocity, 60);
        assert!(body.at.is_finite() && body.velocity.is_finite(), "{body:?}");
    }
    let before = body;
    world.dt = f32::NAN;
    world.tick(&mut body, Vec2::ZERO, false);
    assert_eq!(body, before);
}

#[test]
fn a_jump_under_a_deck_stops_at_it_and_is_never_pushed_aside() {
    let deck = Solid::block(Vec2::ZERO, Vec2::new(2.0, 1.0), Vec2::X, [1.6, 1.8]);
    let wall = Solid::block(
        Vec2::new(0.0, 1.1),
        Vec2::new(2.0, 0.1),
        Vec2::X,
        [0.0, 3.0],
    );
    let gait = Gait::default();
    for solids in [vec![deck], vec![deck, wall], vec![wall, deck]] {
        let world = World::of(flat).with(solids);
        for start in [Vec2::ZERO, Vec2::new(1.9, 0.0), Vec2::new(0.3, 0.7)] {
            let mut body = Body::new(Vec3::new(start.x, 0.0, start.y));
            let mut highest = 0.0_f32;
            for tick in 0..90 {
                world.tick(&mut body, Vec2::ZERO, tick % 30 == 0);
                assert_eq!(over(&body), start, "{body:?}");
                highest = highest.max(body.at.y);
            }
            assert!((highest + gait.height - 1.6).abs() < 2e-3, "{highest}");
            assert_eq!(body.footing, Footing::Ground);
        }
    }
}

#[test]
fn a_running_jump_under_a_deck_stays_on_its_side_of_a_wall() {
    let deck = Solid::block(Vec2::ZERO, Vec2::new(3.0, 1.0), Vec2::X, [1.6, 1.8]);
    let wall = Solid::block(
        Vec2::new(0.0, 1.1),
        Vec2::new(3.0, 0.1),
        Vec2::X,
        [0.0, 3.0],
    );
    let world = World::of(flat).with(vec![deck, wall]);
    let mut body = Body::new(Vec3::new(-2.0, 0.0, 0.6));
    let mut before = body.at.x;
    for _ in 0..60 {
        world.tick(&mut body, Vec2::new(3.0, 1.0), true);
        assert!(body.at.x >= before && body.at.x - before < 0.06, "{body:?}");
        assert!(body.at.z > 0.55 && body.at.z < 0.73, "{body:?}");
        before = body.at.x;
    }
    assert!(body.at.x > 0.5, "{body:?}");
}

#[test]
fn a_deck_with_no_room_over_a_ledge_or_raised_ground_does_not_throw_it() {
    let deck = Solid::block(Vec2::new(2.0, 0.0), Vec2::splat(1.5), Vec2::X, [1.5, 1.7]);
    let world = World::of(ledge(0.3)).with(vec![deck]);
    let mut body = Body::new(Vec3::ZERO);
    world.walk(&mut body, Vec2::X * 3.0, 60);
    assert!(body.at.x > 0.6 && body.at.x < 1.0, "{body:?}");
    assert_eq!((body.at.y, body.at.z), (0.0, 0.0));
    let lifted = World::of(|_| 0.3).with(vec![deck]);
    let mut body = Body::new(Vec3::new(2.0, 0.0, 0.2));
    lifted.walk(&mut body, Vec2::ZERO, 30);
    assert_eq!(body.at, Vec3::new(2.0, 0.3, 0.2));
    lifted.tick(&mut body, Vec2::ZERO, true);
    assert_eq!(body.at, Vec3::new(2.0, 0.3, 0.2));
    lifted.walk(&mut body, Vec2::X * 3.0, 90);
    assert!(body.at.x > 4.0, "{body:?}");
}

#[test]
fn a_ledge_with_no_head_room_does_not_lift_it_and_lets_it_leave() {
    let half = Vec2::new(1.0, 3.0);
    let lid = Solid::block(Vec2::X * 0.8, half, Vec2::X, [1.5, 1.7]);
    let low = Solid::block(Vec2::X * 1.1, half, Vec2::X, [-1.0, 0.3]);
    let ledge = World::of(|at| if at.x > 0.1 { 0.3 } else { 0.0 }).with(vec![lid]);
    let boxed = World::of(flat).with(vec![lid, low]);
    for world in [ledge, boxed] {
        for footing in [Footing::Ground, Footing::Air] {
            let mut body = Body::new(Vec3::ZERO);
            body.footing = footing;
            world.walk(&mut body, Vec2::X * 3.0, 30);
            assert!(body.at.y == 0.0 && body.at.x < 0.1, "{body:?}");
            world.tick(&mut body, Vec2::ZERO, true);
            world.walk(&mut body, Vec2::ZERO, 30);
            assert!(body.at.y == 0.0, "{body:?}");
            world.walk(&mut body, Vec2::X * -3.0, 60);
            assert!(body.at.x < -1.0 && body.at.y == 0.0, "{body:?}");
        }
    }
}

#[test]
fn a_swimmer_comes_up_under_a_dock_and_stays_there() {
    let dock = Solid::block(Vec2::ZERO, Vec2::splat(2.0), Vec2::X, [0.2, 0.4]);
    let mut world = World::of(|_| -5.0).with(vec![dock]);
    world.water = |_| Some(0.0);
    let mut body = Body::new(Vec3::new(0.5, -3.0, 0.5));
    body.footing = Footing::Water;
    world.walk(&mut body, Vec2::ZERO, 240);
    assert_eq!(over(&body), Vec2::splat(0.5));
    assert!(body.at.y + Gait::default().height < 0.202, "{body:?}");
    world.walk(&mut body, Vec2::X * 3.0, 240);
    assert!(body.at.x > 3.0, "{body:?}");
}

#[test]
fn it_slides_along_a_cliff_at_any_angle() {
    let diagonal = World::of(|at| if at.x + at.y > 1.0 { 3.0 } else { 0.0 });
    for wish in [Vec2::new(3.0, 0.0), Vec2::new(3.0, 1.0)] {
        let mut body = Body::new(Vec3::ZERO);
        diagonal.walk(&mut body, wish, 60);
        let first = over(&body);
        diagonal.walk(&mut body, wish, 120);
        let along = Vec2::new(1.0, -1.0).normalize();
        let slid = (over(&body) - first).dot(along);
        assert!(slid > 0.8 * 2.0 * wish.dot(along), "{wish} {slid}");
        assert!(body.at.y.abs() < 1e-6, "{body:?}");
    }
    for way in [
        (1.0, 0.1),
        (0.9, 0.4),
        (-0.3, 1.0),
        (-0.8, -0.5),
        (0.2, -1.0),
    ] {
        let way = Vec2::from(way).normalize();
        let world = World::of(cliff(way, 1.0));
        for along in [way.perp(), -way.perp()] {
            let mut body = Body::new(Vec3::ZERO);
            world.walk(&mut body, (way + along) * 2.0, 240);
            assert!(over(&body).dot(along) > 6.0, "{way} {along} {body:?}");
            assert!(over(&body).dot(way) < 0.8 && body.at.y == 0.0, "{body:?}");
        }
    }
}

#[test]
fn it_slides_round_the_inside_of_a_pit() {
    let pit = World::of(|at| if at.length() > 3.0 { 3.0 } else { 0.0 });
    let mut body = Body::new(Vec3::new(-2.5, 0.0, 0.3));
    pit.walk(&mut body, Vec2::Y * 3.0, 180);
    assert!(body.at.z > 2.6 && body.at.x.abs() < 0.6, "{body:?}");
}

#[test]
fn it_follows_a_bend_of_boxes_and_never_enters_one() {
    let turned = Vec2::new(0.866, 0.5);
    let world = World::of(flat).with(vec![
        Solid::block(
            Vec2::new(0.0, -0.5),
            Vec2::new(2.0, 0.1),
            Vec2::X,
            [0.8, 3.0],
        ),
        Solid::block(Vec2::new(3.6, 0.4), Vec2::new(2.0, 0.1), turned, [0.8, 3.0]),
    ]);
    let mut body = Body::new(Vec3::ZERO);
    for _ in 0..90 {
        world.tick(&mut body, Vec2::new(3.0, -1.0), false);
        for solid in &world.solids {
            let (gap, _) = solid.gap(over(&body));
            assert!(gap > Gait::default().radius - 3e-3, "{gap} {body:?}");
        }
    }
    assert!(body.at.x > 2.8 && body.at.z > 0.2, "{body:?}");
}

#[test]
fn a_jump_just_before_a_small_ledge_is_kept() {
    for height in [0.15, 0.2, 0.25, 0.3, 0.35] {
        let world = World::of(ledge(height));
        for start in 0..60_u8 {
            let mut body = Body::new(Vec3::new(f32::from(start) * 0.02, 0.0, 0.0));
            if start >= 50 {
                body.at.y = height;
            }
            let mut highest = 0.0_f32;
            for tick in 0..60 {
                world.tick(&mut body, Vec2::X * 3.0, tick == 5);
                highest = highest.max(body.at.y);
            }
            assert!(highest > 1.1, "{height} {start} {highest}");
            assert_eq!(body.footing, Footing::Ground);
        }
    }
}

#[test]
fn no_accepted_tick_walks_through_a_thin_fence() {
    let fence = Solid::block(
        Vec2::new(2.0, 0.0),
        Vec2::new(0.05, 9.0),
        Vec2::X,
        [0.0, 2.0],
    );
    for dt in [TICK, 0.05, 0.1] {
        for speed in [3.0, 3.7, 8.0, 40.0, 1e6, 1e18] {
            for start in 0..50_u8 {
                let mut world = World::of(flat).with(vec![fence]);
                world.dt = dt;
                let mut body = Body::new(Vec3::new(f32::from(start) * 0.02, 0.0, 0.0));
                body.velocity.x = speed;
                world.walk(&mut body, Vec2::X * speed, 60);
                assert!(body.at.x < 1.68 && body.at.x > 1.4, "{dt} {speed} {body:?}");
            }
        }
    }
}

#[test]
fn ground_that_is_not_finite_leaves_it_where_it_is() {
    let broken: [fn(Vec2) -> f32; 3] = [|_| f32::NAN, |_| f32::INFINITY, |_| f32::NEG_INFINITY];
    for ground in broken {
        let world = World::of(ground);
        for footing in [Footing::Ground, Footing::Air, Footing::Water] {
            let mut body = Body::new(Vec3::new(0.0, 2.0, 0.0));
            body.footing = footing;
            world.walk(&mut body, Vec2::ZERO, 60);
            assert_eq!(body.at, Vec3::new(0.0, 2.0, 0.0));
        }
    }
    let hole = World::of(|at| if at.length() < 1.0 { f32::NAN } else { 0.0 });
    let mut body = Body::new(Vec3::ZERO);
    hole.walk(&mut body, Vec2::X * 3.0, 60);
    assert!(body.at.x > 2.0 && body.at.y == 0.0, "{body:?}");
}
