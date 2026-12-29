use crate::cloth::{coarse, sheet};
use crate::cloth_sure::pinned;
use crate::{TICK, block, cube, fixed, free, run};
use loom_physics::{
    Cloth, Part, Piece, Press, Quat, Shape, Slice, Soft, SoftId, Thing, Vec3, World,
};

const NOWHERE: f32 = f32::NEG_INFINITY;
const FAR: Vec3 = Vec3::new(300.0, 1.0, -200.0);

enum Load {
    Hard(Piece),
    Limp(Box<Soft>),
}

impl Load {
    fn add(self, world: &mut World) -> Thing {
        match self {
            Self::Hard(piece) => world.add(piece).into(),
            Self::Limp(soft) => world.add_soft(*soft).into(),
        }
    }
}

fn hard(shape: impl Into<Part>, at: Vec3, speed: f32) -> Load {
    let mut piece = free(shape, at);
    piece.velocity = Vec3::NEG_Y * speed;
    Load::Hard(piece)
}

fn limp(soft: Soft, at: Vec3, speed: f32) -> Load {
    let mut soft = soft.placed(at, Quat::IDENTITY);
    soft.throw(Vec3::NEG_Y * speed, Vec3::ZERO);
    Load::Limp(Box::new(soft))
}

fn middle(world: &World, thing: Thing) -> Vec3 {
    match thing {
        Thing::Piece(id) => world.piece(id).unwrap().centre(),
        Thing::Soft(id) => world.soft(id).unwrap().centre(),
    }
}

fn told(world: &World, id: SoftId, thing: Thing) -> Option<Press> {
    let own = |press: &&Press| {
        let same = [Some(Thing::Soft(press.soft)), press.other];
        same.contains(&Some(id.into())) && same.contains(&Some(thing))
    };
    world.presses().iter().find(own).copied()
}

fn gone(soft: &Soft, rest: &Soft, at: Vec3) -> f32 {
    let each = soft.places().iter().zip(rest.places());
    let each = each.map(|(now, rest)| now.distance(*rest + at));
    each.fold(0.0, f32::max)
}

struct Hit {
    gone: f32,
    low: f32,
    first: Press,
}

fn hit(soft: &Soft, load: Load, (at, gives): (Vec3, Option<f32>)) -> Hit {
    let mut world = World::default();
    let id = world.add_soft(soft.clone().placed(at, Quat::IDENTITY));
    let thing = load.add(&mut world);
    let (mut most, mut low, mut first) = (0.0_f32, f32::MAX, None);
    for _ in 0..40 {
        if let Some(gives) = gives {
            world.lead(id, &|own| own + at, gives);
        }
        run(&mut world, 1, &|_| NOWHERE);
        most = most.max(gone(world.soft(id).unwrap(), soft, at));
        let on = middle(&world, thing) - at;
        if on.x.min(on.z) > 0.0 && on.x.max(on.z) < 1.0 {
            low = low.min(on.y);
        }
        first = first.or(told(&world, id, thing));
    }
    Hit {
        gone: most,
        low,
        first: first.unwrap(),
    }
}

fn loads(at: Vec3, speed: f32) -> Vec<(&'static str, Load)> {
    let on = |x: f32, up: f32| at + Vec3::new(x, 0.03 + up, 0.47);
    let stick = [-0.15, 0.15].map(|x| Slice {
        at: Vec3::X * x,
        wide: 0.02,
        thick: 0.02,
    });
    let patch = sheet(0.25, 0.25, coarse());
    let rod = Shape::Capsule {
        half: 0.2,
        radius: 0.01,
    };
    vec![
        (
            "a small ball",
            hard(Shape::Ball { radius: 0.01 }, on(0.53, 0.01), speed),
        ),
        (
            "a ball",
            hard(Shape::Ball { radius: 0.05 }, on(0.53, 0.05), speed),
        ),
        (
            "a wide ball",
            hard(Shape::Ball { radius: 0.12 }, on(0.5, 0.12), speed),
        ),
        ("a crate", hard(cube(0.08), on(0.46, 0.08), speed)),
        ("a rod on its end", hard(rod, on(0.5, 0.21), speed)),
        (
            "a stuffed ball",
            limp(
                Soft::stuffed([Shape::Ball { radius: 0.08 }], 0.08),
                on(0.5, 0.08),
                speed,
            ),
        ),
        (
            "a stick",
            limp(Soft::bendy(stick, Vec3::Z, 500.0, 4), on(0.5, 0.01), speed),
        ),
        ("a patch", limp(patch, on(0.33, 0.0), speed)),
    ]
}

