use crate::wet::form::SUNK;
use crate::wet::form::{Cast, Form, Spot};
use crate::wet::walk::{covers, joints, owner};
use crate::{Cloth, Panel, Part, Quat, Shape, Soft, Thing, World};
use glam::{Vec2, Vec3};

const NONE: fn(Vec2) -> f32 = |_| f32::NAN;

fn part(shape: Shape, at: Vec3) -> Part {
    Part {
        at,
        ..Part::from(shape)
    }
}

fn block(at: Vec3, half: Vec3) -> Part {
    part(Shape::Block { half }, at)
}

fn goes(form: &Form, at: Vec3, out: Vec3, by: Vec2) -> Option<Spot> {
    form.beside(Spot { at, out }, by, &NONE)
}

fn is_near(own: Option<Spot>, at: Vec3, out: Vec3) {
    let near = |own: Spot| own.at.distance(at) < 3e-4 && own.out.distance(out) < 1e-2;
    assert!(own.is_some_and(near), "{own:?} and not {at} {out}");
}

const EAST: Vec2 = Vec2::new(0.0, 0.01);
const WEST: Vec2 = Vec2::new(0.0, -0.01);

#[test]
fn it_goes_round_an_edge_just_as_far_as_on_a_level() {
    let form = Form::Parts(vec![block(Vec3::ZERO, Vec3::new(0.05, 0.005, 0.05))]);
    for (x, at, out) in [
        (0.03, Vec3::new(0.04, 0.005, 0.0), Vec3::Y),
        (0.0425, Vec3::new(0.05, 0.0025, 0.0), Vec3::X),
        (0.0487, Vec3::new(0.05, -0.0037, 0.0), Vec3::X),
    ] {
        let from = Vec3::new(x, 0.005, 0.0);
        is_near(goes(&form, from, Vec3::Y, EAST), at, out);
        let west = Vec3::new(-1.0, 1.0, 1.0);
        is_near(
            goes(&form, from * west, Vec3::Y, WEST),
            at * west,
            out * west,
        );
    }
    let by = Vec2::new(0.0, 0.02);
    let under = Vec3::new(0.045, -0.005, 0.0);
    is_near(
        goes(&form, Vec3::new(0.045, 0.005, 0.0), Vec3::Y, by),
        under,
        Vec3::NEG_Y,
    );
}

#[test]
fn it_goes_round_what_is_round() {
    let radius = 0.02;
    let form = Form::Parts(vec![part(Shape::Ball { radius }, Vec3::X)]);
    let own = goes(&form, Vec3::new(1.0, radius, 0.0), Vec3::Y, EAST).unwrap();
    let turn = Vec2::new(own.out.x, own.out.y).angle_to(Vec2::Y);
    assert!((turn - 0.5).abs() < 0.03, "{turn}");
    assert!((own.at.distance(Vec3::X) - radius).abs() < 1e-6);
}

#[test]
fn it_goes_up_what_stands_there_and_on_to_what_lies_against_it() {
    let floor = block(Vec3::NEG_Y * 0.05, Vec3::new(0.2, 0.05, 0.2));
    let wall = |turn: f32| {
        let turn = Quat::from_rotation_z(turn);
        Part {
            turn,
            ..block(turn * Vec3::new(0.02, 0.05, 0.0), Vec3::new(0.02, 0.1, 0.1))
        }
    };
    let from = Vec3::X * -0.004;
    for turn in [0.0, 0.6, -0.6_f32] {
        let form = Form::Parts(vec![floor, wall(turn)]);
        let up = Quat::from_rotation_z(turn) * Vec3::Y;
        let out = Quat::from_rotation_z(turn) * Vec3::NEG_X;
        is_near(goes(&form, from, Vec3::Y, EAST), up * 0.006, out);
        let down = goes(&form, up * 0.004, out, Vec2::new(-0.01, 0.0));
        let foot = down.unwrap().at;
        assert!(foot.y.abs() < 1e-5 && foot.x < -0.004, "{turn} {foot}");
    }
    let far = block(Vec3::X * 0.1, Vec3::new(0.02, 0.1, 0.1));
    let near = block(Vec3::X * 0.02, Vec3::new(0.02, 0.1, 0.1));
    let form = Form::Parts(vec![floor, far, near]);
    is_near(
        goes(&form, from, Vec3::Y, EAST),
        Vec3::Y * 0.006,
        Vec3::NEG_X,
    );
    let half = Vec3::new(0.05, 0.05, 0.2);
    let flush = [-0.05, 0.05].map(|x| block(Vec3::new(x, -0.05, 0.0), half));
    let form = Form::Parts(flush.into());
    is_near(goes(&form, from, Vec3::Y, EAST), Vec3::X * 0.006, Vec3::Y);
}

