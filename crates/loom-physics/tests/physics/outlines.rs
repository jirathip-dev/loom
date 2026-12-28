use crate::block;
use loom_physics::{Kind, Outline, Part, Piece, Quat, Shape, Vec3, World};
use std::collections::BTreeMap;

const SHAPES: [Shape; 4] = [
    Shape::Ball { radius: 0.3 },
    Shape::Capsule {
        half: 0.5,
        radius: 0.2,
    },
    Shape::Block {
        half: Vec3::new(0.2, 0.3, 0.4),
    },
    Shape::Drum {
        half: 0.25,
        radius: 0.6,
    },
];

fn ways() -> impl Iterator<Item = Vec3> {
    let parts = || (-4_i8..=4).map(f32::from);
    let all = parts().flat_map(move |x| {
        parts().flat_map(move |y| parts().map(move |z| Vec3::new(x + 0.1, y - 0.2, z + 0.3)))
    });
    all.map(Vec3::normalize)
}

fn far(shape: Shape, way: Vec3) -> f32 {
    match shape {
        Shape::Ball { radius } => radius,
        Shape::Capsule { half, radius } => half * way.y.abs() + radius,
        Shape::Block { half } => half.dot(way.abs()),
        Shape::Drum { half, radius } => half * way.y.abs() + radius * way.x.hypot(way.z),
    }
}

fn reach(outline: &Outline, way: Vec3) -> f32 {
    let points = outline.points.iter().map(|at| at.dot(way));
    points.fold(f32::NEG_INFINITY, f32::max) + outline.round
}

#[test]
fn an_outline_reaches_as_far_as_its_shape_every_way() {
    let turn = Quat::from_axis_angle(Vec3::new(1.0, 2.0, -1.0).normalize(), 0.8);
    let at = Vec3::new(3.0, -1.0, 2.0);
    for shape in SHAPES {
        let part = Part {
            at,
            turn,
            ..shape.into()
        };
        let outline = Outline::from(part);
        for way in ways() {
            let want = at.dot(way) + far(shape, turn.inverse() * way);
            let short = want - reach(&outline, way);
            assert!((-1e-5..5e-4).contains(&short), "{shape:?} {way}: {short}");
        }
    }
}

#[test]
fn an_outline_is_closed_and_its_fronts_are_outside() {
    for shape in SHAPES {
        let outline = Outline::from(Part::from(shape));
        let point = |i: u32| outline.points[usize::try_from(i).unwrap()];
        let mut sides: BTreeMap<(u32, u32), i32> = BTreeMap::new();
        for [a, b, c] in outline.triangles.iter().copied() {
            for (from, to) in [(a, b), (b, c), (c, a)].into_iter().filter(|(a, b)| a != b) {
                *sides.entry((from.min(to), from.max(to))).or_default() +=
                    if from < to { 1 } else { -1 };
            }
            let [p, q, r] = [a, b, c].map(point);
            let front = (q - p).cross(r - p);
            assert!(front.dot(p + q + r) >= 0.0, "{shape:?}: {p} {q} {r}");
            assert!(outline.round > 0.0 || front.length() > 0.0, "{shape:?}");
        }
        assert!(sides.values().all(|count| *count == 0), "{shape:?}");
    }
}

#[test]
fn the_outlines_of_a_piece_lie_where_its_parts_are_met() {
    let part = |shape: Shape, at: Vec3| Part { at, ..shape.into() };
    let parts = [
        part(SHAPES[0], Vec3::X * 2.0),
        part(block(Vec3::splat(0.25)), Vec3::X * -1.0),
    ];
    let turn = Quat::from_rotation_y(0.5);
    let piece = Piece::new(Kind::Free, parts).placed(Vec3::Y * 3.0, turn);
    let place = piece.matrix();
    let outlines: Vec<Outline> = piece.outlines().collect();
    assert_eq!(outlines.len(), 2);
    let mut world = World::default();
    world.add(piece);
    for outline in outlines {
        let points = outline.points.iter().map(|at| place.transform_point3(*at));
        let top = points.map(|at| at.y).fold(f32::NEG_INFINITY, f32::max) + outline.round;
        let middle = outline.points.iter().sum::<Vec3>()
            / f32::from(u8::try_from(outline.points.len()).unwrap());
        let over = place.transform_point3(middle) + Vec3::Y * 2.0;
        let met = world.ray(over, Vec3::NEG_Y, 9.0, None).unwrap();
        assert!((met.at.y - top).abs() < 1e-4, "{met:?}, not {top}");
    }
}

#[test]
fn a_part_that_is_no_shape_still_has_a_finite_outline() {
    let part = Part {
        at: Vec3::NAN,
        turn: Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
        ..Shape::Ball { radius: f32::NAN }.into()
    };
    let outline = Outline::from(part);
    assert!(outline.points.iter().all(|at| at.is_finite()));
    assert!(outline.round > 0.0);
}
