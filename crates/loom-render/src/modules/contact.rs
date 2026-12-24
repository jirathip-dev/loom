use crate::recipe::Binding::{Depth, Texels};
use crate::recipe::{FullscreenPass, Recipe, Shared, Step};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

/// The sun's contact shadows, marched through the prepass's depth; the lit pass multiplies them into the shadow map's.
pub struct Contact {
    pub shade: Target,
    step: Step,
}

impl Contact {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let format = TextureFormat::R8Unorm;
        let shade = device.target(TargetSpec::screen("contact", format));
        let recipe = Recipe::screen("contact", include_str!("../shaders/contact.wgsl"), format);
        let pass = FullscreenPass::on_use(device, &[Depth, Texels], Shared::Effects, recipe);
        let step = Step::new(pass, |features| features.look.contact.is_some());
        let step = step.draws([([depth, normal], [Attach::clear(shade)])]);
        Self { shade, step }
    }
}

impl Module for Contact {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.step.record(frame);
    }
}
