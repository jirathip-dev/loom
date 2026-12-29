use crate::cloth::coarse;
use crate::run;
use loom_physics::{Panel, Quat, Soft, Vec3, World};

type Corners = [Vec3; 4];

fn from_other_side([a, b, c, d]: Corners) -> Corners {
    [a, d, c, b]
}

fn square(from: Vec3, along: Vec3, across: Vec3) -> Corners {
    [from, from + along, from + along + across, from + across]
}

fn blown(panels: &[Corners], wind: Vec3) -> (Soft, Vec<Vec3>) {
    let soft = Soft::cloth(panels.iter().copied(), coarse());
    let mut world = World::default();
    world.gravity = Vec3::ZERO;
    let id = world.add_soft(soft.clone());
    world.blow(id, &|_| wind);
    run(&mut world, 1, &|_| f32::NEG_INFINITY);
    let velocity = world.soft(id).unwrap().velocity();
    let now = world.soft(id).unwrap().places();
    let each = soft.places().iter().zip(now);
    let mut gone: Vec<(Vec3, Vec3)> = each.map(|(was, is)| (*was, *is - *was)).collect();
    gone.sort_by(|(one, _), (other, _)| {
        let along = |axis: usize| one[axis].total_cmp(&other[axis]);
        along(0).then(along(1)).then(along(2))
    });
    let gone = gone.into_iter().map(|(_, gone)| gone);
    (soft, gone.chain([velocity]).collect())
}

fn forms() -> [(&'static str, Vec<Corners>); 5] {
    let (x, y, z) = (Vec3::X * 0.1, Vec3::Y * 0.1, Vec3::Z * 0.1);
    let flat = [0.0, 1.0, 2.0].map(|at| square(x * at, x, z));
    let ring = [
        square(Vec3::ZERO, x, z),
        square(x, y, z),
        square(x + y, -x, z),
        square(y, -y, z),
    ];
    [
        ("two in a row", flat[..2].to_vec()),
        ("three in a row", flat.to_vec()),
        ("a ridge", vec![flat[0], square(x, y, z)]),
        ("a fin on a sheet", vec![square(x, y, z), flat[0], flat[1]]),
        ("a box without ends", ring.to_vec()),
    ]
}

#[test]
fn it_does_not_matter_to_the_wind_which_way_round_each_panel_is_told() {
    for (name, panels) in forms() {
        for wind in [Vec3::Y * 10.0, Vec3::new(3.0, -6.0, 2.0), Vec3::Y * 20.0] {
            let (_, first) = blown(&panels, wind);
            for turned in 1..1_u32 << panels.len() {
                let each = (0_u32..).zip(&panels);
                let each = each.map(|(at, panel)| {
                    if turned >> at & 1 == 1 {
                        from_other_side(*panel)
                    } else {
                        *panel
                    }
                });
                let (_, other) = blown(&each.collect::<Vec<Corners>>(), wind);
                assert_eq!(first.len(), other.len());
                for (one, other) in first.iter().zip(&other) {
                    let off = one.distance(*other);
                    assert!(
                        off < 1e-3 * wind.length(),
                        "{name}, {turned:b} turned, in {wind}: {one} and {other}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_seam_catches_the_wind_as_the_middle_of_one_panel_does() {
    let (x, z) = (Vec3::X * 0.1, Vec3::Z * 0.1);
    let one = square(Vec3::ZERO, x * 2.0, z);
    let two = [square(Vec3::ZERO, x, z), from_other_side(square(x, x, z))];
    let speed = |panels: &[Corners]| *blown(panels, Vec3::Y * 10.0).1.last().unwrap();
    let (one, two) = (speed(&[one]), speed(&two));
    assert!(one.y > 4.0 && one.distance(two) < 0.01, "{one} and {two}");
}

#[test]
fn each_place_has_a_way_out_whichever_way_round_the_panels_are_told() {
    for (name, panels) in forms() {
        for turned in 0..1_u32 << panels.len() {
            let each = (0_u32..).zip(&panels);
            let each = each.map(|(at, panel)| {
                if turned >> at & 1 == 1 {
                    from_other_side(*panel)
                } else {
                    *panel
                }
            });
            let soft = Soft::cloth(each, coarse());
            for (at, out) in soft.skin() {
                assert!(
                    (out.length() - 1.0).abs() < 1e-3,
                    "{name}, {turned:b}: {out} at {at}"
                );
            }
        }
    }
}

#[test]
fn a_band_with_a_half_turn_and_one_folded_flat_have_a_way_out_all_over() {
    let ends = (0..=12_u8).map(|at| {
        let turn = f32::from(at % 12) * std::f32::consts::TAU / 12.0;
        let out = Quat::from_rotation_y(turn);
        let across = out * (Quat::from_rotation_z(turn * 0.5) * (Vec3::Y * 0.05));
        let across = if at == 12 { -across } else { across };
        [out * Vec3::X * 0.3 - across, out * Vec3::X * 0.3 + across]
    });
    let ends: Vec<[Vec3; 2]> = ends.collect();
    let band = ends.windows(2).map(|pair| {
        let [[a, b], [d, c]] = [pair[0], pair[1]];
        Panel::from([a, b, c, d])
    });
    let (x, z) = (Vec3::X * 0.1, Vec3::Z * 0.1);
    let folded = [square(Vec3::ZERO, x, z), square(Vec3::ZERO, x * 1.5, z)];
    let forms = [Soft::cloth(band, coarse()), Soft::cloth(folded, coarse())];
    for soft in forms {
        for (at, out) in soft.skin() {
            assert!((out.length() - 1.0).abs() < 1e-3, "{out} at {at}");
        }
    }
}
