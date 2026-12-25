use crate::stage::{self, eye, felt};
use loom_render::{Gpu, Instance, Mat4, MaterialId, MeshId, Scene, Vec2, Vec3, Wind};
use std::f32::consts::{FRAC_PI_2, PI};

const SIZE: (u32, u32) = (320, 180);

struct Meadow {
    gpu: Gpu,
    ground: MeshId,
    stalk: MeshId,
    matte: [MaterialId; 2],
}

fn meadow() -> Option<Meadow> {
    let mut gpu = stage::gpu(SIZE)?;
    let [ground, _] = stage::meshes(&mut gpu);
    let (at, order) = stage::ball(1.0);
    let thin = Vec3::new(0.15, 1.0, 0.15);
    let raised = at.into_iter().map(|mut corner| {
        corner.at = ((Vec3::from_array(corner.at) + Vec3::Y) * thin).to_array();
        corner
    });
    let stalk = gpu.mesh(&raised.collect::<Vec<_>>(), &order);
    let matte = [[0.7; 3], [0.0, 0.6, 0.0]].map(|c| felt(&mut gpu.device, c, 0.0, 0.0));
    Some(Meadow {
        gpu,
        ground,
        stalk,
        matte,
    })
}

impl Meadow {
    fn seen(&mut self, turn: f32, wind: Wind) -> Vec<u8> {
        let sun = stage::light(Vec3::new(0.0, 1.0, 1.0), [3.0; 3]);
        let eye = eye(Vec3::new(0.0, 9.0, 0.1), Vec3::ZERO, SIZE);
        let mut scene = Scene::new(eye, sun, [0.4; 3], [0.1; 3]);
        let [grey, green] = self.matte;
        scene.draw(self.ground, grey, &stage::once(Vec3::ZERO));
        let stalk = Instance {
            sway: 0.1,
            ..Instance::new(Mat4::from_rotation_y(turn), [1.0; 4])
        };
        scene.draw(self.stalk, green, &[stalk]);
        scene.wind(wind);
        stage::shot(&mut self.gpu, &scene)
    }
}

fn middle(image: &[u8], is: impl Fn(&[u8]) -> bool) -> f32 {
    let wide = usize::try_from(SIZE.0).unwrap();
    let across = |at: usize| f32::from(u16::try_from(at % wide).unwrap());
    let found = image.chunks(4).enumerate().filter(|(_, pixel)| is(pixel));
    let (sum, count) = found.fold((0.0, 0.0), |(sum, count), (at, _)| {
        (sum + across(at), count + 1.0)
    });
    assert!(count > 20.0, "{count} pixels");
    sum / count
}

#[test]
fn a_plant_and_its_shadow_lean_down_the_wind_however_the_plant_is_turned() {
    let Some(mut meadow) = meadow() else { return };
    let blows = |x: f32| Wind {
        along: Vec2::X * x,
        speed: 8.0,
        gusts: 0.0,
    };
    let still = meadow.seen(0.0, Wind::default());
    let green = |pixel: &[u8]| pixel[1] > pixel[0].saturating_add(40);
    let dark = |pixel: &[u8]| pixel[1] < 120 && pixel[1].abs_diff(pixel[0]) < 12;
    let [plant, shadow] = [middle(&still, green), middle(&still, dark)];
    for turn in [0.0, FRAC_PI_2, PI] {
        for way in [1.0, -1.0] {
            let image = meadow.seen(turn, blows(way));
            let moved = [middle(&image, green) - plant, middle(&image, dark) - shadow];
            let both = moved.iter().all(|by| by * way > 3.0);
            assert!(both, "turned {turn}, wind {way}: {moved:?}");
        }
    }
}
