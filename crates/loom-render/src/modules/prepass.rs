use crate::recipe::{DEPTH, EFFECTS, PLACE, Recipe, depth, pipeline, wgsl};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::{BindGroupLayout, CompareFunction, Face, RenderPipeline, TextureFormat};

const NORMAL: TextureFormat = TextureFormat::Rgba16Float;

struct Cut {
    layouts: [BindGroupLayout; 2],
    pipeline: Option<RenderPipeline>,
}

/// The scene's depth and normals, drawn before anything is lit.
pub struct Prepass {
    pub depth: Target,
    pub normal: Target,
    pipeline: RenderPipeline,
    cut: Option<Cut>,
}

fn made(gpu: &wgpu::Device, parts: &[&str], layouts: &[&BindGroupLayout]) -> RenderPipeline {
    pipeline(
        gpu,
        Recipe {
            label: "prepass",
            shader: wgsl("prepass", parts),
            layouts,
            mesh: true,
            cull: Some(Face::Back),
            target: Some(NORMAL),
            blend: None,
            depth: Some(depth(true, CompareFunction::Less)),
        },
    )
}

impl Prepass {
    pub fn new(device: &mut Device) -> Self {
        let depth = device.target(TargetSpec {
            label: "depth",
            format: DEPTH,
            extent: Extent::Screen,
        });
        let normal = device.target(TargetSpec {
            label: "normal",
            format: NORMAL,
            extent: Extent::Screen,
        });
        let parts = [PLACE, include_str!("../shaders/prepass.wgsl")];
        Self {
            depth,
            normal,
            pipeline: made(device.wgpu(), &parts, &[device.scene_layout()]),
            cut: None,
        }
    }

    /// Leaves the gaps of a scene's cutaway in the depth and normals; a pass that lights the scene must draw only what equals that depth, as `Lit` does.
    #[must_use]
    pub fn with_effects(self, device: &Device) -> Self {
        Self {
            cut: Some(Cut {
                layouts: [
                    device.scene_layout().clone(),
                    device.effects_layout().clone(),
                ],
                pipeline: None,
            }),
            ..self
        }
    }
}

impl Module for Prepass {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let cutaway = frame.features().cutaway;
        let cut = self.cut.as_mut().filter(|_| cutaway);
        let effects = cut.is_some();
        let pipeline = if let Some(Cut { layouts, pipeline }) = cut {
            let [scene, effects] = &*layouts;
            pipeline.get_or_insert_with(|| {
                let shader = include_str!("../shaders/prepass_cut.wgsl");
                made(frame.wgpu(), &[PLACE, EFFECTS, shader], &[scene, effects])
            })
        } else {
            &self.pipeline
        };
        let mut pass = frame.pass(
            "prepass",
            Some(Attach::clear(self.normal)),
            Some(Attach::clear(self.depth)),
        );
        pass.set_pipeline(pipeline);
        pass.bind_scene(0);
        if effects {
            pass.bind_effects(1);
        }
        pass.draw_scene(None);
    }
}
