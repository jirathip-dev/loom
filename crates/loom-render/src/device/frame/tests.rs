mod ahead;
mod missed;

use glam::{Mat4, Vec3};

use super::{Attach, Pass};
use crate::device::effects::jitter;
use crate::device::{Device, TargetSpec};
use crate::effects::tests::scene;
use crate::recipe::{HDR, Recipe, pipeline_into, wgsl};
use crate::{
    Eye, Figure, GpuError, Instance, MaterialId, MeshId, Scene, SmoothEdges, Translucent, Vertex,
    Water,
};

fn triangles(device: &mut Device, count: u32) -> MeshId {
    let corner = |x, y| Vertex {
        at: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0; 2],
        colour: [255; 4],
    };
    let corners = [corner(0.0, 0.0), corner(1.0, 0.0), corner(0.0, 1.0)];
    device.mesh(&corners, &[0, 1, 2].repeat(usize::try_from(count).unwrap()))
}

fn at(x: f32) -> Instance {
    Instance::new(Mat4::from_translation(Vec3::X * x), [1.0; 4])
}

struct Stage {
    device: Device,
    meshes: [MeshId; 2],
    cloth: MaterialId,
    glass: MaterialId,
    edges: Option<SmoothEdges>,
}

fn stage() -> Stage {
    staged(Device::recording((64, 32)).unwrap())
}

fn staged(mut device: Device) -> Stage {
    Stage {
        meshes: [2, 5].map(|count| triangles(&mut device, count)),
        cloth: device.water(&Water::default()),
        glass: device.translucent(&Translucent {
            colour: [1.0; 4],
            glow: [0.0; 3],
            edge: 1.0,
        }),
        edges: None,
        device,
    }
}

impl Stage {
    fn scene(&self) -> Scene {
        let mut scene = scene();
        scene.eye.proj = Mat4::from_scale(Vec3::splat(0.1));
        scene.look.edges = self.edges;
        let [small, large] = self.meshes;
        scene.draw(small, self.cloth, &[at(1.0), at(2.0)]);
        scene.draw(large, self.cloth, &[]);
        scene.draw(large, self.cloth, &[at(3.0)]);
        scene.translucent(small, self.glass, &[at(4.0)]);
        scene.figure(Figure {
            mesh: large,
            material: self.cloth,
            at: at(5.0),
            palette: Vec::new(),
            coat: None,
        });
        scene
    }
}

#[test]
fn a_frame_lists_its_draws_its_figures_and_its_instances_in_one_row() {
    let mut stage = stage();
    let scene = stage.scene();
    let [small, large] = stage.meshes;
    let frame = stage.device.frame(&scene).unwrap().unwrap();
    let content = &frame.content.stood;
    let spans = content
        .draws
        .iter()
        .map(|span| (span.mesh, span.instances.clone()));
    let want = [(small, 0..2), (large, 2..2), (large, 2..3), (large, 4..5)];
    assert_eq!(spans.collect::<Vec<_>>(), want);
    let places = content.balls.iter().map(|ball| ball.centre.x);
    assert_eq!(places.collect::<Vec<_>>(), [1.5, 2.5, 3.5, 0.0, 5.5]);
    assert!(frame.features().transparent);
    assert_eq!(frame.figures(), (false, false));
    let stats = frame.submit().unwrap();
    assert_eq!((stats.draws, stats.triangles), (4, 2 * 2 + 5 + 5));
    assert!(stats.cpu_ms >= 0.0 && stats.gpu_ms >= 0.0);
}

fn smoothed(mesh: MeshId, stage: &Stage, places: &[f32]) -> Scene {
    let mut scene = scene();
    scene.eye.proj = Mat4::from_scale(Vec3::splat(0.01));
    let all: Vec<_> = places.iter().map(|x| at(*x)).collect();
    scene.draw(stage.meshes[0], stage.cloth, &[at(1.0)]);
    scene.draw(mesh, stage.cloth, &all);
    scene.look.edges = Some(SmoothEdges::default());
    scene
}

