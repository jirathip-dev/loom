use crate::cases::Cases;
use glam::{DVec2, DVec3, Vec2, Vec3, Vec3Swizzles as _};
use loom_core::{Around, Body, Footing, Gait, Solid, Wish};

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

#[test]
fn a_gap_is_the_way_from_the_nearest_side_of_a_rounded_box() {
    let mut cases = Cases::new(208);
    for _ in 0..4_000 {
        let mut quarters = |least: i8| {
            let mut one = || f32::from(cases.below(9)) * 0.25;
            Vec2::new(one(), one()) + f32::from(least)
        };
        let (half, centre, own) = (quarters(0), quarters(-1), quarters(-1));
        let (round, along) = (cases.pick(&[0.0, 0.25]), cases.pick(&[Vec2::X, Vec2::Y]));
        let solid = Solid {
            round,
            along,
            ..Solid::block(centre, half, along, [0.0, 1.0])
        };
        let own = own + along.y / 16.0;
        let past = own - own.clamp(-half, half);
        let sides = [
            (half.y - own.y, Vec2::Y),
            (half.y + own.y, Vec2::NEG_Y),
            (half.x - own.x, Vec2::X),
            (half.x + own.x, Vec2::NEG_X),
        ];
        let (far, out) = if past == Vec2::ZERO {
            let (depth, out) = sides
                .into_iter()
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            (-depth, out)
        } else {
            (past.length(), past.normalize())
        };
        let turned = |v: Vec2| along * v.x + along.perp() * v.y;
        let (gap, way) = solid.gap(centre + turned(own));
        assert!(
            (gap - far + round).abs() < 1e-6 && way.distance(turned(out)) < 1e-6,
            "{own} {solid:?}"
        );
    }
}

fn on_flat(solids: &[Solid]) -> Around<'_> {
    Around {
        ground: &|_| 0.0,
        water: &|_| None,
        solids,
    }
}

fn after(mut body: Body, velocity: Vec2, solids: &[Solid], dt: f32) -> Body {
    let jump = velocity == Vec2::Y;
    body.step(
        Wish { velocity, jump },
        &Gait::default(),
        &on_flat(solids),
        dt,
    );
    body
}

#[test]
fn a_broken_solid_and_a_step_of_no_time_are_as_if_never_there() {
    let whole = Solid::block(Vec2::X, Vec2::splat(0.2), Vec2::X, [0.0, 1.0]);
    let broken: [fn(&mut Solid); 5] = [
        |solid| solid.centre = Vec2::NAN,
        |solid| solid.half = Vec2::INFINITY,
        |solid| solid.along = Vec2::NAN,
        |solid| solid.round = f32::INFINITY,
        |solid| solid.low = 1.1,
    ];
    let walked = |solids: &[Solid]| {
        let mut body = Body::new(Vec3::ZERO);
        for _ in 0..20 {
            body = after(body, Vec2::new(3.0, 0.5), solids, 0.05);
            for dt in [0.0, -1.0, f32::NAN, f32::INFINITY] {
                assert_eq!(after(body, Vec2::Y, solids, dt), body, "{dt}");
            }
        }
        body
    };
    let free = walked(&[]);
    assert!(free.at.x > 2.0 && walked(&[whole]).at.x < free.at.x);
    for by in broken {
        let mut solid = whole;
        by(&mut solid);
        assert_eq!(walked(&[solid]), free, "{solid:?}");
    }
    for velocity in [Vec2::NAN, Vec2::INFINITY] {
        let still = after(free, Vec2::ZERO, &[], 0.1);
        assert_eq!(after(free, velocity, &[], 0.1), still);
    }
    let lost = after(Body::new(Vec3::splat(f32::NAN)), Vec2::Y, &[], 0.1);
    assert_eq!(lost.velocity, Vec3::ZERO);
}

#[test]
fn a_head_that_only_touches_a_deck_keeps_its_rise() {
    let deck = Solid::block(Vec2::ZERO, Vec2::ONE, Vec2::X, [1.625, 2.0]);
    let (mut body, mut gait) = (Body::new(Vec3::ZERO), Gait::default());
    (gait.gravity, gait.jump, gait.height) = (0.0, 2.0, 1.5);
    let up = Wish {
        velocity: Vec2::ZERO,
        jump: true,
    };
    body.step(up, &gait, &on_flat(&[deck]), 0.0625);
    assert_eq!((body.at.y, body.velocity.y), (0.125, 2.0));
}

struct Plain {
    at: DVec3,
    velocity: DVec3,
    footing: Footing,
}

