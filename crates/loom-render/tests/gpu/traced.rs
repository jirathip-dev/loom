use crate::modules::{DEFAULT_LIST, ran, recorded, two_draws};
use crate::stage::plush::{Plush, plush};
use crate::stage::{self, SIZE, assert_alike, once, total_apart};
use glam::Quat;
use loom_render::recipe::{DEPTH, FullscreenPass, Recipe, Shared};
use loom_render::{
    Attach, CASCADES, ContactShadows, Decal, Device, Flesh, Gpu, Hair, Instance, Look, Mat4,
    MaterialId, MeshId, Scene, SmoothEdges, Target, TargetSpec, Vec2, Vec3, Water, Weather, wgpu,
};
use std::f32::consts::FRAC_PI_2;

const SHARE: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Writes {
    Nothing,
    Shade(bool),
    Both(bool),
}

struct Made {
    gpu: Gpu,
    shade: Target,
    instead: Target,
    passes: [FullscreenPass; 2],
    plush: Plush,
    surfaces: [MaterialId; 3],
}

impl Made {
    fn new() -> Option<Self> {
        stage::gpu(SIZE).map(|gpu| Self::of(gpu, true))
    }

    fn of(mut gpu: Gpu, traced: bool) -> Self {
        let layers = u32::try_from(CASCADES).unwrap();
        let shade = gpu.target(TargetSpec::screen("shade", SHARE));
        let instead = gpu.target(TargetSpec::fixed("no map", DEPTH, (1, 1), layers));
        if traced {
            gpu.modules.lit = (gpu.modules.lit).with_traced(&gpu.device, shade, instead);
        }
        let pass = |say: &str| {
            let text = format!(
                "@fragment fn fs_main() -> @location(0) vec4<f32> {{ return vec4<f32>({say}); }}"
            );
            let recipe = Recipe::screen("shade", &text, SHARE);
            FullscreenPass::new(&gpu.device, &[], Shared::Effects, recipe)
        };
        let passes = ["0.0", "1.0"].map(pass);
        let plush = plush(&mut gpu);
        let plain = stage::felt(&mut gpu, [0.5; 3], 0.3, 0.3);
        let shiny = stage::surface(&mut gpu, [0.6, 0.5, 0.2], [0.0; 3], [0.3, 1.0]);
        let water = gpu.water(&Water::default());
        Self {
            gpu,
            shade,
            instead,
            passes,
            plush,
            surfaces: [plain, shiny, water],
        }
    }

    fn scene(&self) -> Scene {
        let eye = stage::eye(Vec3::new(0.0, 9.0, 20.0), Vec3::Y * 0.4, SIZE);
        let light = stage::light(Vec3::new(-0.9, 0.8, 0.45), [3.0; 3]);
        let mut scene = Scene::new(eye, light, [0.3; 3], [0.2; 3]);
        let plush = &self.plush;
        scene.draw(plush.ground, plush.floor, &once(Vec3::ZERO));
        for (material, x) in self.surfaces.into_iter().zip([-2.0, -0.6, 0.8]) {
            scene.draw(plush.ball, material, &once(Vec3::new(x, 0.7, 0.8)));
        }
        scene.figure(plush.tube(Vec3::new(0.0, 0.8, -1.0), 0.6, true));
        scene.figure(plush.ball(Vec3::new(2.2, 0.7, 0.5), false));
        scene
    }

    fn shot(&mut self, scene: &Scene, writes: Writes) -> Vec<u8> {
        let (shade, instead) = (self.shade, self.instead);
        let [dark, light] = &mut self.passes;
        let mut frame = self.gpu.device.frame(scene).unwrap().unwrap();
        self.gpu.modules.record_around(&mut frame, |frame| {
            if let Writes::Shade(sun) | Writes::Both(sun) = writes {
                let pass = if sun { &mut *light } else { &mut *dark };
                pass.record(frame, Attach::clear(shade), &[]);
            }
            if let Writes::Both(_) = writes {
                for layer in (0..).take(CASCADES) {
                    drop(frame.pass("no map", None, Some(Attach::clear(instead).layer(layer))));
                }
            }
        });
        frame.submit().unwrap();
        self.gpu.pixels().unwrap()
    }
}

type Change = fn(&mut Scene);

const LOOKS: [(&str, Change); 4] = [
    ("the default look", |_| {}),
    ("one decal", |scene| {
        let (at, size) = (Vec3::new(-1.0, 0.0, 1.5), Vec2::splat(0.8));
        scene.decal(Decal::ground(at, size, 0.3, 0.4, [0.9, 0.1, 0.1, 1.0]));
    }),
    ("rain", |scene| {
        scene.weather(Weather {
            rain: 0.0,
            snow: 0.0,
            wet: 1.0,
            lying: 0.0,
        });
    }),
    ("contact shadows", |scene| {
        scene.look(stage::look(|look| {
            look.contact = Some(ContactShadows { length: 1.0 });
        }));
    }),
];

