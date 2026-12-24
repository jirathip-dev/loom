use super::GROUND;
use glam::{Vec2, Vec3};
use loom_core::{Around, Body, Footing, Gait, Seed, StreamName, Streams, Wish};

const SIDE: i32 = 7;
const TICK: f32 = 1.0 / 60.0;
const LEVELS: [f32; 8] = [-1.2, 0.0, 0.0, 0.3, 0.6, 1.2, 1.5, 2.1];

struct Field(Vec<f32>);

impl Field {
    fn level(&self, [x, z]: [i32; 2]) -> f32 {
        let inside = (0..SIDE).contains(&x) && (0..SIDE).contains(&z);
        let at = usize::try_from(z * SIDE + x).ok().filter(|_| inside);
        at.map_or(9.0, |i| self.0[i])
    }

    fn step(&self, body: &mut Body, velocity: Vec2) {
        let ground = |at: Vec2| GROUND.height(|tile| self.level(tile), at);
        let around = Around {
            ground: &ground,
            water: &|_| None,
            solids: &[],
        };
        let jump = false;
        body.step(Wish { velocity, jump }, &Gait::default(), &around, TICK);
    }

    fn walked_to(&self, from: [i32; 2]) -> Vec<[i32; 2]> {
        let mut seen = vec![from];
        let mut next = 0;
        while let Some([x, z]) = seen.get(next).copied() {
            next += 1;
            let most = self.level([x, z]) + Gait::default().step + 0.01;
            for i in 0..9 {
                let tile = [x + i % 3 - 1, z + i / 3 - 1];
                if self.level(tile) <= most && !seen.contains(&tile) {
                    seen.push(tile);
                }
            }
        }
        seen
    }

    fn goes_back(&self, body: &Body) -> bool {
        (0..8_u8).any(|i| {
            let turn = f32::from(i) * std::f32::consts::FRAC_PI_4;
            let mut body = *body;
            body.velocity = Vec3::ZERO;
            (0..40).any(|_| {
                self.step(&mut body, Vec2::from_angle(turn) * 3.0);
                let tile = GROUND.tile_at(over(&body));
                (self.level(tile) - body.stood).abs() < 0.05 && on_the_flat(over(&body))
            })
        })
    }
}

fn level(pick: u32) -> f32 {
    usize::try_from(pick).map_or(0.0, |i| LEVELS[i])
}

fn over(body: &Body) -> Vec2 {
    Vec2::new(body.at.x, body.at.z)
}

fn on_the_flat(at: Vec2) -> bool {
    let off = at - GROUND.centre(GROUND.tile_at(at));
    off.abs().max_element() < 0.5 - GROUND.soft
}

#[test]
fn a_body_stopped_at_any_edge_of_a_plateau_walks_back_onto_it() {
    for height in [0.5_f32, 1.0, 2.0, 4.0] {
        let plateau = |[x, _]: [i32; 2]| if x < 1 { height } else { 0.0 };
        let ground = |at: Vec2| GROUND.height(plateau, at);
        let around = Around {
            ground: &ground,
            water: &|_| None,
            solids: &[],
        };
        let mut held = 0;
        for (speed, ticks) in [(0.5, 170), (3.0, 40)] {
            for stop in 0..ticks {
                let mut body = Body::new(Vec3::new(0.0, height, 0.5));
                let mut walk = |speed: f32, ticks: u8| {
                    for _ in 0..ticks {
                        let velocity = Vec2::X * speed;
                        let jump = false;
                        body.step(Wish { velocity, jump }, &Gait::default(), &around, TICK);
                    }
                    body
                };
                walk(speed, stop);
                let still = walk(0.0, 20);
                let stands = still.footing == Footing::Ground;
                if !stands || still.at.x < 0.97 || still.at.y < height * 0.5 {
                    continue;
                }
                held += 1;
                let back = walk(-3.0, 60);
                assert!(back.at.x < 0.0, "{still:?} {back:?}");
                assert!((back.at.y - height).abs() < 1e-4, "{still:?} {back:?}");
            }
        }
        assert!(held > 5, "{height} {held}");
    }
}

#[test]
fn a_body_put_over_the_edge_of_a_plateau_walks_back_onto_it() {
    let plateau = |[x, _]: [i32; 2]| if x < 1 { 1.0 } else { 0.0 };
    let ground = |at: Vec2| GROUND.height(plateau, at);
    let around = Around {
        ground: &ground,
        water: &|_| None,
        solids: &[],
    };
    for start in 0..=30_u8 {
        let mut body = Body::new(Vec3::new(0.975 + f32::from(start) * 0.005, 1.0, 0.5));
        for _ in 0..120 {
            let velocity = Vec2::X * -3.0;
            let jump = false;
            body.step(Wish { velocity, jump }, &Gait::default(), &around, TICK);
        }
        assert!(body.at.x < 0.0 && body.at.y > 0.999, "{start} {body:?}");
    }
}

#[test]
fn a_walk_over_any_steps_climbs_no_tall_one_and_leaves_no_edge_it_cannot_go_back_from() {
    let mut streams = Streams::new(Seed(199));
    let stream = streams.of(StreamName("edges"));
    let mut held = 0;
    for _ in 0..60 {
        let field = Field((0..SIDE * SIDE).map(|_| level(stream.below(8))).collect());
        let start = [3, 3];
        let reached = field.walked_to(start);
        let at = GROUND.centre(start);
        let mut body = Body::new(Vec3::new(at.x, field.level(start), at.y));
        let mut velocity = Vec2::ZERO;
        for tick in 0..600 {
            if tick % 20 == 0 {
                let way = Vec2::new(stream.unit(), stream.unit()) - 0.5;
                velocity = way.normalize_or(Vec2::X);
            }
            field.step(&mut body, velocity);
            let at = over(&body);
            let tile = GROUND.tile_at(at);
            assert!(!on_the_flat(at) || reached.contains(&tile), "{body:?}");
            let ledge = LEVELS.iter().any(|level| (level - body.stood).abs() < 0.05);
            let hangs = body.at.y > field.level(tile) + 0.7 && body.at.y > body.stood - 0.35;
            if tick % 7 == 0 && body.footing == Footing::Ground && ledge && hangs {
                held += 1;
                assert!(field.goes_back(&body), "{body:?} {:?}", field.0);
            }
        }
    }
    assert!(held > 50, "{held}");
}
