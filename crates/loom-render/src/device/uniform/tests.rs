use glam::Vec3;
use glam::camera::rh::{proj::directx, view::look_at_mat4};

use super::{CASCADES, SHADOW_SIDE, SceneUniform};
use crate::cases::Cases;
use crate::{Eye, Light, Scene};

fn place(cases: &mut Cases, reach: u16) -> Vec3 {
    let mut any = || f32::from(cases.below(reach * 8 + 1)) / 4.0 - f32::from(reach);
    Vec3::new(any(), any(), any())
}

fn any_scene(cases: &mut Cases) -> (Scene, Vec3) {
    let from = place(cases, 20);
    let eye = Eye {
        view: look_at_mat4(from, from + Vec3::new(1.0, -0.5, 2.0), Vec3::Y),
        proj: directx::perspective(0.9, 1.6, 0.1, 500.0),
    };
    let light = Light {
        towards: cases.pick(&[Vec3::Y, Vec3::new(1.0, 2.0, 0.5), Vec3::new(3.0, 0.5, 0.0)]),
        colour: [0.1, 0.2, 0.3],
    };
    let scene = Scene::new(eye, light, [0.4, 0.5, 0.6], [0.7, 0.8, 0.9]);
    (scene, from)
}

fn slice(eye: &Eye, from: f32, to: f32) -> Vec<Vec3> {
    let back = (eye.proj * eye.view).inverse();
    let mut corners = Vec::new();
    for (x, y) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        let [near, far] = [0.0, 1.0].map(|z| back.project_point3(Vec3::new(x, y, z)));
        let way = (far - near).normalize();
        corners.extend([from, to].map(|metres| near + way * metres.min(near.distance(far))));
    }
    corners
}

#[test]
fn a_cascade_is_a_box_round_its_slice_seen_from_the_sun_and_moves_by_whole_texels() {
    let mut cases = Cases::new(200);
    for (case, range) in [120.0, 240.0, 60.0, 1_200.0, 120.0].into_iter().enumerate() {
        let (scene, _) = any_scene(&mut cases);
        let scene = scene.with_shadow_range(range);
        let sun = scene.light.towards.normalize();
        let made = SceneUniform::new(&scene, None);
        let scale = range / 120.0;
        let back = (range / 4.0).max(60.0);
        let edges = [0.0, 8.0, 30.0, 120.0].map(|metres| metres * scale);
        let balls: [_; CASCADES] = std::array::from_fn(|n| {
            let corners = slice(&scene.eye, edges[n], edges[n + 1]);
            let centre = corners.iter().sum::<Vec3>() / 8.0;
            let far = corners.iter().map(|at| at.distance(centre));
            (centre, far.fold(0.0, f32::max).ceil())
        });
        let depths = balls.map(|(centre, radius)| radius - centre.dot(sun));
        let deepest = depths.into_iter().fold(f32::MIN, f32::max);
        for (n, (cast, (centre, radius))) in made.cascades.into_iter().zip(balls).enumerate() {
            let deep = |towards: f32| cast.project_point3(centre + sun * towards);
            let name = format!("case {case}, cascade {n}");
            let below = deepest + centre.dot(sun);
            let long = radius + back + below;
            let [mid, top, low] = [0.0, radius + back, -below].map(deep);
            let wide = cast.transform_vector3(sun.any_orthonormal_vector());
            let half = f32::from(SHADOW_SIDE) / 2.0;
            let origin = cast.project_point3(Vec3::ZERO).truncate() * half;
            assert!(origin.distance(origin.round()) < 0.05, "{name}: {origin}");
            let fits = mid.truncate().abs().max_element() < 0.5 / half + 1e-4
                && (mid.z - (radius + back) / long).abs() < 1e-3
                && top.z.abs() < 1e-3
                && (low.z - 1.0).abs() < 1e-3
                && (wide.length() * radius - 1.0).abs() < 1e-3;
            assert!(fits, "{name}: radius {radius}, back {back}");
            let up = if sun.y > 0.99 { Vec3::Z } else { Vec3::Y };
            let up = cast.transform_vector3(up);
            assert!(up.x.abs() < 1e-5 && up.y > 0.0, "{name}: {up}");
        }
    }
}