#[test]
fn it_goes_into_a_slot_up_its_end_and_back_along_its_top() {
    let floor = block(Vec3::NEG_Y * 0.05, Vec3::new(0.2, 0.05, 0.2));
    let lid = block(Vec3::new(0.1, 0.05, 0.0), Vec3::new(0.1, 0.05, 0.2));
    let stop = block(Vec3::new(0.05, 0.053, 0.0), Vec3::new(0.055, 0.05, 0.2));
    let form = Form::Parts(vec![floor, lid, stop]);
    let from = Vec3::X * -0.008;
    let end = Vec3::Y * 0.002;
    is_near(goes(&form, from, Vec3::Y, EAST), end, Vec3::NEG_X);
    let back = Vec3::new(-0.001, 0.003, 0.0);
    let by = Vec2::new(0.0, 0.012);
    is_near(goes(&form, from, Vec3::Y, by), back, Vec3::NEG_Y);
}

#[test]
fn it_goes_down_beside_a_gap_and_not_over_it_wherever_it_starts() {
    let half = Vec3::new(0.05, 0.05, 0.2);
    for gap in [0.001, 0.002, 0.004] {
        for high in [0.0, 0.0005, 0.001, 0.002, -0.001] {
            let other = Vec3::new(0.05 + gap, high - 0.05, 0.0);
            let form = Form::Parts(vec![
                block(Vec3::new(-0.05, -0.05, 0.0), half),
                block(other, half),
            ]);
            for from in 1..40_u8 {
                let from = f32::from(from) * -0.00025;
                let own = goes(&form, Vec3::X * from, Vec3::Y, EAST);
                let to = Vec3::Y * (-0.01 - from);
                assert!(
                    own.is_some_and(|own| own.at.distance(to) < 6e-4),
                    "{gap} {high} {from} {own:?}"
                );
            }
        }
    }
}

#[test]
fn a_wall_however_thin_is_gone_up_and_not_through() {
    let floor = block(Vec3::NEG_Y * 0.05, Vec3::new(0.2, 0.05, 0.2));
    for thick in [0.0005, 0.001, 0.002] {
        let wall = block(
            Vec3::new(thick * 0.5, 0.05, 0.0),
            Vec3::new(thick * 0.5, 0.05, 0.2),
        );
        let form = Form::Parts(vec![floor, wall]);
        for from in 1..39_u8 {
            let from = Vec3::X * (f32::from(from) * -0.00025);
            let own = goes(&form, from, Vec3::Y, EAST);
            let up = own.filter(|own| own.at.x.abs() < 1e-6);
            let up = up.map(|own| own.at.y - 0.01 - from.x);
            assert!(
                up.is_some_and(|up| up.abs() < 1e-3),
                "{thick} {from} {own:?}"
            );
        }
    }
}

#[test]
fn on_one_part_two_places_are_apart_if_a_wall_stands_between() {
    let floor = block(Vec3::NEG_Y * 0.05, Vec3::new(0.2, 0.05, 0.2));
    let wall = block(Vec3::Y * 0.05, Vec3::new(0.0005, 0.05, 0.02));
    let form = Form::Parts(vec![floor, wall]);
    let spot = |x: f32, z: f32| Spot {
        at: Vec3::new(x, 0.0, z),
        out: Vec3::Y,
    };
    let joins = |z: f32, [a, b]: [f32; 2]| form.joins(&spot(a, z), &spot(b, z), &NONE);
    assert!(!joins(0.0, [-0.003, 0.003]) && !joins(0.0, [0.003, -0.003]));
    assert!(joins(0.0, [-0.003, -0.006]) && joins(0.03, [-0.003, 0.003]));
}