#[test]
fn of_many_copies_only_the_one_that_went_is_told_as_moved() {
    let mut stage = stage();
    let [_, large] = stage.meshes;
    let row: Vec<f32> = (0..40_u8).map(f32::from).collect();
    let mut gone = row.clone();
    gone[21] += 0.4;
    let mut fewer = gone.clone();
    fewer.remove(3);
    let steps = [
        (&row, 0, "the first"),
        (&row, 0, "as it was"),
        (&gone, 1, "one went"),
        (&gone, 0, "and stays"),
        (&fewer, 0, "one is taken away before it"),
    ];
    for (places, moved, what) in steps {
        let scene = smoothed(large, &stage, places);
        let frame = stage.device.frame(&scene).unwrap().unwrap();
        let bodies = frame.content.moves.bodies.iter();
        let rows = bodies.map(|body| body.rows.len()).sum::<usize>();
        assert_eq!(rows, moved, "{what}");
        assert_eq!(frame.moved(), (moved > 0, false), "{what}");
        frame.submit().unwrap();
    }
}

#[test]
fn a_ball_is_of_the_mesh_drawn_now_and_of_the_last_frame_that_was_submitted() {
    let mut stage = stage();
    let corner = |x| Vertex {
        at: [x, 0.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        uv: [0.0; 2],
        colour: [255; 4],
    };
    let long = stage.device.mesh(&[0.0, 1.0, 9.0].map(corner), &[0, 1, 2]);
    let [_, short] = stage.meshes;
    let mut middle = |mesh, x: f32, submits: bool| {
        let scene = smoothed(mesh, &stage, &[x]);
        let frame = stage.device.frame(&scene).unwrap().unwrap();
        let stood = &frame.content.stood;
        let told = (stood.balls[1].centre.x, stood.still[1]);
        if submits {
            frame.submit().unwrap();
        }
        told
    };
    assert_eq!(middle(short, 2.0, true), (2.5, false));
    assert_eq!(middle(long, 2.0, false), (6.5, false), "another mesh");
    assert_eq!(middle(short, 2.0, false), (2.5, true), "that was dropped");
    assert_eq!(middle(short, 3.0, false), (3.5, false), "it went");
    assert_eq!(
        middle(short, 2.0, true),
        (2.5, true),
        "that was dropped too"
    );
    stage.device.cut();
    let scene = smoothed(short, &stage, &[2.0]);
    let frame = stage.device.frame(&scene).unwrap().unwrap();
    assert_eq!(frame.content.stood.still, [false; 2], "after a cut");
}

#[test]
fn a_draw_of_what_is_not_on_the_device_is_an_error() {
    let mut stage = stage();
    let [small, _] = stage.meshes;
    let mut wrong = scene();
    wrong.draw(small, MaterialId(9), &[]);
    let told = stage.device.frame(&wrong).err().unwrap();
    assert_eq!(told, crate::GpuError::UnknownMaterial(MaterialId(9)));
    stage.device.free(small);
    let told = stage.device.frame(&stage.scene()).err().unwrap();
    assert_eq!(told, crate::GpuError::FreedMesh(small));
}

#[test]
fn a_pass_logs_its_targets_and_counts_its_draws() {
    let mut stage = stage();
    let scene = stage.scene();
    let hdr = stage.device.target(TargetSpec::screen("hdr", HDR));
    let other = stage.device.target(TargetSpec::screen("other", HDR));
    let output = stage.device.output();
    let shader = "@vertex fn vs_main() -> @builtin(position) vec4<f32> { return vec4<f32>(0.0); }
        @fragment fn fs_main() -> @location(0) vec4<f32> { return vec4<f32>(0.0); }";
    let recipe = Recipe::fullscreen("two", wgsl("two", &[shader]), HDR);
    let pipeline = pipeline_into(stage.device.wgpu(), recipe, &[HDR; 2]);
    let mut frame = stage.device.frame(&scene).unwrap().unwrap();
    assert!(!frame.wrote(hdr) && !frame.last_wrote(hdr));
    let mut pass = frame.pass_into("two", &[Attach::clear(hdr), Attach::keep(other)], None);
    let draws = |pass: &Pass| pass.line.as_ref().unwrap().draws;
    pass.set_pipeline(&pipeline);
    assert_eq!(draws(&pass), 0);
    pass.draw_scene(None);
    assert_eq!(draws(&pass), 3);
    pass.draw(0..3, 0..1);
    pass.draw_indexed(0..3, 0, 0..1);
    pass.fullscreen();
    assert_eq!(draws(&pass), 6);
    pass.draw_rigid(None);
    pass.draw_skinned(None);
    assert_eq!(draws(&pass), 9);
    drop(pass);
    assert!(frame.wrote(hdr) && frame.wrote(other) && !frame.wrote(output));
    frame.copy("over", hdr, other);
    frame.submit().unwrap();
    let lines: Vec<_> = stage
        .device
        .recorded()
        .iter()
        .map(|p| (p.pass, p.colour, p.draws))
        .collect();
    assert_eq!(lines, [("two", Some("hdr"), 9), ("over", Some("other"), 0)]);
    let next = stage.device.frame(&scene).unwrap().unwrap();
    assert!(next.last_wrote(hdr) && !next.wrote(hdr) && !next.last_wrote(output));
}

#[test]
fn a_target_is_written_by_submitted_frames_only() {
    let mut stage = stage();
    let scene = stage.scene();
    let hdr = stage.device.target(TargetSpec::screen("hdr", HDR));
    let mut frame = |writes: bool, submits: bool| {
        let mut frame = stage.device.frame(&scene).unwrap().unwrap();
        let before = (frame.written(hdr), frame.last_wrote(hdr));
        if writes {
            drop(frame.pass("hdr", Some(Attach::clear(hdr)), None));
        }
        if submits {
            frame.submit().unwrap();
        }
        before
    };
    assert_eq!(frame(true, false), (0, false), "never");
    assert_eq!(frame(false, true), (0, false), "the first was dropped");
    assert_eq!(frame(true, true), (0, false), "the first wrote nothing");
    assert_eq!(frame(true, false), (2, true), "by the second");
    assert_eq!(frame(false, true), (2, true), "the next was dropped");
    assert_eq!(frame(true, true), (2, false), "the third wrote nothing");
    assert_eq!(frame(false, false), (4, true), "by the fourth");
}

#[test]
fn smooth_edges_step_each_frame_through_sixteen_places_and_remember_the_eye() {
    let mut stage = stage();
    let smooth = |x: f32| {
        let mut scene = scene();
        let eye = Eye {
            view: Mat4::from_translation(Vec3::X * x),
            proj: Mat4::IDENTITY,
        };
        scene.eye = eye;
        scene.look.edges = Some(SmoothEdges::default());
        scene
    };
    let plain = scene();
    let step = |device: &mut Device, scene: &Scene| {
        for dropped in [&plain, scene] {
            drop(device.frame(dropped).unwrap());
        }
        let frame = device.frame(scene).unwrap().unwrap();
        let (effects, seen) = (*frame.effects(), *frame.scene());
        frame.submit().unwrap();
        (
            effects.settle[1],
            effects.settle[2],
            effects.past,
            seen.view_proj,
        )
    };
    let moved = |x: f32| Mat4::from_translation(Vec3::X * x);
    for n in 0..20_u16 {
        let own = n % 16 + 1;
        let (phase, known, past, seen) = step(&mut stage.device, &smooth(f32::from(n)));
        assert_eq!(phase, f32::from(own));
        assert_eq!(known, if n == 0 { 0.0 } else { 1.0 }, "frame {n}");
        assert_eq!(past, moved(if n == 0 { 0.0 } else { -1.0 }), "frame {n}");
        let aside = Mat4::from_translation(jitter(own, (64, 32)).extend(0.0));
        assert_eq!(seen, aside * moved(n.into()), "frame {n}");
    }
    assert_eq!(step(&mut stage.device, &scene()).0, 0.0, "off");
    let last = scene();
    let (phase, known, past, _) = step(&mut stage.device, &smooth(0.0));
    assert_eq!((phase, known), (1.0, 0.0), "on again");
    assert_eq!(past, last.eye.proj * last.eye.view, "where the eye was");
    stage.device.resize((128, 64));
    let (_, known, ..) = step(&mut stage.device, &smooth(0.0));
    assert_eq!(known, 0.0, "after a resize");
}

#[test]
fn a_target_of_the_screen_follows_its_size_and_a_fixed_one_does_not() {
    let mut device = Device::recording((64, 32)).unwrap();
    let screen = device.target(TargetSpec::screen("screen", HDR));
    let fixed = device.target(TargetSpec::fixed("fixed", HDR, (5, 7), 1));
    let sizes = |device: &Device| {
        [screen, fixed].map(|of| {
            let size = device.targets.texture(of).size();
            (size.width, size.height)
        })
    };
    assert_eq!(sizes(&device), [(64, 32), (5, 7)]);
    device.resize((20, 10));
    assert_eq!(sizes(&device), [(20, 10), (5, 7)]);
}

#[test]
fn a_time_is_told_in_milliseconds_and_an_error_by_its_cause() {
    let quarter = std::time::Duration::from_millis(250);
    assert_eq!(crate::milliseconds(quarter).to_bits(), 250.0_f32.to_bits());
    let told = GpuError::Readback("why".into()).to_string();
    assert_eq!(told, "reading the frame back failed: why");
}
