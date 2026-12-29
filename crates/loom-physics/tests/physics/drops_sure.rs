use crate::drops::{NONE, dropped, only, way};
use loom_physics::{Kind, Landing, Piece, Quat, Shape, Vec2, Vec3, World};

const G: Vec3 = Vec3::new(0.0, -9.81, 0.0);
const LONG: f32 = 0.1;
const JUST: f32 = 3e-4;
const SURE: f32 = 5e-5;

struct Scene<'a> {
    world: World,
    ground: &'a dyn Fn(Vec2) -> f32,
    gap: &'a dyn Fn(Vec3) -> f32,
    sure: f32,
}

#[derive(Clone, Copy, Debug)]
struct Throw {
    from: Vec3,
    velocity: Vec3,
    radius: f32,
}

impl Throw {
    fn at(&self, time: f32) -> Vec3 {
        self.from + (self.velocity + G * (time * 0.5)) * time
    }

    fn late(&self, time: f32) -> f32 {
        let gone = self.at(time).distance(self.from);
        gone * gone / (5e5 * self.radius)
    }

    fn touches(&self, scene: &Scene) -> (Option<f32>, f32) {
        let fastest = self.velocity.length() + LONG * 9.81;
        let (mut time, mut least) = (0.0, f32::INFINITY);
        while time < LONG {
            let gap = (scene.gap)(self.at(time)) - self.radius;
            least = least.min(gap);
            if gap <= 0.0 {
                return (Some(time), least);
            }
            time += gap.max(2e-6) / fastest;
        }
        (None, least)
    }

    fn lands(&self, scene: &Scene, rough: bool, dt: f32) -> Option<(f32, Landing)> {
        let mut drops = dropped(self.from, self.radius, self.velocity);
        drops.rough = rough;
        drops.liquid.density = 1e6;
        let mut time = 0.0;
        while time < LONG {
            drops.step(dt, &scene.world, scene.ground);
            if let Some(landing) = drops.landings().first() {
                return Some((time + landing.after, *landing));
            }
            time += dt;
            let (bead, right) = (only(&drops), self.at(time));
            let off = bead.at.distance(right);
            assert!(off < SURE + self.late(time), "{bead:?} not at {right}");
            assert!(bead.normal.is_none(), "{bead:?} has not been told");
        }
        None
    }

    fn holds(&self, scene: &Scene, i: u16) -> Option<bool> {
        if (scene.gap)(self.from) < self.radius + 1e-5 {
            return None;
        }
        let (right, least) = self.touches(scene);
        if least.abs() < JUST * 0.5 && right.is_none() {
            return None;
        }
        let dt = [1.0 / 60.0, 0.05, 1.0 / 144.0, 0.001][usize::from(i % 4)];
        for rough in [false, true] {
            let told = self.lands(scene, rough, dt);
            let what = format!("{i} {rough} {self:?}: {told:?} not {right:?}, {least}");
            let Some(right) = right else {
                assert!(told.is_none_or(|(when, _)| when > LONG * 0.99), "{what}");
                continue;
            };
            if right > LONG * 0.99 || self.late(right) > SURE {
                continue;
            }
            let (when, landing) = told.unwrap_or_else(|| panic!("{what}"));
            let gap = |at: Vec3| (scene.gap)(at);
            let sure = SURE + self.late(right);
            assert!((gap(self.at(when)) - self.radius).abs() < sure, "{what}");
            assert!((when - right).abs() < 2e-3, "{what}");
            assert!(gap(landing.at).abs() < 2e-5, "{what}");
            let off = self.at(when).distance(landing.at) - self.radius;
            assert!(off.abs() < sure, "{what}: {off}");
            let out = gap(landing.at + landing.normal * 1e-3) - 1e-3;
            assert!(out.abs() < scene.sure, "{what}: {out}");
        }
        Some(right.is_some())
    }

    fn held(self, scene: &Scene, i: u16, count: &mut [u16; 2]) {
        let (_, least) = Self {
            radius: 0.0,
            ..self
        }
        .touches(scene);
        for radius in [self.radius, least - JUST, least + JUST] {
            if radius > 1e-4 && radius < 0.02 {
                let told = Self { radius, ..self }.holds(scene, i);
                count[0] += u16::from(told == Some(true));
                count[1] += u16::from(told == Some(false));
            }
        }
    }
}

