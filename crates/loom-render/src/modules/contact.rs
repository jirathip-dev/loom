use crate::recipe::{Binding, FullscreenPass, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

/// The sun's contact shadows, marched through the prepass's depth; the lit pass multiplies them into the shadow map's.
pub struct Contact {
    pub shade: Target,
    reads: [Target; 2],
    pass: FullscreenPass,
}

impl Contact {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let format = TextureFormat::R8Unorm;
        let recipe = Recipe::screen("contact", include_str!("../shaders/contact.wgsl"), format);
        let bindings = [Binding::Depth, Binding::Texels];
        Self {
            shade: device.target(TargetSpec::screen("contact", format)),
            reads: [depth, normal],
            pass: FullscreenPass::on_use(device, &bindings, Shared::Effects, recipe),
        }
    }
}

impl Module for Contact {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.contact.is_some() {
            let to = Attach::clear(self.shade);
            self.pass.record(frame, to, &self.reads);
        }
    }
}
