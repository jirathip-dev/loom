use crate::cloth::{coarse, sheet};
use crate::{TICK, cube, free};
use loom_physics::{Cloth, Part, Piece, Quat, Shape, Slice, Soft, SoftId, Thing, Vec3, World};

const NOWHERE: f32 = f32::NEG_INFINITY;
const HIGH: Vec3 = Vec3::new(0.0, 5.0, 0.0);

enum Load {
    Hard(Piece),
    Limp(Box<Soft>),
}

fn hard(shape: impl Into<Part>, at: Vec3) -> Load {
    Load::Hard(free(shape, at))
}

fn limp(soft: Soft, at: Vec3) -> Load {
    Load::Limp(Box::new(soft.placed(at, Quat::IDENTITY)))
}

fn heavy(radius: f32, mass: f32) -> Part {
    let volume = 4.0 / 3.0 * std::f32::consts::PI * radius * radius * radius;
    Part {
        density: mass / volume,
        ..Shape::Ball { radius }.into()
    }
}

fn loads(at: Vec3) -> Vec<(&'static str, Load)> {
    let under = |far: f32| at - Vec3::Y * far;
    let ball = |radius: f32| Shape::Ball { radius };
    let stick = [0.0, -0.3].map(|y| Slice {
        at: Vec3::Y * y,
        wide: 0.02,
        thick: 0.02,
    });
    let hangs = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let mut patch = sheet(0.3, 0.3, coarse());
    patch = patch.placed(at, hangs);
    vec![
        ("a small ball", hard(ball(0.02), under(0.02))),
        ("a ball", hard(ball(0.1), under(0.1))),
        ("a light ball", hard(heavy(0.1, 0.02), under(0.1))),
        ("a heavy ball", hard(heavy(0.1, 40.0), under(0.1))),
        ("a crate", hard(cube(0.1), under(0.1))),
        (
            "a stuffed ball",
            limp(Soft::stuffed([ball(0.1)], 0.1), under(0.1)),
        ),
        ("a stick", limp(Soft::bendy(stick, Vec3::X, 500.0, 4), at)),
        ("a cloth", Load::Limp(Box::new(patch))),
    ]
}

type Place = Box<dyn Fn(&World) -> Vec3>;

struct Held {
    world: World,
    id: SoftId,
    thing: Thing,
    seams: Vec<(Vec3, Place)>,
}

impl Held {
    fn new(soft: &Soft, load: Load, corners: &[Vec3]) -> Self {
        let mut world = World::default();
        let id = world.add_soft(soft.clone().placed(HIGH, Quat::IDENTITY));
        let thing: Thing = match load {
            Load::Hard(piece) => world.add(piece).into(),
            Load::Limp(soft) => world.add_soft(*soft).into(),
        };
        let mut seams: Vec<(Vec3, Place)> = Vec::new();
        for (turn, corner) in corners.iter().enumerate() {
            let at = HIGH + *corner;
            if turn % 2 == 0 {
                world.sew(id, thing, at).unwrap();
            } else {
                world.sew(thing, id, at).unwrap();
            }
            let place: Place = match thing {
                Thing::Piece(piece) => {
                    let (from, turn) = world.piece(piece).unwrap().place();
                    let own = turn.inverse() * (at - from);
                    Box::new(move |world| {
                        let (from, turn) = world.piece(piece).unwrap().place();
                        from + turn * own
                    })
                }
                Thing::Soft(soft) => {
                    let own = world.soft(soft).unwrap();
                    let (from, turn) = own.place();
                    let on = own.bind(turn.inverse() * (at - from));
                    Box::new(move |world| world.soft(soft).unwrap().at(&on))
                }
            };
            seams.push((*corner, place));
        }
        Self {
            world,
            id,
            thing,
            seams,
        }
    }

    fn off(&mut self, now: f32, dt: f32, (gives, pose): (f32, Pose)) -> f32 {
        self.world.lead(self.id, &|own| pose(now, own), gives);
        self.world.step(dt, &|_| NOWHERE);
        let each = self.seams.iter();
        let each =
            each.map(|(corner, place)| place(&self.world).distance(pose(now, *corner)) - gives);
        each.fold(f32::MIN, f32::max)
    }
}