const ALL: [(Vec3, f32); 5] = [
    (Vec3::Y, 0.0),
    (FAR, 0.0),
    (Vec3::Y, 0.005),
    (Vec3::Y, 0.05),
    (FAR, 0.05),
];

fn falls_on(of: Cloth, rough: bool, poses: &[(Vec3, f32)]) {
    let mut soft = sheet(1.0, 1.0, of);
    soft.rough = rough;
    let mut wrong = Vec::new();
    for (at, gives) in poses.iter().copied() {
        for speed in [0.0, 5.0, 20.0] {
            for (name, load) in loads(at, speed) {
                let hit = hit(&soft, load, (at, Some(gives)));
                if hit.gone > gives + 0.001 || hit.low < -gives - 0.012 {
                    let (gone, low) = (hit.gone, hit.low);
                    wrong.push(format!(
                        "{name} at {speed} m/s, giving {gives} at {at}: gone {gone}, at {low}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn nothing_that_falls_on_it_takes_it_further_from_its_pose_than_that_gives() {
    falls_on(coarse(), false, &ALL);
}

#[test]
fn nor_does_it_take_a_rough_one() {
    falls_on(coarse(), true, &ALL);
}

#[test]
fn nor_does_it_take_a_fine_one() {
    let fine = Cloth {
        grain: 0.06,
        ..coarse()
    };
    falls_on(fine, false, &[(Vec3::Y, 0.0), (FAR, 0.02)]);
}

#[test]
fn one_that_gives_nothing_stops_a_ball_as_one_that_is_pinned_all_over() {
    let loose = sheet(1.0, 1.0, coarse());
    let held = pinned(loose.clone());
    for radius in [0.02, 0.05, 0.12] {
        for speed in [2.0, 5.0, 20.0] {
            let ball = || {
                let at = Vec3::new(0.53, 1.05 + radius, 0.47);
                hard(Shape::Ball { radius }, at, speed)
            };
            let [led, pins] = [(&loose, Some(0.0)), (&held, None)]
                .map(|(soft, gives)| hit(soft, ball(), (Vec3::Y, gives)));
            assert!(led.gone < 1e-3, "{radius} at {speed}: gone {}", led.gone);
            assert!(led.low > radius - 0.001, "{radius} at {speed}: {}", led.low);
            for (own, other) in [
                (led.first.speed, pins.first.speed),
                (led.first.impulse, pins.first.impulse),
            ] {
                assert!((own / other - 1.0).abs() < 0.01, "{own} for {other}");
            }
        }
    }
}

#[test]
fn a_heavy_stack_on_it_sinks_no_further_than_it_gives() {
    let soft = sheet(1.0, 1.0, coarse());
    for gives in [0.0, 0.01] {
        let mut world = World::default();
        let id = world.add_soft(soft.clone().placed(Vec3::Y, Quat::IDENTITY));
        let stack = [0.0, 1.0, 2.0].map(|up| {
            let at = Vec3::new(0.5, 1.103 + up * 0.201, 0.5);
            world.add(free(cube(0.1), at))
        });
        for tick in 0..240 {
            world.lead(id, &|own| own + Vec3::Y, gives);
            run(&mut world, 1, &|_| NOWHERE);
            let far = gone(world.soft(id).unwrap(), &soft, Vec3::Y);
            assert!(far < gives + 0.002, "giving {gives}: gone {far} at {tick}");
        }
        for (up, id) in (0_u8..).zip(stack) {
            let up = 1.1 + f32::from(up) * 0.2;
            let at = world.piece(id).unwrap().centre();
            assert!(at.y > up - gives - 0.006, "giving {gives}: {at} for {up}");
        }
    }
}

fn set_off(soft: &Soft, way: Vec3, (far, gives): (f32, f32)) -> (Press, f32, Vec3) {
    let turn = Quat::from_rotation_arc(Vec3::Y, way);
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(soft.clone().placed(Vec3::ZERO, turn));
    let at = turn * Vec3::new(0.53, 0.032, 0.47);
    let ball = world.add(free(Shape::Ball { radius: 0.03 }, at));
    for by in [0.0, far] {
        world.lead(id, &|own| turn * own + way * by, gives);
        run(&mut world, 1, &|_| NOWHERE);
    }
    let own = world.piece(ball).unwrap();
    let press = told(&world, id, ball.into()).unwrap();
    (press, own.mass(), own.velocity)
}

#[test]
fn a_pose_that_sets_off_from_rest_tells_how_hard_it_meets() {
    let loose = sheet(1.0, 1.0, coarse());
    let held = pinned(loose.clone());
    let mut rough = loose.clone();
    rough.rough = true;
    for way in [Vec3::Y, Vec3::X, Vec3::new(0.6, 0.0, -0.8)] {
        for far in [0.012, 0.12, 0.5] {
            let speed = far / TICK;
            let (pins, ..) = set_off(&held, way, (far, 0.0));
            for (soft, gives) in [(&loose, 0.0), (&rough, 0.0), (&loose, 0.005), (&held, 0.1)] {
                let (press, mass, velocity) = set_off(soft, way, (far, gives));
                let what = format!("{far} along {way}, giving {gives}: {press:?}");
                assert!((press.speed / speed - 1.0).abs() < 0.02, "{what}");
                assert!((press.speed / pins.speed - 1.0).abs() < 0.02, "{what}");
                assert!(
                    (press.impulse / (mass * speed) - 1.0).abs() < 0.02,
                    "{what}"
                );
                assert!((velocity.dot(way) / speed - 1.0).abs() < 0.02, "{what}");
            }
        }
    }
}

#[test]
fn a_pose_that_moves_less_than_it_gives_tells_of_no_blow() {
    let soft = sheet(1.0, 1.0, coarse());
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(soft);
    world.add(free(
        Shape::Ball { radius: 0.03 },
        Vec3::new(0.53, 0.032, 0.47),
    ));
    for by in [0.0, 0.05, 0.05, 0.05] {
        world.lead(id, &|own| own + Vec3::Y * by, 0.1);
        run(&mut world, 1, &|_| NOWHERE);
        for press in world.presses() {
            assert!(press.speed < 0.1, "{press:?}");
        }
    }
}

#[test]
fn a_wall_still_holds_it_off_its_pose_and_so_does_a_ball_between() {
    for gives in [0.0, 0.02] {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        world.add(fixed(block(Vec3::new(2.0, 0.05, 2.0)), Vec3::Y * -0.05));
        let soft = sheet(1.0, 1.0, coarse());
        let id = world.add_soft(soft.placed(Vec3::Y * 0.2, Quat::IDENTITY));
        for tick in 0..60_u8 {
            let up = 0.2 - f32::from(tick.min(30)) * 0.01;
            world.lead(id, &|own| own + Vec3::Y * up, gives);
            run(&mut world, 1, &|_| NOWHERE);
            let each = world.soft(id).unwrap().places().iter().map(|at| at.y);
            let least = each.fold(f32::MAX, f32::min);
            assert!(least > -0.001, "giving {gives}: at {least} at {tick}");
        }
    }
}