#[test]
fn where_a_traced_shade_is_dark_the_sun_is_gone_on_every_surface() {
    let Some(mut made) = Made::new() else {
        return;
    };
    for (what, change) in LOOKS {
        let mut scene = made.scene();
        change(&mut scene);
        let dark = made.shot(&scene, Writes::Both(false));
        let mapped = made.shot(&scene, Writes::Nothing);
        let lost = total_apart(&dark, &mapped);
        assert!(lost > 20_000, "{what}: no sun to lose, {lost}");
        let upright = Mat4::from_translation(Vec3::NEG_X * 20.0) * Mat4::from_rotation_z(FRAC_PI_2);
        let wall = Instance::new(upright * Mat4::from_scale(Vec3::splat(8.0)), [1.0; 4]);
        scene.draw(made.plush.ground, made.plush.floor, &[wall]);
        let walled = made.shot(&scene, Writes::Nothing);
        assert_alike(&dark, &walled, what);
    }
}

#[test]
fn where_a_traced_shade_is_light_no_surface_has_a_shadow() {
    let Some(mut made) = Made::new() else {
        return;
    };
    for (what, change) in LOOKS {
        let mut scene = made.scene();
        change(&mut scene);
        let light = made.shot(&scene, Writes::Both(true));
        let mapped = made.shot(&scene, Writes::Nothing);
        let lost = total_apart(&light, &mapped);
        assert!(lost > 20_000, "{what}: no shadow to lose, {lost}");
        let mut free = made.scene().with_shadow_range(0.1);
        if what != "contact shadows" {
            change(&mut free);
        }
        let free = made.shot(&free, Writes::Nothing);
        assert_alike(&light, &free, what);
    }
}

const BEHIND: Vec3 = Vec3::new(0.1, 0.2, -1.0);

struct Living {
    skin: MaterialId,
    hair: MaterialId,
    meshes: [MeshId; 2],
}

fn living(gpu: &mut Gpu) -> Living {
    let pores = gpu.texture(&[128, 128, 255, 255], (1, 1));
    let skin = gpu.flesh(&Flesh {
        colour: [0.6; 3],
        scatter: [0.8, 0.5, 0.3],
        roughness: 0.6,
        oil: 0.3,
        pores,
        tiles: 3.0,
        depth: 0.0,
    });
    let hair = gpu.hair(&Hair {
        colour: [0.6; 3],
        roughness: 0.4,
        shine: 1.0,
    });
    let (round, order) = stage::ball(0.6);
    let meshes = [0.0, 1.0].map(|thin| {
        let mut own = round.clone();
        for v in &mut own {
            v.uv = [thin, 0.0];
            if thin > 0.0 {
                v.at[2] *= 0.02;
                let [x, y, z] = v.normal;
                v.normal = Vec3::new(x * 0.02, y * 0.02, z).normalize().into();
            }
        }
        gpu.mesh(&own, &order)
    });
    Living { skin, hair, meshes }
}

impl Living {
    fn scene(&self, towards: Vec3) -> Scene {
        let eye = stage::eye(Vec3::Z * 5.0, Vec3::ZERO, SIZE);
        let mut scene = Scene::new(eye, stage::light(towards, [3.0; 3]), [0.0; 3], [0.0; 3]);
        let [round, thin] = self.meshes;
        for (mesh, own, x) in [
            (round, self.skin, -1.4),
            (thin, self.skin, 0.0),
            (round, self.hair, 1.4),
        ] {
            scene.draw(mesh, own, &once(Vec3::X * x));
        }
        scene
    }
}

fn only_bodies(image: &[u8]) -> Vec<u8> {
    let eye = stage::eye(Vec3::Z * 5.0, Vec3::ZERO, SIZE);
    let about = [-1.4, 0.0, 1.4].into_iter().flat_map(|x| {
        let (x, y) = stage::place(SIZE, &eye, Vec3::X * x);
        (y - 28..y + 28).flat_map(move |y| (x - 28..x + 28).map(move |x| (x, y)))
    });
    about.flat_map(|at| stage::texel(image, SIZE, at)).collect()
}

#[test]
fn skin_and_hair_behind_a_wall_are_as_dark_by_a_traced_shade_as_by_the_map() {
    let Some(mut made) = Made::new() else {
        return;
    };
    let living = living(&mut made.gpu);
    for towards in [BEHIND, Vec3::new(-1.0, 0.2, 0.1), Vec3::new(-1.0, 0.3, 0.9)] {
        for (what, change) in LOOKS {
            let what = format!("{what}, the sun at {towards}");
            let mut scene = living.scene(towards);
            change(&mut scene);
            let free = made.shot(&scene, Writes::Nothing);
            let way = towards.normalize();
            let wall = Mat4::from_translation(way * 3.6)
                * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, way))
                * Mat4::from_scale(Vec3::splat(4.0));
            let wall = Instance::new(wall, [1.0; 4]);
            scene.draw(made.plush.ground, made.plush.floor, &[wall]);
            let mapped = made.shot(&scene, Writes::Nothing);
            let [free, mapped] = [free, mapped].map(|image| only_bodies(&image));
            let lost = total_apart(&free, &mapped);
            assert!(lost > 20_000, "{what}: no sun to lose, {lost}");
            let traced = only_bodies(&made.shot(&scene, Writes::Both(false)));
            assert_alike(&traced, &mapped, &what);
        }
    }
}

