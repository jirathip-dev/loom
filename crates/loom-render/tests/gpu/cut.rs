use crate::stage::{self, assert_alike, eye, felt, once, pane, shot};
use loom_render::{Gpu, Look, MaterialId, MeshId, Scene, Vec3, Water, WaterReflections, Weather};

const SIZE: (u32, u32) = (320, 180);

struct Pond {
    gpu: Gpu,
    shapes: [MeshId; 2],
    cloth: MaterialId,
    water: MaterialId,
}

fn pond() -> Option<Pond> {
    let mut gpu = stage::gpu(SIZE)?;
    (gpu.modules.exposure.min, gpu.modules.exposure.max) = (0.1, 10.0);
    gpu.shadows_in_turn(true);
    Some(Pond {
        shapes: stage::meshes(&mut gpu),
        cloth: felt(&mut gpu, [0.6, 0.3, 0.1], 0.0, 0.5),
        water: gpu.water(&Water::default()),
        gpu,
    })
}

impl Pond {
    fn seen(&mut self, (light, across): (f32, f32), step: u8) -> Vec<u8> {
        let from = Vec3::new(f32::from(step) * 0.01, 2.0, 8.0);
        let sun = stage::light(Vec3::ONE, [light; 3]);
        let mut scene = Scene::new(eye(from, Vec3::ZERO, SIZE), sun, [light; 3], [0.1; 3]);
        scene.look(Look {
            reflections: Some(WaterReflections::default()),
            ..stage::smooth()
        });
        scene.weather(Weather {
            lying: 1.0,
            ..Weather::default()
        });
        let [flat, ball] = self.shapes;
        let mut pool = pane(Vec3::new(0.0, 0.05, 4.0), 0.0, Vec3::splat(0.2));
        pool.tint[3] = 0.0;
        scene.draw(flat, self.cloth, &once(Vec3::ZERO));
        scene.draw(flat, self.water, &[pool]);
        let near = Vec3::new(across, 1.5, 0.0);
        let balls = [near, near * 2.0 - Vec3::Z * 8.0].map(|at| once(at)[0]);
        scene.draw(ball, self.cloth, &balls);
        shot(&mut self.gpu, &scene)
    }
}

const BEFORE: (f32, f32) = (0.2, -2.0);
const AFTER: (f32, f32) = (3.0, 2.0);

#[test]
fn the_frames_after_a_cut_are_a_new_devices() {
    let (Some(mut new), Some(mut used)) = (pond(), pond()) else {
        return;
    };
    for step in 0..12 {
        used.seen(BEFORE, step);
    }
    used.gpu.cut();
    for step in 0..12 {
        let [a, b] = [&mut new, &mut used].map(|pond| pond.seen(AFTER, step));
        assert_alike(&a, &b, &format!("frame {step}"));
    }
}

#[test]
fn without_a_cut_the_last_view_still_shows() {
    let (Some(mut new), Some(mut used)) = (pond(), pond()) else {
        return;
    };
    used.seen(BEFORE, 0);
    let [a, b] = [&mut new, &mut used].map(|pond| pond.seen(AFTER, 0));
    assert!(!stage::alike(&a, &b));
}

#[test]
fn a_cut_forgets_how_far_a_fixed_exposure_had_come() {
    let (Some(mut new), Some(mut used)) = (pond(), pond()) else {
        return;
    };
    let fix = |pond: &mut Pond, gain| {
        let exposure = &mut pond.gpu.modules.exposure;
        (exposure.min, exposure.max) = (gain, gain);
    };
    fix(&mut used, 4.0);
    used.seen(BEFORE, 0);
    fix(&mut new, 0.25);
    fix(&mut used, 0.25);
    for _ in 0..200 {
        used.seen(BEFORE, 0);
    }
    used.gpu.cut();
    for step in 0..16 {
        let [a, b] = [&mut new, &mut used].map(|pond| pond.seen(AFTER, step));
        assert_alike(&a, &b, &format!("frame {step}"));
    }
}
