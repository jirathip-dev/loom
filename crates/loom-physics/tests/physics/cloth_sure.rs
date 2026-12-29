use crate::cloth::{coarse, sheet};
use crate::cloth_rests::all_over;
use crate::{TICK, block, fixed, flat, free, run};
use loom_physics::{Cloth, Kind, Piece, Quat, Shape, Slice, Soft, SoftId, Vec3, World};

const NOWHERE: f32 = f32::NEG_INFINITY;

pub(crate) fn pinned(mut soft: Soft) -> Soft {
    for at in soft.places().to_vec() {
        soft.hold(at);
    }
    soft
}

fn least(world: &World, id: SoftId) -> f32 {
    let all = all_over(world.soft(id).unwrap()).into_iter();
    all.map(|at| at.y).fold(f32::MAX, f32::min)
}

fn over_a_wall(up: f32, rough: bool) -> (World, SoftId) {
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    world.add(fixed(block(Vec3::new(2.0, 0.02, 2.0)), Vec3::ZERO));
    let mut soft = sheet(0.5, 0.5, coarse());
    soft.rough = rough;
    let id = world.add_soft(soft.placed(Vec3::new(-0.25, up, -0.25), Quat::IDENTITY));
    (world, id)
}

#[test]
fn a_gust_from_rest_does_not_blow_it_through_a_wall() {
    for rough in [false, true] {
        for (up, dt) in [
            (0.06, TICK),
            (0.03, TICK),
            (0.1, TICK),
            (0.06, 0.05),
            (0.06, 0.004),
        ] {
            for wind in [3.0, 15.0, 60.0, 200.0] {
                for parts in [1, 4] {
                    let (mut world, id) = over_a_wall(up, rough);
                    world.substeps = parts;
                    let mut told = false;
                    for tick in 0..30 {
                        world.blow(id, &|at| Vec3::new(at.z * 2.0, -wind, at.x));
                        world.step(dt, &|_| NOWHERE);
                        told |= !world.presses().is_empty();
                        let least = least(&world, id);
                        assert!(
                            least > 0.018,
                            "{wind} m/s from {up}, {dt} s, {parts} parts, rough {rough}: at {least} at {tick}"
                        );
                    }
                    assert!(told || wind < 15.0 || dt < TICK);
                }
            }
        }
    }
}

#[test]
fn a_hard_pull_from_rest_does_not_take_it_through_a_wall() {
    for rough in [false, true] {
        for gravity in [30.0, 300.0, 1000.0] {
            for dt in [TICK, 0.05] {
                let (mut world, id) = over_a_wall(0.06, rough);
                world.gravity = Vec3::NEG_Y * gravity;
                for tick in 0..20 {
                    world.step(dt, &|_| NOWHERE);
                    let least = least(&world, id);
                    assert!(
                        least > 0.015,
                        "{gravity} for {dt} s: at {least} at {tick}, rough {rough}"
                    );
                }
            }
        }
    }
}

#[test]
fn led_from_rest_it_stops_at_a_wall_and_takes_a_ball_along() {
    for rough in [false, true] {
        for gives in [0.0, 0.01, 0.1] {
            let fars = if rough {
                [0.12, 0.14, 0.16]
            } else {
                [0.12, 0.3, 1.0]
            };
            for far in fars {
                let (mut world, id) = over_a_wall(0.06, rough);
                let at = Vec3::new(-0.25, 0.06, -0.25);
                world.lead(id, &|own| own + at, gives);
                world.step(TICK, &|_| NOWHERE);
                for tick in 0..10 {
                    let to = at - Vec3::Y * far;
                    world.lead(id, &|at| at + to, gives);
                    world.step(TICK, &|_| NOWHERE);
                    let least = least(&world, id);
                    assert!(
                        least > 0.018,
                        "led {far} giving {gives}, rough {rough}: at {least} at {tick}"
                    );
                }
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                let mut soft = sheet(0.5, 0.5, coarse());
                soft.rough = rough;
                let id = world.add_soft(soft.placed(Vec3::ZERO, Quat::IDENTITY));
                let ball = free(Shape::Ball { radius: 0.03 }, Vec3::new(0.23, 0.06, 0.27));
                let ball = world.add(ball);
                world.lead(id, &|at| at, gives);
                run(&mut world, 1, &|_| NOWHERE);
                for _ in 0..10 {
                    world.lead(id, &|at| at + Vec3::Y * far, gives);
                    run(&mut world, 1, &|_| NOWHERE);
                }
                let up = world.piece(ball).unwrap().centre().y;
                assert!(
                    up > far - gives,
                    "led {far} giving {gives}, rough {rough}: the ball is left at {up}"
                );
            }
        }
    }
}

