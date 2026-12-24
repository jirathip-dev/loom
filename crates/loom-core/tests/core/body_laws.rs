use crate::cases::Cases;
use glam::{Vec2, Vec3};
use loom_core::{Around, Body, Gait, Solid, Wish};

const SLACK: f32 = 4e-3;

fn real(cases: &mut Cases, low: f32, high: f32) -> f32 {
    low + (high - low) * f32::from(cases.below(1_000)) / 999.0
}

fn way(cases: &mut Cases) -> Vec2 {
    let at = Vec2::new(real(cases, -1.0, 1.0), real(cases, -1.0, 1.0));
    at.normalize_or(Vec2::X)
}

fn thing(cases: &mut Cases) -> Solid {
    let centre = way(cases) * real(cases, 0.8, 3.0);
    let tall = if cases.below(2) == 0 {
        [cases.pick(&[-1.0, 0.6, 1.5, 1.7, 2.0]), 50.0]
    } else {
        [-1.0, real(cases, 0.1, 1.6)]
    };
    if cases.below(2) == 0 {
        Solid::post(centre, real(cases, 0.02, 0.6), tall)
    } else {
        let half = Vec2::new(real(cases, 0.02, 1.0), real(cases, 0.02, 0.5));
        Solid::block(centre, half, way(cases), tall)
    }
}

fn apart(body: &Body, gait: &Gait, solid: &Solid, slack: f32) -> bool {
    let (gap, _) = solid.gap(Vec2::new(body.at.x, body.at.z));
    gap > gait.radius - slack
        || solid.low > body.at.y + gait.height - slack
        || solid.high < body.at.y + slack
}

fn roams(cases: &mut Cases, around: &Around, dt: f32, check: impl Fn(&Body)) -> bool {
    let gait = Gait::default();
    let clear = |body: &Body, slack: f32| {
        let mut solids = around.solids.iter();
        solids.all(|solid| apart(body, &gait, solid, slack))
    };
    let mut body = Body::new(Vec3::Y * (around.ground)(Vec2::ZERO));
    if !clear(&body, 0.0) {
        return false;
    }
    let flat = |of: Vec3| Vec2::new(of.x, of.z);
    let mut velocity = Vec2::ZERO;
    for tick in 0..200 {
        if tick % 20 == 0 {
            velocity = way(cases) * real(cases, 0.0, 8.0);
        }
        let jump = cases.below(10) == 0;
        let before = body;
        body.step(Wish { velocity, jump }, &gait, around, dt);
        let solids = around.solids;
        assert!(clear(&body, SLACK), "{before:?} {body:?} {solids:?}");
        let sunk = (around.ground)(flat(body.at)) - body.at.y;
        assert!(sunk < 1e-4, "{before:?} {body:?}");
        let far = flat(body.at).distance(flat(before.at));
        let fastest = velocity.length().max(flat(before.velocity).length());
        assert!(far < fastest * dt + SLACK, "{before:?} {body:?} {solids:?}");
        check(&body);
    }
    true
}

#[test]
fn a_body_that_starts_clear_never_enters_a_solid_or_a_cliff_and_is_never_thrown() {
    let radius = Gait::default().radius;
    let (mut cases, mut runs) = (Cases::new(199), 0);
    while runs < 400 {
        let solids: Vec<Solid> = (0..6).map(|_| thing(&mut cases)).collect();
        let (face, edge) = (way(&mut cases), real(&mut cases, 0.5, 2.5));
        let around = Around {
            ground: &|at| if at.dot(face) > edge { 40.0 } else { 0.0 },
            water: &|_| None,
            solids: &solids,
        };
        let dt = cases.pick(&[1.0 / 60.0, 1.0 / 30.0, 0.1]);
        runs += i32::from(roams(&mut cases, &around, dt, |body| {
            let at = Vec2::new(body.at.x, body.at.z);
            assert!(body.at.y >= 0.0 && body.at.y < 6.0, "{body:?}");
            assert!(at.dot(face) < edge - radius * 0.9, "{body:?}");
        }));
    }
}

struct Bump {
    centre: Vec2,
    radius: f32,
    height: f32,
    soft: bool,
}

impl Bump {
    fn of(cases: &mut Cases) -> Self {
        Self {
            centre: way(cases) * real(cases, 0.0, 3.0),
            radius: real(cases, 0.05, 1.0),
            height: cases.pick(&[-1.2, -0.5, 0.15, 0.3, 0.35, 0.6]),
            soft: cases.below(2) == 0,
        }
    }

    fn at(&self, at: Vec2) -> f32 {
        let far = at.distance(self.centre) / self.radius;
        let share = if self.soft { 1.0 - far } else { 1.0 };
        if far < 1.0 { self.height * share } else { 0.0 }
    }
}

fn lid(cases: &mut Cases) -> Solid {
    let centre = way(cases) * real(cases, 0.0, 3.0);
    let half = Vec2::new(real(cases, 0.05, 1.2), real(cases, 0.05, 1.2));
    let (low, high) = cases.pick(&[
        (-2.0, 0.2),
        (-2.0, 0.3),
        (-2.0, 0.7),
        (1.0, 1.2),
        (1.5, 1.7),
        (1.6, 1.8),
        (1.8, 2.0),
    ]);
    Solid::block(centre, half, way(cases), [low, high])
}

#[test]
fn a_body_on_uneven_ground_is_never_lifted_into_a_solid_nor_moved_faster_than_it_goes() {
    let (mut cases, mut runs) = (Cases::new(203), 0);
    while runs < 400 {
        let bumps: Vec<Bump> = (0..8).map(|_| Bump::of(&mut cases)).collect();
        let solids: Vec<Solid> = (0..5).map(|_| lid(&mut cases)).collect();
        let surface = cases.pick(&[None, Some(-0.3), Some(0.2), Some(0.6), Some(1.0)]);
        let around = Around {
            ground: &|at| {
                let heights = bumps.iter().map(|bump| bump.at(at));
                heights.fold(0.0_f32, |a, b| if b.abs() > a.abs() { b } else { a })
            },
            water: &|_| surface,
            solids: &solids,
        };
        runs += i32::from(roams(&mut cases, &around, 1.0 / 60.0, |_| ()));
    }
}
