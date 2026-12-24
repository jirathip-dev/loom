use crate::recipe::Binding::{Depth, Texels};
use crate::recipe::{FullscreenPass, Recipe, Shared, Step, Write};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

/// Ambient occlusion from the prepass's depth and normals: how open each pixel is to the sky.
pub struct Ao {
    pub occlusion: Target,
    find: Step,
    blur: Step,
}

impl Ao {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let format = TextureFormat::R8Unorm;
        let [occlusion, soft] = ["occlusion", "soft occlusion"]
            .map(|label| device.target(TargetSpec::screen(label, format)));
        let find = Recipe::fullscreen("ao", wgpu::include_wgsl!("../shaders/ao.wgsl"), format);
        let find = FullscreenPass::new(device, &[Depth, Texels], Shared::Scene, find);
        let blur = Recipe::screen("ao", include_str!("../shaders/ao_blur.wgsl"), format);
        let blur = FullscreenPass::on_use(device, &[Texels, Depth], Shared::Effects, blur);
        let blur = Step::new(blur, |features| features.look.soft_occlusion);
        let back = Write {
            copies: vec![occlusion],
            ..Attach::clear(soft).into()
        };
        Self {
            occlusion,
            find: Step::new(find, |_| true).draws([([depth, normal], [Attach::clear(occlusion)])]),
            blur: blur.draws([([occlusion, depth], [back])]),
        }
    }
}

impl Module for Ao {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.find.record(frame);
        self.blur.record(frame);
    }
}
