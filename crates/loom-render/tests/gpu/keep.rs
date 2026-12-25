use crate::modules::{SIZE, two_draws};
use loom_render::recipe::{ADD, Recipe, pipeline, wgsl};
use loom_render::{Attach, Device, Frame, Gpu, Look, Module, SmoothEdges, Target, wgpu};

struct Lifted {
    hdr: Target,
    pipeline: wgpu::RenderPipeline,
}

impl Lifted {
    fn new(device: &Device, hdr: Target) -> Self {
        let shader =
            "@vertex fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
                return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
            }
            @fragment fn fs_main() -> @location(0) vec4<f32> {
                return vec4<f32>(0.05);
            }";
        let recipe = Recipe {
            blend: Some(ADD),
            ..Recipe::fullscreen("lifted", wgsl("lifted", &[shader]), device.format(hdr))
        };
        let pipeline = pipeline(device.wgpu(), recipe);
        Self { hdr, pipeline }
    }
}

impl Module for Lifted {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let mut pass = frame.pass("lifted", Some(Attach::keep(self.hdr)), None);
        pass.set_pipeline(&self.pipeline);
        pass.fullscreen();
    }
}

fn frames(gpu: &mut Gpu, lifted: bool, count: usize) {
    let mut scene = two_draws(gpu);
    scene.look(Look {
        edges: Some(SmoothEdges::default()),
        ..Look::default()
    });
    let mut over = Lifted::new(&gpu.device, gpu.modules.lit.hdr);
    for _ in 0..count {
        let mut frame = gpu.device.frame(&scene).unwrap().unwrap();
        let list = &mut gpu.modules;
        list.shadow.record(&mut frame);
        list.prepass.record(&mut frame);
        list.ao.record(&mut frame);
        list.lit.record(&mut frame);
        list.sky.record(&mut frame);
        list.settle.record(&mut frame);
        if lifted {
            over.record(&mut frame);
        }
        list.tone.record(&mut frame);
        frame.submit().unwrap();
    }
}

#[test]
fn a_kept_image_is_copied_only_when_a_later_pass_draws_over_it() {
    let copies = |lifted| {
        let mut gpu = Gpu::recording(SIZE).unwrap();
        frames(&mut gpu, lifted, 2);
        let lines = gpu.device.recorded().iter();
        let copied = lines.filter(|line| line.draws == 0 && line.depth.is_none());
        copied.map(|line| line.colour).collect::<Vec<_>>()
    };
    assert_eq!(copies(false), []);
    assert_eq!(copies(true), [Some("history")]);
}
