use crate::recipe::Binding::Texels;
use crate::recipe::{FullscreenPass, HEAVENS, Recipe, Shared, Step, depth, pipeline, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{CompareFunction, RenderPipeline, TextureFormat};

/// The sky's colour wherever the lit scene left the depth clear.
pub struct Sky {
    /// The sky's part of the hdr and in alpha how much of the pixel it is, written only by a pass that blends pixels.
    pub share: Target,
    /// 1 where a pixel is shown as it is painted, the sky's and a `Cel`'s: written only for what is added before a `Cel`, as elsewhere the depth says the same.
    pub open: Target,
    hdr: Target,
    depth: Target,
    opened: Step,
    pipeline: RenderPipeline,
}

impl Sky {
    pub fn new(device: &mut Device, hdr: Target, depth_target: Target) -> Self {
        let shader = wgsl("sky", &[HEAVENS, include_str!("../shaders/sky.wgsl")]);
        let recipe = Recipe {
            layouts: &[device.scene_layout()],
            depth: Some(depth(false, CompareFunction::LessEqual)),
            ..Recipe::fullscreen("sky", shader, device.format(hdr))
        };
        let pipeline = pipeline(device.wgpu(), recipe);
        let format = TextureFormat::R16Float;
        let open = device.target(TargetSpec::screen("open sky", format));
        let shader = include_str!("../shaders/falling_open.wgsl");
        let recipe = Recipe::screen("open sky", shader, format);
        let opened = FullscreenPass::on_use(device, &[Texels], Shared::Effects, recipe);
        let opened = Step::new(opened, |features| {
            features.painted > 0 && (features.transparent || features.look.shafts.is_some())
        });
        Self {
            share: device.target(TargetSpec::screen("sky share", device.format(hdr))),
            open,
            hdr,
            depth: depth_target,
            opened: opened.draws([([hdr], [Attach::clear(open)])]),
            pipeline,
        }
    }
}

impl Module for Sky {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let depth = Some(Attach::keep(self.depth));
        let mut pass = frame.pass("sky", Some(Attach::keep(self.hdr)), depth);
        pass.set_pipeline(&self.pipeline);
        pass.bind_scene(0);
        pass.fullscreen();
        drop(pass);
        self.opened.record(frame);
    }
}
