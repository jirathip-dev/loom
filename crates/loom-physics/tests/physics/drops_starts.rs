use crate::drops::{dropped, hover};
use crate::drops_sure::{SHAPES, off};
use crate::{block, cube};
use loom_physics::{Kind, Piece, Quat, Shape, Vec3, World};

fn nearest(world: &World, shapes: &[Shape], at: Vec3) -> f32 {
    let each = world.pieces().zip(shapes);
    let each = each.map(|((_, piece), shape)| off(piece, *shape, at));
    each.fold(f32::INFINITY, f32::min)
}

#[test]
fn a_drop_that_starts_in_things_lands_at_once_on_the_outside_of_all() {
    let tilted = Quat::from_rotation_z(0.3) * Quat::from_rotation_x(0.2);
    let box_ = cube(0.05);
    let row = (0..9_u8).map(|i| (box_, Vec3::X * (f32::from(i) * 0.09 - 0.36)));
    let corners = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
    let four = corners.map(|(x, z)| (box_, Vec3::new(x, 0.0, z) * 0.045));
    let close = [Vec3::ZERO, Vec3::X * 0.001, Vec3::Z * 0.002].map(|at| (box_, at));
    let mut heaps: Vec<Vec<(Shape, Vec3)>> = vec![row.collect(), four.to_vec(), close.to_vec()];
    heaps.extend(SHAPES.map(|shape| vec![(shape, Vec3::ZERO)]));
    heaps.push(vec![
        (block(Vec3::new(0.1, 0.01, 0.1)), Vec3::ZERO),
        (SHAPES[0], Vec3::X * 0.03),
    ]);
    for (i, heap) in heaps.iter().enumerate() {
        for turn in [Quat::IDENTITY, tilted] {
            let mut world = World::default();
            let shapes: Vec<Shape> = heap.iter().map(|own| own.0).collect();
            for (shape, at) in heap {
                world.add(Piece::new(Kind::Fixed, [*shape]).placed(turn * *at, turn));
            }
            for from in [
                Vec3::ZERO,
                Vec3::new(0.001, 0.01, -0.002),
                Vec3::X * 0.004,
                Vec3::new(0.02, 0.003, 0.01),
            ] {
                for speed in [0.0, 0.2, 5.0] {
                    let mut drops = dropped(turn * from, 0.001, Vec3::NEG_Y * speed);
                    drops.liquid.tension = 10.0;
                    let what = format!("{i} {turn} {from} {speed}");
                    let gap = |at: Vec3| nearest(&world, &shapes, at);
                    if gap(turn * from) > 0.0009 {
                        continue;
                    }
                    let landing = hover(&mut drops, &world, 1)[0];
                    let out = gap(landing.at + landing.normal * 0.001) - 0.001;
                    let what = format!("{what}: {landing:?} out {out}");
                    assert!(gap(landing.at).abs() < 2e-5 && out.abs() < 1e-4, "{what}");
                    assert!(landing.at.length() < 0.08 && landing.after < 1e-6, "{what}");
                    hover(&mut drops, &world, 5);
                    assert!(drops.beads().all(|bead| gap(bead.at) > -1e-4), "{what}");
                }
            }
        }
    }
}