#[test]
fn ground_is_joined_where_it_goes_on_all_the_way() {
    for (low, wide, apart) in [
        (f32::NAN, 0.001, true),
        (-1.0, 0.001, true),
        (-0.019, 0.004, false),
        (-0.021, 0.004, true),
        (0.021, 0.004, true),
    ] {
        for at in 0..20_u8 {
            let from = 0.0005 + f32::from(at) * 0.0002;
            let ground = |at: Vec2| {
                if (from..from + wide).contains(&at.x) {
                    low
                } else {
                    0.0
                }
            };
            let [one, other] = [0.0, 0.01].map(|x| Spot {
                at: Vec3::X * x,
                out: Vec3::Y,
            });
            assert_eq!(
                Form::Ground.joins(&one, &other, &ground),
                !apart,
                "{low} {from}"
            );
            let next = Form::Ground.beside(one, EAST, &ground);
            assert_eq!(next.is_none(), apart, "{low} {from}");
        }
    }
}

#[test]
fn the_deepest_part_is_what_covers_a_place() {
    let half = Vec3::splat(0.05);
    let parts = [0.0, 0.02, 0.049].map(|x| block(Vec3::X * x, half));
    let spot = |at: Vec3| Spot { at, out: Vec3::X };
    assert_eq!(covers(&parts, &spot(Vec3::X * 0.05)), Some(2));
    assert_eq!(covers(&parts, &spot(Vec3::X * 0.0988)), None);
    assert_eq!(covers(&parts, &spot(Vec3::X * 0.099)), None);
    assert_eq!(covers(&parts, &spot(Vec3::X * 0.0986)), Some(2));
}

fn flat(joined: bool) -> Vec<[Vec3; 3]> {
    let gap = if joined { 0.0 } else { 0.001 };
    let at = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    vec![
        [at(0.0, 0.0), at(0.0, 1.0), at(1.0, 0.0)],
        [at(1.0 + gap, 0.0), at(gap, 1.0), at(1.0 + gap, 1.0)],
    ]
}

#[test]
fn faces_are_joined_by_the_side_they_share() {
    let own = joints(&flat(true));
    assert_eq!(
        own,
        [[None, Some((1, 0)), None], [Some((0, 1)), None, None]]
    );
    assert_eq!(joints(&flat(false)), [[None; 3]; 2]);
    let zero = |z: f32| [Vec3::new(0.0, z, 0.0), Vec3::X, Vec3::Z];
    let own = joints(&[zero(0.0), zero(-0.0)]);
    assert_eq!(own[0], [Some((1, 0)), Some((1, 1)), Some((1, 2))]);
}

fn sheet(panels: &[Panel], grain: f32) -> Form {
    let of = Cloth {
        grain,
        ..Cloth::default()
    };
    let mut world = World::default();
    let id = world.add_soft(Soft::cloth(panels.iter().copied(), of));
    let on = Some(Thing::Soft(id));
    Form::new(&Cast::of(on, &world).unwrap(), on, &world)
}

#[test]
fn on_a_cloth_it_goes_as_far_as_if_it_were_laid_flat_and_no_further_than_its_end() {
    let [near, far] = [-0.1, 0.1].map(|z| Vec3::Z * z);
    let left = Vec3::X * -0.1;
    for turn in [-2.6, -1.3, 0.0, 0.8, 1.6, 2.6_f32] {
        let way = Quat::from_rotation_z(turn) * Vec3::X;
        let right = way * 0.1;
        let panels = [
            Panel::Four([left + near, near, far, left + far]),
            Panel::Four([near, right + near, right + far, far]),
        ];
        for grain in [0.03, 0.2] {
            let form = sheet(&panels, grain);
            let own = goes(&form, Vec3::new(-0.004, 0.0, 0.013), Vec3::Y, EAST);
            let to = way * 0.006 + Vec3::Z * 0.013;
            let off = own.unwrap().at.distance(to);
            assert!(off < 1e-5, "{turn} {grain}: {own:?} and not {to}");
            let end = Vec3::new(-0.0905, 0.0, 0.013);
            let own = goes(&form, end, Vec3::Y, WEST);
            assert!(own.is_none(), "{own:?}");
            let own = goes(&form, end - Vec3::X * 0.0005, Vec3::Y, EAST);
            is_near(own, Vec3::new(-0.081, 0.0, 0.013), Vec3::Y);
        }
    }
}