#[test]
fn light_goes_round_skin_and_through_it_where_no_ray_gets_to_the_sun() {
    let Some(mut made) = Made::new() else {
        return;
    };
    let living = living(&mut made.gpu);
    let mut scene = living.scene(BEHIND);
    let mapped = made.shot(&scene, Writes::Nothing);
    let traced = made.shot(&scene, Writes::Both(false));
    let eye = stage::eye(Vec3::Z * 5.0, Vec3::ZERO, SIZE);
    let lit = |image: &[u8], at: Vec3| stage::sum(stage::pixel(image, SIZE, &eye, at));
    for (what, at) in [
        ("round", Vec3::new(-1.4, 0.55, 0.0)),
        ("through", Vec3::ZERO),
    ] {
        let (own, usual) = (lit(&traced, at), lit(&mapped, at));
        assert!(
            own > 40 && own.abs_diff(usual) <= 6,
            "{what}: {own} {usual}"
        );
    }
    scene = living.scene(Vec3::new(0.1, 0.2, 1.0));
    let dark = made.shot(&scene, Writes::Both(false));
    for x in [-1.4, 0.0, 1.4] {
        let own = lit(&dark, Vec3::X * x);
        assert!(own <= 6, "{own} at {x}, where the rays say it is dark");
    }
}

#[test]
fn a_shade_that_a_frame_did_not_write_leaves_the_picture_as_it_was() {
    let (Some(mut made), Some(gpu)) = (Made::new(), stage::gpu(SIZE)) else {
        return;
    };
    let mut usual = Made::of(gpu, false);
    for (what, change) in LOOKS {
        let mut scene = made.scene();
        change(&mut scene);
        made.shot(&scene, Writes::Both(false));
        let own = made.shot(&scene, Writes::Nothing);
        usual.shot(&scene, Writes::Nothing);
        let usual = usual.shot(&scene, Writes::Nothing);
        assert_alike(&own, &usual, what);
    }
}

#[test]
fn a_shade_alone_is_read_beside_the_shadow_map() {
    let Some(mut made) = Made::new() else {
        return;
    };
    let scene = made.scene();
    let mapped = made.shot(&scene, Writes::Nothing);
    let beside = made.shot(&scene, Writes::Shade(true));
    assert_alike(&beside, &mapped, "light in the sun");
    let dark = made.shot(&scene, Writes::Both(false));
    assert_alike(&made.shot(&scene, Writes::Shade(false)), &dark, "dark");
}

#[test]
fn a_module_recorded_around_the_list_runs_just_before_its_lit_pass() {
    let (mut gpu, scene) = recorded();
    let hdr = gpu.modules.lit.hdr;
    let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
    gpu.modules.record_around(&mut frame, |frame| {
        drop(frame.pass("more", Some(Attach::clear(hdr)), None));
    });
    frame.submit().unwrap();
    let mut want = DEFAULT_LIST.to_vec();
    let lit = want.iter().position(|line| line.0 == "lit").unwrap();
    want.insert(lit, ("more", Some("hdr"), None, 0));
    assert_eq!(ran(&gpu.device), want);
}

#[test]
fn what_moved_is_drawn_once_and_before_what_is_recorded_around_the_list() {
    for (follows, edges) in [(true, false), (true, true), (false, true), (false, false)] {
        let mut gpu = Gpu::recording(SIZE).unwrap();
        gpu.follow_moves(follows);
        let plush = plush(&mut gpu);
        let moved = gpu.modules.motion.moved;
        for (at, goes) in [(0.0, false), (0.2, true), (0.2, false)] {
            let figure = plush.ball(Vec3::new(at, 0.7, 0.0), true);
            let mut scene = plush.scene(Vec3::new(0.0, 2.0, 5.0), Vec3::ZERO, SIZE, [figure]);
            scene.look(Look {
                edges: edges.then(SmoothEdges::default),
                ..Look::default()
            });
            let known = goes && (follows || edges);
            let mut told = None;
            let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
            (gpu.modules).record_around(&mut frame, |frame| told = Some(frame.wrote(moved)));
            frame.submit().unwrap();
            assert_eq!(told, Some(known), "{follows} {edges} {at} {goes}");
            let drawn = ran(&gpu.device)
                .iter()
                .filter(|line| line.1 == Some("moved"))
                .count();
            assert_eq!(drawn, usize::from(known), "{follows} {edges} {at} {goes}");
        }
    }
}

#[test]
fn a_gpu_from_a_device_of_the_callers_draws_the_default_list() {
    let mut gpu = Gpu::from(Device::recording(SIZE).unwrap());
    let scene = two_draws(&mut gpu);
    gpu.render(&scene).unwrap();
    assert_eq!(ran(&gpu.device), DEFAULT_LIST);
}
