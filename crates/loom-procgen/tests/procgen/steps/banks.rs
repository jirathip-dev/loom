use super::edges::{Field, over};
use super::walk;
use glam::{Vec2, Vec3};
use loom_core::{Body, Footing, Gait, Wish};
use loom_procgen::Steps;
use loom_streams::{Seed, StreamName, Streams};

const BANKS: Steps = Steps {
    tile: 1.0,
    soft: 0.2,
};
const CORNER: Vec2 = Vec2::new(2.0, 43.0);
const TURNS: [Vec2; 4] = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y];
const GAIT: Gait = Gait {
    radius: 0.24,
    height: 1.2,
    step: 0.3,
    gravity: 19.0,
    jump: 5.9,
    grip: 30.0,
    air_grip: 11.0,
    wade: 0.72,
    swim: 0.5,
};

type Ground<'a> = &'a dyn Fn(Vec2) -> f32;

fn ways() -> impl Iterator<Item = Vec2> {
    (0..8_u8).map(|i| Vec2::from_angle(f32::from(i) * std::f32::consts::FRAC_PI_4))
}

fn corner([left, right, low]: [f32; 3], turn: Vec2) -> impl Fn(Vec2) -> f32 {
    let levels = [[left, right], [low, low]];
    let level = move |[x, z]: [i32; 2]| levels[usize::from(z >= 43)][usize::from(x >= 2)];
    let back = Vec2::new(turn.x, -turn.y);
    move |at| BANKS.height(level, CORNER + back.rotate(at - CORNER))
}

fn dropped(ground: Ground, at: Vec2, high: f32) -> Body {
    let mut body = Body::new(Vec3::new(at.x, ground(at) + high, at.y));
    body.footing = Footing::Air;
    body
}

fn walked(ground: Ground, dt: f32, mut body: Body, velocity: Vec2, ticks: u8) -> Body {
    let jump = false;
    walk(
        &mut body,
        ground,
        Wish { velocity, jump },
        (&GAIT, dt),
        ticks,
    );
    body
}

#[test]
fn bug_341_a_body_on_a_steep_bank_beside_a_cliff_walks_down_it_and_never_up() {
    for turn in TURNS {
        let ground = corner([1.5, 1.0, -1.0], turn);
        let at = CORNER + turn.rotate(Vec2::new(1.950_000_8, 42.954_55) - CORNER);
        let mut body = Body::new(Vec3::new(at.x, 0.658_477_4, at.y));
        body.stood = 0.563_142_66;
        for way in ways() {
            let after = walked(&ground, 1.0 / 60.0, body, turn.rotate(way) * 3.7, 40);
            assert!(after.at.y < body.at.y + 1e-3, "{turn} {way} {after:?}");
            let down = over(&after).distance(at) > 1.0 && after.at.y < -0.9;
            assert!(down || way.y < 0.5, "{turn} {way} {after:?}");
        }
    }
}

#[test]
fn bug_341_a_walk_straight_down_a_bank_goes_straight_down_at_any_tick() {
    let banks = [
        [3.0, 0.6, 0.0],
        [1.5, 1.5, -1.0],
        [1.5, 1.0, -1.0],
        [1.0, 1.0, 0.0],
        [9.0, 1.0, 0.0],
    ];
    let paces = [(30, 1.5), (60, 3.7), (90, 3.7), (120, 3.7), (120, 8.0)];
    for (levels, turn) in banks
        .into_iter()
        .flat_map(|bank| TURNS.map(|turn| (bank, turn)))
    {
        let ground = corner(levels, turn);
        for (first, (ticks, speed)) in (0..).zip(paces) {
            let dt = f32::from(ticks).recip();
            let grid = (first..15 * 21_u16).step_by(4).map(|i| {
                let (x, z) = (f32::from(i % 15), f32::from(i / 15));
                Vec2::new(x * 0.06 - 0.5, z * 0.02 - 0.2)
            });
            for off in grid.chain([Vec2::new(-0.17, 0.01), Vec2::new(-0.2, 0.02)]) {
                let body = dropped(&ground, CORNER + turn.rotate(off), 0.4);
                let still = walked(&ground, dt, body, Vec2::ZERO, 2 * ticks);
                let after = walked(&ground, dt, still, turn.perp() * speed, ticks);
                let gone = over(&after) - over(&still);
                let straight = gone.dot(turn.perp()) > speed * 0.6 && gone.dot(turn).abs() < 0.01;
                assert!(
                    straight,
                    "{levels:?} {turn} {ticks} {speed} {still:?} {after:?}"
                );
            }
        }
    }
}