#[test]
fn places_are_joined_if_the_way_between_them_has_no_gap() {
    let half = Vec3::new(0.05, 0.05, 0.2);
    let two = |gap: f32| {
        let each = [-0.05 - gap, 0.05].map(|x| block(Vec3::new(x, -0.05, 0.0), half));
        Form::Parts(each.into())
    };
    let spot = |x: f32| Spot {
        at: Vec3::X * x,
        out: Vec3::Y,
    };
    let joins = |form: &Form, a: f32, b: f32| form.joins(&spot(a), &spot(b), &NONE);
    assert!(joins(&two(0.0), -0.002, 0.002) && joins(&two(0.0), 0.002, -0.002));
    assert!(!joins(&two(0.002), -0.003, 0.001) && !joins(&two(0.002), 0.001, -0.003));
    assert!(joins(&two(0.002), 0.001, 0.004) && joins(&two(0.002), -0.006, -0.003));
    let level = |_: Vec2| 0.0;
    assert!(Form::Ground.joins(&spot(0.0), &spot(1.0), &level));
    let corners = [(-0.1, -0.1), (-0.001, -0.1), (-0.001, 0.1), (-0.1, 0.1)];
    let half = |way: f32| Panel::Four(corners.map(|(x, z)| Vec3::new(x * way, 0.0, z)));
    let form = sheet(&[half(1.0), half(-1.0)], 0.05);
    assert!(!joins(&form, -0.002, 0.002));
    assert!(joins(&form, -0.006, -0.002) && joins(&form, -0.002, -0.002));
}

#[test]
fn over_a_hole_in_the_ground_there_is_no_way() {
    let hole = |at: Vec2| {
        if (0.002..0.008).contains(&at.x) {
            f32::NAN
        } else {
            at.x
        }
    };
    let on = |x: f32| {
        let at = Vec3::new(x, x, 0.0);
        let out = Vec3::new(-1.0, 1.0, 0.0).normalize();
        Form::Ground.beside(Spot { at, out }, EAST, &hole)
    };
    assert!(on(0.0).is_none() && on(-0.0025).is_none());
    let far = on(0.02).unwrap().at;
    assert!(far.distance(Vec3::new(0.03, 0.03, 0.0)) < 1e-6, "{far}");
}

#[test]
fn what_is_only_just_in_a_part_is_not_covered_by_it_and_is_no_wall() {
    let dot = |at: Vec3| part(Shape::Ball { radius: SUNK }, at);
    let spot = Spot {
        at: Vec3::NEG_Y * (2.0 * SUNK),
        out: Vec3::Y,
    };
    assert_eq!(covers(&[dot(Vec3::ZERO)], &spot), None);
    let floor = block(Vec3::NEG_Y * 0.5, Vec3::new(8.0, 0.5, 8.0));
    let form = Form::Parts(vec![floor, dot(Vec3::new(4.0, 2.0 * SUNK, 0.0))]);
    let own = goes(&form, Vec3::ZERO, Vec3::Y, Vec2::new(0.0, 4.0));
    let own = own.unwrap();
    assert!(own.at.distance(Vec3::X * 4.0) < 1e-6, "{own:?}");
}

#[test]
fn a_place_is_on_the_part_it_is_nearest_to_whichever_way_that_looks() {
    let half = Vec3::splat(0.05);
    let parts = [Vec3::ZERO, Vec3::new(0.05, 0.05, -0.052)].map(|at| block(at, half));
    let spot = Spot {
        at: Vec3::new(0.05, 0.05, 0.0),
        out: Vec3::Z,
    };
    assert_eq!(owner(&parts, &spot), Some(0));
}

#[test]
fn a_wall_and_an_edge_are_met_right_where_they_are() {
    let far = Vec2::new(0.0, 4.0);
    let floor = block(Vec3::NEG_Y * 0.5, Vec3::new(8.0, 0.5, 8.0));
    let wall = block(Vec3::X, Vec3::new(0.5, 10.0, 8.0));
    let form = Form::Parts(vec![floor, wall]);
    let up = goes(&form, Vec3::ZERO, Vec3::Y, far).unwrap().at;
    assert!(up.distance(Vec3::new(0.5, 3.5, 0.0)) < 1e-4, "{up}");
    let form = Form::Parts(vec![block(Vec3::ZERO, Vec3::splat(8.0))]);
    let own = goes(&form, Vec3::new(7.125, 8.0, 0.0), Vec3::Y, far);
    is_near(own, Vec3::new(8.0, 5.0, 0.0), Vec3::X);
}