pub(crate) const SHAPES: [Shape; 4] = [
    Shape::Ball { radius: 0.05 },
    Shape::Capsule {
        half: 0.06,
        radius: 0.02,
    },
    Shape::Block {
        half: Vec3::new(0.08, 0.005, 0.05),
    },
    Shape::Drum {
        half: 0.04,
        radius: 0.03,
    },
];

fn within(far: Vec3) -> f32 {
    let most = far.max_element();
    if most > 0.0 {
        far.max(Vec3::ZERO).length()
    } else {
        most
    }
}

pub(crate) fn off(piece: &Piece, shape: Shape, at: Vec3) -> f32 {
    let (place, turn) = piece.place();
    let own = turn.inverse() * (at - place);
    let aside = Vec2::new(own.x, own.z).length();
    match shape {
        Shape::Ball { radius } => own.length() - radius,
        Shape::Capsule { half, radius } => {
            (own - Vec3::Y * own.y.clamp(-half, half)).length() - radius
        }
        Shape::Block { half } => within(own.abs() - half),
        Shape::Drum { half, radius } => {
            within(Vec3::new(aside - radius, own.y.abs() - half, f32::MIN))
        }
    }
}

#[test]
fn a_thrown_drop_touches_a_shape_when_and_where_its_ball_does_and_not_else() {
    let mut count = [0; 2];
    for i in 0..900_u16 {
        let shape = SHAPES[usize::from(i % 4)];
        let turn = Quat::from_scaled_axis(way(i.wrapping_mul(11).wrapping_add(5)) * 2.5);
        let piece = Piece::new(Kind::Fixed, [shape]).placed(Vec3::ZERO, turn);
        let mut world = World::default();
        world.add(piece.clone());
        let scene = Scene {
            world,
            ground: &NONE,
            gap: &|at| off(&piece, shape, at),
            sure: SURE,
        };
        let radius = [0.0002, 0.0005, 0.002, 0.01][usize::from(i / 4 % 4)];
        let speed = [0.3, 1.0, 3.0, 30.0, 100.0, 0.0][usize::from(i / 4 % 6)];
        let side = way(i.wrapping_mul(3).wrapping_add(1)) * f32::from(i % 5) * 0.3;
        let from = way(i) * (0.055 + 0.03 * f32::from(i % 7) / 7.0 + radius);
        let velocity = (side - way(i) * 0.7) * speed;
        let throw = Throw {
            from,
            velocity,
            radius,
        };
        throw.held(&scene, i, &mut count);
    }
    assert!(count.iter().all(|own| *own > 200), "{count:?}");
}

fn over(plan: f32, up: f32) -> f32 {
    within(Vec3::new(plan, up, f32::MIN))
}

fn plan(of: Vec3) -> Vec2 {
    Vec2::new(of.x, of.z)
}

type Ground = (f32, Box<dyn Fn(Vec2) -> f32>, Box<dyn Fn(Vec3) -> f32>);

fn grounds(turn: f32, low: f32, wide: f32) -> Vec<Ground> {
    let way = Vec2::from_angle(turn);
    let mut all: Vec<Ground> = Vec::new();
    let mut add = |slant, far: Box<dyn Fn(Vec2) -> f32>, other: Box<dyn Fn(Vec2) -> f32>| {
        let high = move |at: Vec2| if far(at) <= 0.0 { 0.0 } else { low };
        let gap = move |at: Vec3| {
            let ground = if low.is_finite() {
                at.y - low
            } else {
                f32::INFINITY
            };
            over(other(plan(at)), at.y).min(ground)
        };
        all.push((slant, Box::new(high), Box::new(gap)));
    };
    let edge = move |at: Vec2| at.dot(way);
    add(2.0, Box::new(edge), Box::new(edge));
    for half in [0.785_f32, 1.2, 1.5] {
        let sides = [-half, half].map(|side| Vec2::from_angle(turn + side));
        let corner = move |at: Vec2| {
            let [one, other] = [-sides[0].perp_dot(at), sides[1].perp_dot(at)];
            let far = sides.map(|side| at.distance(side * side.dot(at).max(0.0)));
            let least = far[0].min(far[1]);
            if one.max(other) <= 0.0 { -least } else { least }
        };
        add(0.1, Box::new(corner), Box::new(corner));
    }
    let post = move |at: Vec2| at.length() - wide;
    add(0.0, Box::new(post), Box::new(post));
    for steep in [0.0_f32, 0.3, 1.0, 3.0, 7.0, 40.0, 200.0] {
        let slope = move |at: Vec2| at.dot(way) * steep;
        let gap = move |at: Vec3| (at.y - slope(plan(at))) / steep.hypot(1.0);
        all.push((2.0, Box::new(slope), Box::new(gap)));
    }
    all
}