#[test]
fn bug_341_wherever_a_body_comes_to_rest_it_can_leave_but_from_a_hole() {
    let mut streams = Streams::new(Seed(341));
    let stream = streams.of(StreamName("banks"));
    let (mut rests, mut holes) = (0, 0);
    let paces = [(1.0 / 60.0, 3.7), (1.0 / 30.0, 1.5), (1.0 / 60.0, 8.0)];
    for (dt, speed) in paces.map(|pace| [pace; 50]).concat() {
        let field = Field::draw(stream, &[-1.0, 0.0, 0.25, 0.5, 1.0, 1.5, 3.0]);
        let ground = |at: Vec2| BANKS.height(|tile| field.level(tile), at);
        for _ in 0..60 {
            let at = Vec2::new(stream.unit(), stream.unit()) * 5.0 + 1.0;
            let body = dropped(&ground, at, stream.unit());
            let velocity = Vec2::new(stream.unit(), stream.unit()) * 6.0 - 3.0;
            let landed = walked(&ground, dt, body, velocity, 40);
            let still = walked(&ground, dt, landed, Vec2::ZERO, 90);
            assert_eq!(still, walked(&ground, dt, still, Vec2::ZERO, 1));
            let [x, z] = BANKS.tile_at(over(&still));
            let most = field.level([x, z]) + GAIT.step;
            let beside = [[x + 1, z], [x - 1, z], [x, z + 1], [x, z - 1]];
            if beside.iter().all(|tile| field.level(*tile) > most) {
                holes += 1;
                continue;
            }
            rests += 1;
            let leaves = |way: Vec2| {
                let gone = walked(&ground, dt, still, way * speed, 40);
                over(&gone).distance(over(&still)) > 0.5
            };
            assert!(ways().any(leaves), "{still:?} {dt} {speed} {field:?}");
        }
    }
    assert!(rests > 6_000 && holes > 150, "{rests} {holes}");
}

fn foot(shape: [f32; 3], soft: f32, turn: Vec2) -> impl Fn(Vec2) -> f32 {
    let [left, right, side] = shape;
    let levels = [[left, right], [side, 0.0]];
    let level = move |[x, z]: [i32; 2]| levels[usize::from(z >= 43)][usize::from(x >= 2)];
    let back = Vec2::new(turn.x, -turn.y);
    let steps = Steps { soft, ..BANKS };
    move |at| steps.height(level, CORNER + back.rotate(at - CORNER))
}

#[test]
fn bug_345_from_the_foot_of_a_wall_a_body_walks_away_the_way_it_wishes() {
    let shapes = [
        ([1.0, 1.0, 0.0], Vec2::Y, 0.01),
        ([1.0, 2.0, 0.0], Vec2::Y, 0.25),
        ([2.0, 1.0, 1.0], Vec2::ONE, 0.01),
    ];
    let paces = [(60, 3.0), (30, 0.5), (120, 8.0)];
    let sizes = [0.5, 1.0, 2.0, 3.0].map(|high| [(high, 0.1), (high, 0.2)]);
    for ((high, soft), turn) in sizes
        .into_iter()
        .flatten()
        .flat_map(|size| TURNS.map(|turn| (size, turn)))
    {
        for (shape, away, into_the_right) in shapes {
            let ground = foot(shape.map(|level| level * high), soft, turn);
            for (off, lands) in (2..13_u8).flat_map(|i| [(i, true), (i, false)]) {
                let at = CORNER + turn.rotate(away * f32::from(off) * 0.02);
                let mut body = Body::new(Vec3::new(at.x, 0.0, at.y));
                if lands {
                    body = dropped(&ground, at, 0.4);
                }
                let still = walked(&ground, 1.0 / 60.0, body, Vec2::ZERO, 60);
                let most = still.at.y + GAIT.step + 1e-3;
                for ((ticks, speed), angle) in paces
                    .into_iter()
                    .flat_map(|pace| [0.0, 0.4, -0.4, 0.75, -0.75].map(|angle| (pace, angle)))
                {
                    let way = turn.rotate(Vec2::from_angle(angle).rotate(away.normalize()));
                    let dt = f32::from(ticks).recip();
                    let after = walked(&ground, dt, still, way * speed, ticks);
                    let gone = over(&after) - over(&still);
                    let slides = if angle < 0.0 { into_the_right } else { 0.01 };
                    let straight = gone.perp_dot(way).abs() < slides;
                    assert!(
                        straight && gone.dot(way) > speed * 0.6 && after.at.y < most,
                        "{high} {soft} {shape:?} {turn} {speed} {angle} {still:?} {after:?}"
                    );
                }
            }
        }
    }
}