#[test]
fn on_a_cloth_it_goes_aslant_as_if_it_were_laid_flat() {
    let [near, far] = [-0.1, 0.1].map(|z| Vec3::Z * z);
    let left = Vec3::X * -0.1;
    for turn in [-1.3, 0.0, 1.6_f32] {
        let way = Quat::from_rotation_z(turn) * Vec3::X;
        let right = way * 0.1;
        let panels = [
            Panel::Four([left + near, near, far, left + far]),
            Panel::Four([near, right + near, right + far, far]),
        ];
        let form = sheet(&panels, 0.03);
        let from = Spot {
            at: Vec3::new(-0.013, 0.0, 0.007),
            out: Vec3::Y,
        };
        for by in [(0.03, 0.03), (0.05, 0.02), (-0.03, 0.05), (-0.06, 0.02)] {
            let by = Vec2::from(by);
            let to = from.at + from.along(by);
            let to = way * to.x + Vec3::Z * to.z;
            let own = form.beside(from, by, &NONE).unwrap().at;
            assert!(own.distance(to) < 1e-5, "{turn} {by}: {own} and not {to}");
        }
    }
}

#[test]
fn on_a_cloth_it_starts_from_the_face_it_lies_on() {
    let (z, up, down) = (Vec3::Z, Vec3::ONE.with_z(0.0), Vec3::new(1.0, -1.0, 0.0));
    let slant = |from: Vec3, by: Vec3| Panel::Four([from, from + by, from + by + z, from + z]);
    let form = sheet(&[slant(Vec3::ZERO, up), slant(Vec3::Y, down)], 4.0);
    for (x, by) in [0.2, 0.7].into_iter().flat_map(|x| [(x, up), (x, down)]) {
        for z in [0.3, 0.6] {
            let y = if by == up { x } else { 1.0 - x };
            let (at, own) = (Vec3::new(x, y, z), Vec3::new(-by.y, by.x, 0.0).normalize());
            for out in [up, Vec3::new(-1.0, 1.0, 0.0)].map(Vec3::normalize) {
                let spot = Spot { at, out };
                let each = [EAST, EAST.perp()].map(|by| form.beside(spot, by, &NONE));
                let mut each = each.into_iter().flatten().peekable();
                assert!(each.peek().is_some());
                assert!(each.all(|to| to.out.dot(own).abs() > 0.999), "{at} {out}");
            }
        }
    }
}

#[test]
fn from_the_fold_of_a_cloth_it_goes_on_along_the_side_it_looks_out_of() {
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let form = sheet(
        &[
            Panel::Four([Vec3::ZERO, x, x + z, z]),
            Panel::Four([Vec3::ZERO, y, y + z, z]),
        ],
        4.0,
    );
    for (out, along) in [(y, x), (x, y)] {
        let spot = Spot { at: z * 0.4, out };
        let each = [EAST, WEST, EAST.perp(), WEST.perp()];
        let to = each.map(|by| form.beside(spot, by, &NONE));
        let far = |own: &Spot| (own.at - spot.at).dot(along);
        let far = to.iter().flatten().map(far).fold(0.0, f32::max);
        assert!((far - 0.01).abs() < 1e-6, "{out}: {to:?}");
    }
}

#[test]
fn along_the_end_of_a_cloth_it_goes_on_if_it_hardly_leaves_it() {
    let (x, z) = (Vec3::X, Vec3::Z);
    let form = sheet(&[Panel::Four([Vec3::ZERO, x, x + z, z])], 4.0);
    let spot = Spot {
        at: x + z * 0.5,
        out: Vec3::Y,
    };
    for along in [-0.0625, 0.0625] {
        let by = Vec2::new(along, 0.0625 * 1e-6);
        assert!(form.beside(spot, by, &NONE).is_some());
        let by = Vec2::new(along, 0.0625 * 1e-5);
        assert!(form.beside(spot, by, &NONE).is_none());
    }
}

#[test]
fn a_ball_smaller_than_a_place_is_one_place_on_top() {
    let radius = 0.002;
    let form = Form::Parts(vec![part(Shape::Ball { radius }, Vec3::ZERO)]);
    let [one, other] = [-0.93, 0.93_f32].map(|turn| {
        let aside = Vec3::new(1.0, 0.0, 1.0).normalize() * turn.sin();
        let out = aside + Vec3::Y * turn.cos();
        Spot {
            at: out * radius,
            out,
        }
    });
    assert_eq!(one.column(0.01).0, other.column(0.01).0);
    assert!(form.joins(&one, &other, &NONE) && form.joins(&other, &one, &NONE));
}
