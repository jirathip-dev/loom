use super::{SIDE, flat, skin, smooth};
use crate::stage::{self, SIZE, gpu, once};
use glam::Quat;
use loom_render::{
    ContactShadows, EnvironmentLight, Flesh, Gpu, Hair, Instance, LampShadows, Mat4, MaterialId,
    MeshId, Scene, Vec3,
};

const LIGHTS: [(&str, bool); 2] = [("the sun", false), ("a lamp", true)];
const RED: [f32; 3] = [0.6, 0.1, 0.0];

fn lit_by(lamp: bool, towards: Vec3, from: Vec3) -> Scene {
    lit_from(lamp.then_some(3.0), towards, from)
}

pub fn lit_from(lamp: Option<f32>, towards: Vec3, from: Vec3) -> Scene {
    let sun = if lamp.is_some() { 0.0 } else { 3.0 };
    let eye = stage::eye(from, Vec3::ZERO, SIZE);
    let mut scene = Scene::new(eye, stage::light(towards, [sun; 3]), [0.0; 3], [0.0; 3]);
    if let Some(far) = lamp {
        scene.point_light(stage::lamp(towards.normalize() * far, [7.0; 3], 30.0));
        scene.lamp_shadows(LampShadows::default());
    }
    scene
}

fn shot(gpu: &mut Gpu, scene: &Scene, far: f32, at: Vec3) -> [u8; 3] {
    let eye = stage::eye(Vec3::Z * far, Vec3::ZERO, SIZE);
    stage::pixel(&stage::shot(gpu, scene), SIZE, &eye, at)
}

fn ear(gpu: &mut Gpu, wide: f32, thin: impl Fn(f32) -> f32) -> MeshId {
    let (mut vertices, indices) = stage::ball(1.0);
    for v in &mut vertices {
        let [x, y, z] = v.at;
        v.at = [x * wide, y * wide, z * 0.005];
        v.normal = Vec3::new(x * 0.005, y * 0.005, z * wide).normalize().into();
        v.uv = [thin(x), 0.0];
    }
    gpu.mesh(&vertices, &indices)
}

fn wall(gpu: &mut Gpu, scene: &mut Scene, towards: Vec3, off: f32) {
    let (vertices, indices) = stage::ball(1.0);
    let ball = gpu.mesh(&vertices, &indices);
    let cloth = stage::felt(gpu, [0.5; 3], 0.0, 0.0);
    let way = towards.normalize();
    let place = Mat4::from_translation(way * (off + 0.1))
        * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, way))
        * Mat4::from_scale(Vec3::new(2.0, 0.1, 2.0));
    scene.draw(ball, cloth, &[Instance::new(place, [1.0; 4])]);
}

#[test]
fn red_light_goes_past_the_edge_of_the_light_and_blue_light_stops_there() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let hard = skin(flat(&mut gpu));
    let soft = Flesh {
        scatter: RED,
        ..hard
    };
    let [hard, soft] = [hard, soft].map(|own| gpu.flesh(&own));
    let (mut vertices, indices) = stage::ball(1.0);
    vertices.iter_mut().for_each(smooth);
    let head = gpu.mesh(&vertices, &indices);
    for (light, lamp) in LIGHTS {
        for contact in [None, Some(ContactShadows::default())] {
            let mut at = |own, place: Vec3| {
                let mut scene = lit_by(lamp, SIDE, Vec3::Z * 3.0);
                scene.draw(head, own, &once(Vec3::ZERO));
                scene.look(stage::look(|look| look.contact = contact));
                shot(&mut gpu, &scene, 3.0, place.normalize())
            };
            let past = Vec3::new(if lamp { -0.2 } else { 0.12 }, 0.0, 1.0);
            let [hard, soft] = [hard, soft].map(|own| at(own, past));
            let what = format!("{light}, {contact:?}: {soft:?} {hard:?}");
            assert!(soft[0] > hard[0] + 20, "{what}");
            assert!(soft[2].abs_diff(hard[2]) <= 2, "{what}");
        }
    }
}

#[test]
fn light_behind_shines_red_through_what_is_thin_alone_and_not_through_a_wall() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let own = Flesh {
        scatter: [0.4, 0.1, 0.05],
        ..skin(flat(&mut gpu))
    };
    let own = gpu.flesh(&own);
    let behind = Vec3::new(0.2, 0.2, -1.0);
    for ((light, lamp), wide) in LIGHTS.into_iter().flat_map(|by| [(by, 0.035), (by, 1.0)]) {
        let ear = ear(&mut gpu, wide, |x| if x < 0.0 { 1.0 } else { 0.0 });
        let far = wide * 3.0 + 0.1;
        let mut glow = |side: f32, blocked: Option<f32>| {
            let mut scene = lit_by(lamp, behind, Vec3::Z * far);
            scene.draw(ear, own, &once(Vec3::ZERO));
            if let Some(off) = blocked {
                wall(&mut gpu, &mut scene, behind, off);
            }
            shot(&mut gpu, &scene, far, Vec3::X * side * wide)
        };
        let (thin, thick) = (glow(-0.4, None), glow(0.4, None));
        let what = format!("{light} on {wide} m: {thin:?} {thick:?}");
        assert!(thin[0] > 20 && thin[0] > thin[2] + 10, "{what}");
        assert!(stage::sum(thick) <= 6, "{what}");
        for off in [0.05, 0.5] {
            let blocked = glow(-0.4, Some(off));
            assert!(stage::sum(blocked) <= 6, "{what} {blocked:?} {off} m off");
        }
    }
}