impl Plain {
    fn part(&mut self, wish: DVec2, jump: bool, gait: &Gait, water: Option<f64>, dt: f64) {
        let of = f64::from;
        let (share, grip) = match self.footing {
            Footing::Ground => (1.0, gait.grip),
            Footing::Air => (1.0, gait.air_grip),
            Footing::Water => (of(gait.swim), gait.air_grip),
        };
        let gap = wish * share - self.velocity.xz();
        let flat = self.velocity.xz() + gap * (of(grip) * dt / gap.length().max(1e-12)).min(1.0);
        let by = flat * dt;
        let by = by * (of(gait.radius) * 0.5 / by.length().max(1e-12)).min(1.0);
        let mut rise = self.velocity.y;
        if jump && self.footing != Footing::Air {
            let wet = self.footing == Footing::Water;
            rise = of(gait.jump) * if wet { 0.8 } else { 1.0 };
            self.footing = Footing::Air;
        }
        let line = water
            .filter(|top| *top > of(gait.wade))
            .map(|top| top - of(gait.wade));
        let mut feet = self.at.y;
        match (self.footing, line) {
            (Footing::Ground, None) => rise = 0.0,
            (Footing::Water, Some(line)) => {
                rise += ((line - feet) * 30.0 - rise * 9.0) * dt;
                feet += rise * dt;
            }
            (_, line) => {
                rise -= of(gait.gravity) * dt;
                feet += rise * dt;
                self.footing = Footing::Air;
                if let Some(line) = line.filter(|line| feet <= *line && rise <= 0.0) {
                    feet = feet.max(line - of(gait.wade) * 0.5);
                    (rise, self.footing) = (rise / 4.0, Footing::Water);
                }
            }
        }
        if feet <= 0.0 && (self.footing != Footing::Air || rise <= 0.0) {
            rise = 0.0;
            self.footing = line.map_or(Footing::Ground, |_| Footing::Water);
        }
        self.at = DVec3::new(self.at.x + by.x, feet.max(0.0), self.at.z + by.y);
        self.velocity = DVec3::new(by.x / dt, rise, by.y / dt);
    }
}

fn any_gait(cases: &mut Cases) -> Gait {
    Gait {
        radius: cases.pick(&[0.2, 0.28, 0.5]),
        gravity: real(cases, 5.0, 30.0),
        jump: real(cases, 2.0, 9.0),
        grip: real(cases, 5.0, 60.0),
        air_grip: real(cases, 1.0, 20.0),
        wade: real(cases, 0.3, 1.0),
        swim: real(cases, 0.2, 0.9),
        ..Gait::default()
    }
}

fn plainly(body: &Body, wish: Wish, gait: &Gait, water: Option<f32>, dt: f32) -> Plain {
    let mut plain = Plain {
        at: body.at.as_dvec3(),
        velocity: body.velocity.as_dvec3(),
        footing: body.footing,
    };
    let fastest = wish.velocity.length().max(body.velocity.xz().length());
    let long = f64::from(dt).min(0.1);
    let parts = f64::from(fastest) * long / (f64::from(gait.radius) * 0.5);
    let parts = parts.ceil().max(1.0);
    let (wanted, water) = (wish.velocity.as_dvec2(), water.map(f64::from));
    let mut left = parts;
    while left > 0.0 {
        let jump = wish.jump && left >= parts;
        plain.part(wanted, jump, gait, water, long / parts);
        left -= 1.0;
    }
    plain
}

#[test]
fn a_body_in_the_open_moves_as_a_plain_account_of_its_gait_says() {
    let mut cases = Cases::new(209);
    let mut stood = [0; 3];
    for _ in 0..600 {
        let gait = any_gait(&mut cases);
        let water = cases.pick(&[None, Some(0.25), Some(1.2), Some(3.0), Some(gait.wade)]);
        let around = Around {
            water: &|_| water,
            ..on_flat(&[])
        };
        let (height, footing) = cases.pick(&[
            (0.0, Footing::Ground),
            (0.0, Footing::Ground),
            (4.0, Footing::Air),
        ]);
        let mut body = Body::new(Vec3::Y * height);
        body.footing = footing;
        let mut velocity = Vec2::ZERO;
        for tick in 0..60 {
            if tick % 12 == 0 {
                velocity = way(&mut cases) * real(&mut cases, 0.0, 13.7);
            }
            let jump = cases.below(9) == 0;
            let dt = cases.pick(&[1.0 / 60.0, 0.05, 0.1, 0.3]);
            let wish = Wish { velocity, jump };
            let plain = plainly(&body, wish, &gait, water, dt);
            body.step(wish, &gait, &around, dt);
            assert_eq!(body.footing, plain.footing, "{body:?} {}", plain.at);
            let off = (body.at.as_dvec3() - plain.at).length();
            let faster = (body.velocity.as_dvec3() - plain.velocity).length();
            assert!(off < 1e-4 && faster < 1e-2, "{off} {faster} {body:?}");
            let kinds = [Footing::Ground, Footing::Air, Footing::Water];
            stood[kinds.iter().position(|kind| *kind == body.footing).unwrap()] += 1;
        }
    }
    assert!(stood.iter().all(|ticks| *ticks > 5_000), "{stood:?}");
}
