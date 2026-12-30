use crate::{block, none};
use loom_physics::{Part, Slice, Soft, Vec3, Water, World};

fn stem(radius: f32, bend: f32) -> Soft {
    let ends = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];
    let slices = ends.map(|at: f32| Slice {
        at: Vec3::new(at * 0.12, bend * (at - at * at) * 4.0, 0.0),
        wide: radius * 2.0,
        thick: radius * 2.0,
    });
    Soft::bendy(slices, Vec3::Z, 500.0, 16)
}

#[test]
fn there_is_no_room_for_water_in_a_bendy_thing_however_thick() {
    for grain in [0.003, 0.006] {
        for radius in [0.004, 0.01, 0.02] {
            for bend in [0.0, 0.03] {
                let mut world = World::default();
                let id = world.add_soft(stem(radius, bend));
                let mut water = Water::new(grain);
                water.most = 1.0;
                let within = Part {
                    at: Vec3::new(0.06, bend, 0.0),
                    ..block(Vec3::splat(radius * 0.55)).into()
                };
                let came = water.fill(within, Vec3::ZERO, &world, &none);
                assert_eq!(came, 0.0, "{grain} {radius} {bend}");
                let half = Vec3::new(0.05, 0.05, 0.03);
                let form = Part {
                    at: Vec3::new(0.06, bend, 0.0),
                    ..block(half).into()
                };
                let came = water.fill(form, Vec3::ZERO, &world, &none);
                let stands = std::f32::consts::PI * radius * radius * 0.1;
                let all = 8.0 * half.element_product();
                assert!(came < all - 0.8 * stands, "{grain} {radius}: {came}");
                assert!(came > 0.5 * (all - stands), "{grain} {radius}: {came}");
                assert!(world.soft(id).is_some());
            }
        }
    }
}