fn across_an_edge(gpu: &mut Gpu, of: MaterialId, lamp: bool, board: bool) -> Vec<[u8; 3]> {
    let (mut vertices, indices) = stage::plane();
    for v in &mut vertices {
        v.uv = [0.0, 1.0 + v.at[0] * 0.01];
    }
    let level = gpu.mesh(&vertices, &indices);
    let from = Vec3::new(-0.8, 0.7, 0.8);
    let mut scene = lit_by(lamp, Vec3::new(0.0, 1.0, 0.1), from);
    scene.draw(level, of, &once(Vec3::ZERO));
    if board {
        let cloth = stage::felt(gpu, [0.5; 3], 0.0, 0.0);
        let over = stage::pane(Vec3::new(1.5, 0.8, 0.0), 0.0, Vec3::splat(0.15));
        scene.draw(level, cloth, &[over]);
    }
    let image = stage::shot(gpu, &scene);
    let eye = stage::eye(from, Vec3::ZERO, SIZE);
    let places = (0u8..40).map(|i| Vec3::X * (f32::from(i) * 0.01 - 0.2));
    places
        .map(|at| stage::pixel(&image, SIZE, &eye, at))
        .collect()
}

#[test]
fn a_shadow_that_falls_on_skin_has_a_red_edge_and_one_on_hair_has_none() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let skin = Flesh {
        scatter: RED,
        ..skin(flat(&mut gpu))
    };
    let skin = gpu.flesh(&skin);
    let hair = gpu.hair(&Hair {
        colour: [0.4; 3],
        roughness: 0.6,
        shine: 0.0,
    });
    for (light, lamp) in LIGHTS {
        for (what, own, least, most) in [("skin", skin, 15, 255), ("hair", hair, 0, 3)] {
            let open = across_an_edge(&mut gpu, own, lamp, false);
            let seen = across_an_edge(&mut gpu, own, lamp, true);
            let (lit, dark) = (seen[0], seen[39]);
            assert!(stage::sum(dark) <= 3, "{light} on {what}: {dark:?}");
            assert!(lit[0] > 60 && lit[0].abs_diff(open[0][0]) <= 2, "{lit:?}");
            let redder = seen.iter().map(|[r, _, b]| r.saturating_sub(*b)).max();
            let redder = redder.unwrap();
            assert!(
                (least..=most).contains(&redder),
                "{light} on {what}: {redder}"
            );
        }
    }
}

#[test]
fn skin_and_hair_take_the_light_around_them_and_lose_it_in_a_crease() {
    let Some(mut gpu) = gpu(SIZE) else { return };
    let [floor, ball] = stage::meshes(&mut gpu);
    let skin = Flesh {
        scatter: RED,
        ..skin(flat(&mut gpu))
    };
    let skin = gpu.flesh(&skin);
    let hair = gpu.hair(&Hair {
        colour: [0.4; 3],
        roughness: 0.6,
        shine: 0.5,
    });
    let cloth = stage::felt(&mut gpu, [0.5; 3], 0.0, 0.0);
    let from = Vec3::new(0.0, 2.5, 9.0);
    let eye = stage::eye(from, Vec3::ZERO, SIZE);
    for (what, own) in [("skin", skin), ("hair", hair)] {
        let mut seen = |around: bool, over: bool, at: Vec3| {
            let sky = if around { [0.5; 3] } else { [0.0; 3] };
            let flat = if around { [0.0; 3] } else { [0.3; 3] };
            let sun = stage::light(Vec3::Y, [0.0; 3]);
            let mut scene = Scene::new(eye, sun, sky, flat);
            let environment = around.then(EnvironmentLight::default);
            scene.look(stage::look(|look| look.environment = environment));
            scene.draw(floor, own, &once(Vec3::ZERO));
            if over {
                scene.draw(ball, cloth, &once(Vec3::Y));
            }
            stage::pixel(&stage::shot(&mut gpu, &scene), SIZE, &eye, at)
        };
        for around in [false, true] {
            let crease = Vec3::Z * 0.4;
            let (open, closed) = (seen(around, false, crease), seen(around, true, crease));
            assert!(closed[2] + 20 < open[2], "{what}: {closed:?} in {open:?}");
            let redder = closed[0].saturating_sub(closed[2]);
            assert!((redder > 8) == (what == "skin"), "{what}: {closed:?}");
        }
    }
}