type Pose<'a> = &'a dyn Fn(f32, Vec3) -> Vec3;

fn still(_: f32, own: Vec3) -> Vec3 {
    HIGH + own
}

fn carried(now: f32, own: Vec3) -> Vec3 {
    let swings = (now * 5.0).sin() * 0.3;
    HIGH + Quat::from_rotation_y(now) * own + Vec3::new(swings, now, 0.0)
}

const POSES: [(&str, Pose); 2] = [("still", &still), ("carried", &carried)];
const SETS_OFF: f32 = 0.2;

fn holds(of: &Soft, corners: &[Vec3], (dt, parts): (f32, u8)) {
    let mut wrong = Vec::new();
    for gives in [0.0, 0.005, 0.05, 0.3] {
        for (name, pose) in POSES {
            for (load, thing) in loads(HIGH + corners[0]) {
                let mut held = Held::new(of, thing, corners);
                held.world.substeps = parts;
                let (mut now, mut first, mut later) = (0.0, 0.0_f32, 0.0_f32);
                while now < 1.0 {
                    now += dt;
                    let off = held.off(now, dt, (gives, pose));
                    let most = if now < SETS_OFF {
                        &mut first
                    } else {
                        &mut later
                    };
                    *most = most.max(off);
                }
                if first > 0.03 || later > 0.01 {
                    wrong.push(format!(
                        "{load}, {name}, giving {gives}: {first} m too far, then {later}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const CORNER: &[Vec3] = &[Vec3::ZERO];
const MIDDLE: &[Vec3] = &[Vec3::new(0.2, 0.0, 0.2)];
const TWO: &[Vec3] = &[Vec3::ZERO, Vec3::new(0.02, 0.0, 0.0)];

#[test]
fn what_is_sewn_to_a_corner_of_one_in_a_pose_goes_no_further_than_that_gives() {
    holds(&sheet(0.4, 0.4, coarse()), CORNER, (TICK, 4));
}

#[test]
fn nor_from_the_middle_of_a_rough_one() {
    let mut soft = sheet(0.4, 0.4, coarse());
    soft.rough = true;
    holds(&soft, MIDDLE, (TICK, 4));
}

#[test]
fn nor_with_two_seams() {
    holds(&sheet(0.4, 0.4, coarse()), TWO, (TICK, 4));
}

#[test]
fn nor_in_longer_steps_or_steps_of_one_part() {
    let soft = sheet(0.4, 0.4, coarse());
    holds(&soft, CORNER, (1.0 / 30.0, 4));
    holds(&soft, CORNER, (1.0 / 120.0, 1));
}

#[test]
fn nor_does_a_cloth_that_hangs_from_a_stuffed_thing_in_a_pose() {
    let shape = Shape::Ball { radius: 0.2 };
    let own = Soft::stuffed([shape], 0.1);
    let foot = Vec3::NEG_Y * 0.19;
    let hangs = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    for (name, pose) in POSES {
        for gives in [0.0, 0.05] {
            let of = Cloth {
                weight: 5.0,
                ..coarse()
            };
            let cape = sheet(0.4, 0.4, of).placed(HIGH + foot, hangs);
            let mut held = Held::new(&own, Load::Limp(Box::new(cape)), &[foot]);
            for tick in 1..=60_u8 {
                let off = held.off(f32::from(tick) * TICK, TICK, (gives, pose));
                assert!(off < 0.01, "{name}, giving {gives}: {off} m at {tick}");
            }
        }
    }
}

#[test]
fn a_ball_hangs_at_rest_from_a_pose_that_gives_nothing() {
    let soft = sheet(0.4, 0.4, coarse());
    let load = hard(Shape::Ball { radius: 0.1 }, HIGH - Vec3::Y * 0.1);
    let mut held = Held::new(&soft, load, CORNER);
    for tick in 0..600 {
        let off = held.off(0.0, TICK, (0.0, &still));
        assert!(off < 0.002, "{off} m at {tick}");
    }
    let Thing::Piece(ball) = held.thing else {
        panic!("a ball is a hard thing");
    };
    let ball = held.world.piece(ball).unwrap();
    assert!(ball.velocity.length() < 0.01, "{}", ball.velocity);
}