#[test]
fn a_thrown_drop_touches_ground_that_slopes_or_breaks_off_when_its_ball_does() {
    let mut count = [0; 2];
    for i in 0..400_u16 {
        let turn = [0.0, 0.3, 0.785, 1.2, 2.5, 4.0][usize::from(i % 6)];
        let low = [f32::NAN, f32::INFINITY, -1.0][usize::from(i / 6 % 3)];
        let radius = [0.0003, 0.001, 0.004][usize::from(i / 5 % 3)];
        for (slant, ground, gap) in grounds(turn, low, radius * 3.0) {
            let scene = Scene {
                world: World::default(),
                ground: &ground,
                gap: &gap,
                sure: if slant < 1.0 { SURE * 20.0 } else { SURE },
            };
            let speed = [0.3, 2.0, 6.0, 60.0, 0.0][usize::from(i / 7 % 5)];
            let aim = way(i.wrapping_mul(7)) * [0.2, 0.9, 3.0][usize::from(i % 3)] * radius;
            let side = way(i.wrapping_mul(3).wrapping_add(1)) * Vec3::new(slant, 0.4, slant);
            let velocity = (side - Vec3::Y) * speed;
            let long = 0.012 / velocity.length().max(0.3);
            let from = aim - (velocity - G * long * 0.5) * long;
            let throw = Throw {
                from,
                velocity,
                radius,
            };
            throw.held(&scene, i, &mut count);
        }
    }
    assert!(count[0] > 4000 && count[1] > 300, "{count:?}");
}

#[test]
fn a_thrown_drop_never_gets_into_uneven_ground_nor_lands_off_it() {
    let hills = |at: Vec2| 0.01 * (at.x * 25.0).sin() + 0.02 * (at.y * 9.0).cos();
    let steep = |at: Vec2| at.x.abs() * 2.0 - 0.05;
    let steps = |at: Vec2| (at.x * 12.0).floor() * 0.02;
    let holes = |at: Vec2| {
        if (at.x * 14.0).sin() > 0.4 {
            f32::NAN
        } else {
            0.1 * at.y
        }
    };
    let pits = |at: Vec2| if at.length() < 0.06 { -0.3 } else { 0.2 * at.x };
    let grounds: [&dyn Fn(Vec2) -> f32; 5] = [&hills, &steep, &steps, &holes, &pits];
    let mut met = 0;
    for i in 0..1000_u16 {
        let ground = grounds[usize::from(i % 5)];
        let place = way(i.wrapping_mul(7).wrapping_add(2)) * 0.1;
        let radius = [0.0003, 0.001, 0.004][usize::from(i % 3)];
        let up = radius * 3.5 + [0.0, 0.002, 0.02][usize::from(i / 5 % 3)];
        let from = place.with_y(ground(plan(place)) + up);
        let speed = [0.2, 1.0, 4.0, 20.0, 60.0][usize::from(i / 15 % 5)];
        let to = way(i.wrapping_mul(3).wrapping_add(1)) * Vec3::new(1.0, 0.5, 1.0) - Vec3::Y * 0.2;
        let mut drops = dropped(from.with_y(from.y.max(-1.0)), radius, to * speed);
        drops.rough = i % 2 == 0;
        drops.liquid.density = 1e5;
        let sunk = |at: Vec3| ground(plan(at)) - at.y;
        for _ in 0..24 {
            drops.step(1.0 / 240.0, &World::default(), ground);
            for landing in drops.landings() {
                let (what, off) = (format!("{i}: {landing:?}"), sunk(landing.at));
                assert!(off.is_nan() || off < 1e-5, "{what}");
                assert!(
                    off > -1e-3 || landing.normal.y < 0.7 || off.is_nan(),
                    "{what}"
                );
                met += 1;
            }
            let mut falls = drops.beads().filter(|bead| bead.normal.is_none());
            let falls = falls.find(|bead| [1.0, 0.99].iter().all(|by| sunk(bead.at * *by) > 1e-3));
            assert_eq!(falls, None, "{i}");
        }
    }
    assert!(met > 700, "{met}");
}
