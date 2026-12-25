#![forbid(unsafe_code)]

use loom_app::{
    Actions, App, Axis, Bind, Binds, FollowCamera, Gpu, KeyCode, MouseButton, Next, Source, Turn,
};
use loom_render::{
    Coat, CoatId, EnvironmentLight, Figure, Instance, Light, Look, Mat4, Material, MaterialId,
    MeshId, Rim, Scene, Skin, SmoothEdges, Stylised, Vec3, Vertex,
};
use std::f32::consts::TAU;

const ROWS: u16 = 96;
const AROUND: u16 = 96;
const TALL: f32 = 1.5;
const NECK: f32 = 0.88;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Act {
    Turn,
    Tip,
    Bend,
}

struct Demo {
    camera: FollowCamera,
    ground: MeshId,
    body: MeshId,
    coat: CoatId,
    plush: MaterialId,
    floor: MaterialId,
    bend: f32,
}

fn binds() -> Binds<Act> {
    let bind = |act, from, scale| (act, Bind { from, scale });
    let drag = |axis| Source::Drag(MouseButton::Left, axis);
    Binds(vec![
        bind(Act::Turn, drag(Axis::X), 0.01),
        bind(Act::Tip, drag(Axis::Y), 0.01),
        bind(Act::Turn, Source::Key(KeyCode::ArrowLeft), -0.03),
        bind(Act::Turn, Source::Key(KeyCode::ArrowRight), 0.03),
        bind(Act::Bend, Source::Key(KeyCode::Space), 1.0),
    ])
}

fn radius(y: f32) -> f32 {
    let ball = |middle: f32, r: f32| (r * r - (y - middle) * (y - middle)).max(0.0).sqrt();
    ball(0.45, 0.45).max(ball(1.13, 0.37))
}

fn body() -> (Vec<Vertex>, Vec<Skin>, Vec<u32>) {
    let (mut vertices, mut skins, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for row in 0..=ROWS {
        let y = f32::from(row) / f32::from(ROWS) * TALL;
        let slope = (radius(y + 0.01) - radius(y - 0.01)) / 0.02;
        let head = ((y - NECK) / 0.2 + 0.5).clamp(0.0, 1.0);
        for step in 0..AROUND {
            let turn = f32::from(step) / f32::from(AROUND) * TAU;
            let out = Vec3::new(turn.cos(), 0.0, turn.sin());
            vertices.push(Vertex {
                at: (out * radius(y) + Vec3::Y * y).to_array(),
                normal: (out - Vec3::Y * slope).normalize_or(Vec3::Y).to_array(),
                uv: [turn, y],
                colour: if y > NECK {
                    [255, 236, 214, 255]
                } else {
                    [214, 150, 112, 255]
                },
            });
            skins.push(Skin {
                joints: [0, 1, 0, 0],
                weights: [1.0 - head, head, 0.0, 0.0],
            });
        }
    }
    let wide = u32::from(AROUND);
    for row in 0..u32::from(ROWS) {
        for step in 0..wide {
            let (a, b) = (row * wide + step, row * wide + (step + 1) % wide);
            indices.extend([a, a + wide, b, b, a + wide, b + wide]);
        }
    }
    (vertices, skins, indices)
}

fn ground() -> [Vertex; 4] {
    [(-9.0, -9.0), (9.0, -9.0), (9.0, 9.0), (-9.0, 9.0)].map(|(x, z)| Vertex {
        at: [x, 0.0, z],
        normal: [0.0, 1.0, 0.0],
        uv: [x, z],
        colour: [255; 4],
    })
}

impl Demo {
    fn new(gpu: &mut Gpu) -> Self {
        let mut cloth = Material {
            colour: [0.62, 0.5, 0.42],
            sheen: [0.05; 3],
            roughness: 0.9,
            fuzz: 0.5,
            fibre: gpu.texture(&[128, 128, 255, 255], (1, 1)),
            stylised: Stylised {
                wrap: Some(0.5),
                rim: Some(Rim {
                    colour: [1.0, 0.9, 0.8],
                    strength: 0.5,
                }),
                ..Stylised::default()
            },
        };
        let plush = gpu.material(&cloth);
        cloth.colour = [0.3, 0.42, 0.36];
        cloth.stylised = Stylised::default();
        let (vertices, skins, indices) = body();
        let coat = Coat {
            length: 0.05,
            ..Coat::default()
        };
        Self {
            camera: FollowCamera::new(Vec3::Y * 0.7, 0.4, 4.2),
            ground: gpu.mesh(&ground(), &[0, 3, 2, 0, 2, 1]),
            body: gpu.skinned_mesh(&vertices, &skins, &indices),
            coat: gpu.coat(&coat, &coat.roots(&vertices, &indices, &[])),
            plush,
            floor: gpu.material(&cloth),
            bend: 0.0,
        }
    }

    fn scene(&self, (width, height): (u32, u32)) -> Scene {
        let side = |pixels: u32| f32::from(u16::try_from(pixels.max(1)).unwrap_or(u16::MAX));
        let light = Light {
            towards: Vec3::new(-0.6, 0.9, 0.5),
            colour: [2.6, 2.4, 2.1],
        };
        let eye = self.camera.eye(side(width) / side(height));
        let mut scene =
            Scene::new(eye, light, [0.30, 0.36, 0.44], [0.13; 3]).with_shadow_range(20.0);
        let still = Instance::new(Mat4::IDENTITY, [1.0; 4]);
        scene.draw(self.ground, self.floor, &[still]);
        let neck = Mat4::from_translation(Vec3::Y * NECK);
        scene.figure(Figure {
            mesh: self.body,
            material: self.plush,
            at: still,
            palette: vec![
                Mat4::IDENTITY,
                neck * Mat4::from_rotation_z(self.bend * 0.6) * neck.inverse(),
            ],
            coat: Some(self.coat),
        });
        scene.look(Look {
            environment: Some(EnvironmentLight::default()),
            edges: Some(SmoothEdges::default()),
            ..Look::default()
        });
        scene
    }
}

impl App for Demo {
    type Action = Act;

    fn frame(&mut self, turn: &Turn<Act>, gpu: &mut Gpu) -> Next {
        let actions: &Actions<Act> = turn.actions;
        self.camera
            .turn(actions.value(Act::Turn), actions.value(Act::Tip));
        let ease = 1.0 - (-6.0 * turn.dt).exp();
        self.bend += (actions.value(Act::Bend) - self.bend) * ease;
        match gpu.render_ahead(&self.scene(turn.size)) {
            Ok(_) => Next::Go,
            Err(_) => Next::Quit,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn main() -> std::process::ExitCode {
    let window = loom_app::WindowSpec {
        title: "plush".into(),
        size: (960, 600),
    };
    loom_app::run(window, binds(), Demo::new)
}

#[cfg(target_family = "wasm")]
fn main() {
    use loom_render::wgpu::web_sys::{js_sys::futures::spawn_local, wasm_bindgen::JsCast, window};
    let Some(page) = window().and_then(|window| window.document()) else {
        return;
    };
    let canvas = page.get_element_by_id("toy");
    let Some(canvas) = canvas.and_then(|canvas| canvas.dyn_into().ok()) else {
        return;
    };
    spawn_local(async move {
        let Err(why) = loom_app::run_on_canvas(canvas, binds(), Demo::new).await else {
            return;
        };
        if let Some(instead) = page.get_element_by_id("instead") {
            instead.set_text_content(Some(&format!("This toy cannot be drawn here: {why}.")));
        }
    });
}
