use crate::recipe::{COAT, DEPTH, EFFECTS, PLACE, Recipe, coated, depth, pipeline, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BindGroupLayout, CompareFunction, RenderPipeline, TextureFormat};

const NORMAL: TextureFormat = TextureFormat::Rgba16Float;

/// The scene's depth and normals, drawn before anything is lit.
pub struct Prepass {
    pub depth: Target,
    pub normal: Target,
    pipeline: RenderPipeline,
    coat: Option<RenderPipeline>,
    cuts: bool,
    cut: Option<RenderPipeline>,
    cut_coat: Option<RenderPipeline>,
}

fn recipe<'a>(parts: &[&str], layouts: &'a [&'a BindGroupLayout]) -> Recipe<'a> {
    let depth = depth(true, CompareFunction::Less);
    Recipe {
        layouts,
        ..Recipe::mesh("prepass", wgsl("prepass", parts), NORMAL, depth)
    }
}

fn furry(gpu: &wgpu::Device, parts: &[&str], layouts: &[&BindGroupLayout]) -> RenderPipeline {
    let shader = include_str!("../shaders/figures/depth.wgsl");
    let both_sides = Recipe {
        cull: None,
        ..recipe(&[parts, &[COAT, shader]].concat(), layouts)
    };
    coated(gpu, both_sides)
}

impl Prepass {
    pub fn new(device: &mut Device) -> Self {
        let parts = [PLACE, include_str!("../shaders/prepass.wgsl")];
        Self {
            depth: device.target(TargetSpec::screen("depth", DEPTH)),
            normal: device.target(TargetSpec::screen("normal", NORMAL)),
            pipeline: pipeline(device.wgpu(), recipe(&parts, &[device.scene_layout()])),
            coat: None,
            cuts: false,
            cut: None,
            cut_coat: None,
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
        let (_, fibres) = frame.figures();
        let gpu = frame.wgpu();
        let layouts = [frame.scene_layout(), frame.effects_layout()];
        let (solid, coat) = if cuts {
            let solid = self.cut.get_or_insert_with(|| {
                let shader = include_str!("../shaders/prepass_cut.wgsl");
                pipeline(gpu, recipe(&[PLACE, EFFECTS, shader], &layouts))
            });
            let hook = include_str!("../shaders/figures/depth_cut.wgsl");
            let made = || furry(gpu, &[EFFECTS, hook], &layouts);
            let coat = fibres.then(|| &*self.cut_coat.get_or_insert_with(made));
            (&*solid, coat)
        } else {
            let hook = include_str!("../shaders/figures/depth_whole.wgsl");
            let made = || furry(gpu, &[hook], &layouts[..1]);
            let coat = fibres.then(|| &*self.coat.get_or_insert_with(made));
            (&self.pipeline, coat)
        };
        let [normal, depth] = [self.normal, self.depth].map(|to| Some(Attach::clear(to)));
        let mut pass = frame.pass("prepass", normal, depth);
        pass.set_pipeline(solid);
        pass.bind_scene(0);
        if cuts {
            pass.bind_effects(1);
        }
        pass.draw_scene(None);
        if let Some(coat) = coat {
            pass.set_pipeline(coat);
            pass.draw_coats(None);
        }
    }
}
