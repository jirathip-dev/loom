use crate::recipe::{DEPTH, EFFECTS, PLACE, Recipe, depth, pipeline, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BindGroupLayout, CompareFunction, RenderPipeline, TextureFormat};

const NORMAL: TextureFormat = TextureFormat::Rgba16Float;

/// The scene's depth and normals, drawn before anything is lit.
pub struct Prepass {
    pub depth: Target,
    pub normal: Target,
    pipeline: RenderPipeline,
    cuts: bool,
    cut: Option<RenderPipeline>,
}

fn made(gpu: &wgpu::Device, parts: &[&str], layouts: &[&BindGroupLayout]) -> RenderPipeline {
    let depth = depth(true, CompareFunction::Less);
    let recipe = Recipe {
        layouts,
        ..Recipe::mesh("prepass", wgsl("prepass", parts), NORMAL, depth)
    };
    pipeline(gpu, recipe)
}

impl Prepass {
    pub fn new(device: &mut Device) -> Self {
        let parts = [PLACE, include_str!("../shaders/prepass.wgsl")];
        Self {
            depth: device.target(TargetSpec::screen("depth", DEPTH)),
            normal: device.target(TargetSpec::screen("normal", NORMAL)),
            pipeline: made(device.wgpu(), &parts, &[device.scene_layout()]),
            cuts: false,
            cut: None,
        }
    }

    /// Leaves the gaps of a scene's cutaway in the depth and normals; a pass that lights the scene must draw only what equals that depth, as `Lit` does.
    #[must_use]
    pub fn with_effects(self) -> Self {
        Self { cuts: true, ..self }
    }
}

impl Module for Prepass {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let cuts = self.cuts && frame.features().cutaway;
        let pipeline = if cuts {
            self.cut.get_or_insert_with(|| {
                let shader = include_str!("../shaders/prepass_cut.wgsl");
                let layouts = [frame.scene_layout(), frame.effects_layout()];
                made(frame.wgpu(), &[PLACE, EFFECTS, shader], &layouts)
            })
        } else {
            &self.pipeline
        };
        let [normal, depth] = [self.normal, self.depth].map(|to| Some(Attach::clear(to)));
        let mut pass = frame.pass("prepass", normal, depth);
        pass.set_pipeline(pipeline);
        pass.bind_scene(0);
        if cuts {
            pass.bind_effects(1);
        }
        pass.draw_scene(None);
    }
}