#[test]
fn pulled_from_rest_by_its_pins_or_a_seam_it_does_not_go_through_a_wall() {
    for (sewn, far) in [
        (false, 0.15),
        (false, 0.3),
        (true, 0.1),
        (true, 0.2),
        (true, 0.3),
    ] {
        let mut world = World::default();
        world.gravity = Vec3::ZERO;
        world.add(fixed(
            block(Vec3::new(2.0, 1.0, 0.02)),
            Vec3::new(0.0, -0.05, 0.07),
        ));
        let mut soft = sheet(0.4, 0.8, coarse());
        let edge = [0.0, 0.1, 0.2, 0.3, 0.4].map(|x| Vec3::X * x);
        if !sewn {
            for at in edge {
                soft.hold(at);
            }
        }
        let hang = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let id = world.add_soft(soft.placed(Vec3::Y, hang));
        let bar = Piece::new(Kind::Moved, [block(Vec3::new(0.2, 0.02, 0.02))]);
        let from = Vec3::new(0.2, 1.02, 0.0);
        let bar = world.add(bar.placed(from, Quat::IDENTITY));
        for at in edge.into_iter().filter(|_| sewn) {
            world.sew(bar, id, at + Vec3::Y).unwrap();
        }
        for tick in 0..10 {
            let to = Vec3::Z * far;
            if sewn {
                world.carry(bar, from + to, Quat::IDENTITY, TICK);
            } else {
                world.lead(id, &|at| hang * at + Vec3::Y + to, f32::INFINITY);
            }
            world.step(TICK, &|_| NOWHERE);
            let soft = world.soft(id).unwrap();
            let low = soft.places().iter().filter(|at| at.y < 0.93);
            let most = low.map(|at| at.z).fold(f32::MIN, f32::max);
            assert!(
                most < 0.055,
                "sewn {sewn}, by {far} at {tick}: it is at {most}"
            );
        }
    }
}

pub(crate) fn pierced(soft: &Soft, [from, to]: [Vec3; 2]) -> bool {
    let mut each = soft.faces().iter();
    each.any(|face| {
        let [a, b, c] = face.map(|node| soft.places()[usize::try_from(node).unwrap()]);
        let way = (b - a).cross(c - a);
        let (start, end) = ((from - a).dot(way), (to - a).dot(way));
        if start * end >= 0.0 {
            return false;
        }
        let on = from.lerp(to, start / (start - end));
        let sides = [(a, b), (b, c), (c, a)];
        let mut sides = sides
            .map(|(p, q)| (q - p).cross(on - p).dot(way))
            .into_iter();
        sides.all(|side| side > 0.0)
    })
}

fn post(form: [(f32, f32); 2], links: u8) -> Soft {
    let [low, high] = form;
    let ends = [(0.0, low), (0.4, high)].map(|(up, (wide, thick))| Slice {
        at: Vec3::Y * up,
        wide,
        thick,
    });
    let mut post = Soft::bendy(ends, Vec3::X, 500.0, links);
    post.firmness = 1e10;
    post.held(Vec3::ZERO).held(Vec3::Y * 0.4)
}

#[test]
fn a_bendy_post_holds_it_up_in_the_middle_of_a_triangle_too() {
    let forms = [
        [(0.01, 0.01); 2],
        [(0.03, 0.03), (0.01, 0.01)],
        [(0.03, 0.01); 2],
        [(0.01, 0.01), (0.05, 0.01)],
    ];
    let spots = [(0.33, 0.33), (0.27, 0.33), (0.35, 0.3)];
    for form in forms {
        for links in [1, 6] {
            for (rough, speed) in [(false, 0.0), (false, 5.0), (false, 10.0), (true, 0.0)] {
                if rough && form[1].0 > 0.01 {
                    continue;
                }
                for (x, z) in spots {
                    let aside = Vec3::new(x, 0.0, z);
                    let mut world = World::default();
                    let post = post(form, links).placed(aside, Quat::IDENTITY);
                    let post = world.add_soft(post);
                    let mut soft = sheet(0.6, 0.6, coarse());
                    soft.rough = rough;
                    let mut soft = soft.placed(Vec3::Y * 0.45, Quat::IDENTITY);
                    soft.throw(Vec3::NEG_Y * speed, Vec3::ZERO);
                    let id = world.add_soft(soft);
                    let mut told = false;
                    let line = [aside, aside + Vec3::Y * 0.4];
                    for tick in 0..60 {
                        run(&mut world, 1, &flat);
                        let mut each = world.presses().iter();
                        told |= each.any(|press| {
                            press.soft == id && press.other == Some(post.into())
                                || press.soft == post && press.other == Some(id.into())
                        });
                        assert!(
                            !pierced(world.soft(id).unwrap(), line),
                            "{form:?} of {links}, rough {rough}, {speed} m/s at {aside}: through at {tick}"
                        );
                    }
                    assert!(
                        told,
                        "{form:?} of {links}, rough {rough}: it is not told of"
                    );
                }
            }
        }
    }
}

