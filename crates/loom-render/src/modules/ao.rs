use crate::recipe::{Binding, FullscreenPass, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

/// Ambient occlusion from the prepass's depth and normals: how open each pixel is to the sky.
pub struct Ao {
    pub occlusion: Target,
    reads: [Target; 2],
    pass: FullscreenPass,
    soft: Target,
    blur: FullscreenPass,
}

impl Ao {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let format = TextureFormat::R8Unorm;
        let shader = wgpu::include_wgsl!("../shaders/ao.wgsl");
        let blur = include_str!("../shaders/ao_blur.wgsl");
        Self {
            soft: device.target(TargetSpec::screen("soft occlusion", format)),
            blur: FullscreenPass::on_use(
                device,
                &[Binding::Texels, Binding::Depth],
                Shared::Effects,
                Recipe::screen("ao", blur, format),
            ),
            occlusion: device.target(TargetSpec::screen("occlusion", format)),
            reads: [depth, normal],
            pass: FullscreenPass::new(
                device,
                &[Binding::Depth, Binding::Texels],
                Shared::Scene,
                Recipe::fullscreen("ao", shader, format),
            ),
        }
    }
}

impl Module for Ao {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let to = Attach::clear(self.occlusion);
        self.pass.record(frame, to, &self.reads);
        if frame.features().look.soft_occlusion {
            let [depth, _] = self.reads;
            let to = Attach::clear(self.soft);
            self.blur.record(frame, to, &[self.occlusion, depth]);
            frame.copy("ao", self.soft, self.occlusion);
        }
    }
}