#[test]
fn a_bendy_post_that_is_led_up_or_leans_takes_it_along() {
    for links in [1, 6] {
        for lean in [0.0, 0.5, 1.0] {
            for speed in [0.5, 5.0, 10.0] {
                let mut world = World::default();
                world.gravity = Vec3::ZERO;
                let soft = sheet(0.6, 0.6, coarse());
                let id = world.add_soft(soft.placed(Vec3::Y * 0.5, Quat::IDENTITY));
                let post = world.add_soft(post([(0.01, 0.01); 2], links));
                let turn = Quat::from_rotation_x(lean);
                let foot = Vec3::new(0.33, 0.45, 0.33) - turn * (Vec3::Y * 0.4);
                let mut gone = 0.0_f32;
                for tick in 0..40 {
                    let at = foot + Vec3::Y * gone;
                    world.lead(post, &|own| at + turn * own, 0.0);
                    run(&mut world, 1, &|_| NOWHERE);
                    gone = (gone + speed * TICK).min(0.3);
                    assert!(
                        !pierced(world.soft(id).unwrap(), [at, at + turn * (Vec3::Y * 0.4)]),
                        "{links} links leaning {lean} at {speed} m/s: through at {tick}"
                    );
                }
                let top = all_over(world.soft(id).unwrap()).into_iter();
                let top = top.map(|at| at.y).fold(f32::MIN, f32::max);
                assert!(
                    top > 0.45 + gone - 0.01,
                    "at {speed} m/s it is left at {top}"
                );
            }
        }
    }
}

#[test]
fn a_small_fine_one_lies_on_a_broad_bendy_one_wherever_it_falls() {
    let ends = [-0.4, 0.4].map(|x| Slice {
        at: Vec3::X * x,
        wide: 0.4,
        thick: 0.006,
    });
    for links in [1, 6] {
        let mut shelf = Soft::bendy(ends, Vec3::Z, 500.0, links);
        shelf.firmness = 1e10;
        for x in [-0.4, 0.0, 0.4] {
            shelf.hold(Vec3::X * x);
        }
        for aside in 0..9_u8 {
            let mut world = World::default();
            world.add_soft(shelf.clone().placed(Vec3::Y * 0.4, Quat::IDENTITY));
            let of = Cloth {
                grain: 0.01,
                ..Cloth::default()
            };
            let at = Vec3::new(0.11, 0.42, -0.17 + f32::from(aside) * 0.037);
            let id = world.add_soft(sheet(0.03, 0.03, of).placed(at, Quat::IDENTITY));
            run(&mut world, 40, &flat);
            let up = least(&world, id);
            assert!(up > 0.39, "{links} links, {aside} aside: it is at {up}");
        }
    }
}

#[test]
fn a_rough_one_bears_what_lies_on_it_where_it_is_pinned() {
    for rough in [false, true] {
        for radius in [0.005, 0.02, 0.08] {
            for aside in [Vec3::new(0.33, 0.0, 0.33), Vec3::new(0.3, 0.0, 0.3)] {
                for speed in [0.0, 20.0] {
                    let mut world = World::default();
                    let mut soft = pinned(sheet(0.6, 0.6, coarse()));
                    soft.rough = rough;
                    world.add_soft(soft.placed(Vec3::Y * 0.5, Quat::IDENTITY));
                    let at = aside + Vec3::Y * (0.55 + radius);
                    let mut ball = free(Shape::Ball { radius }, at);
                    ball.velocity = Vec3::NEG_Y * speed;
                    let ball = world.add(ball);
                    let mut on = 0.0;
                    for tick in 0..60 {
                        run(&mut world, 1, &flat);
                        let at = world.piece(ball).unwrap().centre();
                        if at.x.min(at.z) < 0.0 || at.x.max(at.z) > 0.6 {
                            break;
                        }
                        on = at.y - radius - 0.5;
                        assert!(
                            on > -0.002,
                            "rough {rough}, a ball of {radius} at {aside}, {speed} m/s: {on} at {tick}"
                        );
                    }
                    assert!(on < 0.01 || speed > 0.0, "it lies {on} over it");
                }
            }
        }
    }
}

#[test]
fn a_rough_pinned_one_bears_a_stuffed_and_a_bendy_thing() {
    let stick = [0.0, 0.2].map(|x| Slice {
        at: Vec3::X * x,
        wide: 0.01,
        thick: 0.01,
    });
    let things = [
        Soft::stuffed([Shape::Ball { radius: 0.04 }], 0.04),
        Soft::bendy(stick, Vec3::Z, 500.0, 3),
    ];
    for thing in things {
        for rough in [false, true] {
            let mut world = World::default();
            let mut soft = pinned(sheet(0.6, 0.6, coarse()));
            soft.rough = rough;
            world.add_soft(soft.placed(Vec3::Y * 0.5, Quat::IDENTITY));
            let at = Vec3::new(0.23, 0.56, 0.33);
            let id = world.add_soft(thing.clone().placed(at, Quat::IDENTITY));
            run(&mut world, 60, &flat);
            let up = world.soft(id).unwrap().centre().y;
            assert!(up > 0.5, "rough {rough}: it is at {up}");
        }
    }
}
