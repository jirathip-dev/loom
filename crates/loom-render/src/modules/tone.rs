use crate::recipe::{Binding, FullscreenPass, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

/// Tone mapping with FXAA, from the lit image into the output, under an exposure and a grade when given.
pub struct Tone {
    reads: [Target; 3],
    neutral: Target,
    apart: Option<[Target; 2]>,
    output: Target,
    pass: FullscreenPass,
}

impl Tone {
    pub fn new(
        device: &mut Device,
        hdr: Target,
        output: Target,
        exposure: Option<Target>,
        lut: Option<Target>,
    ) -> Self {
        let neutral = device.target(TargetSpec::blank());
        let shader = wgpu::include_wgsl!("../shaders/tone.wgsl");
        let recipe = Recipe::fullscreen("tone", shader, device.format(output));
        Self {
            reads: [hdr, exposure.unwrap_or(neutral), lut.unwrap_or(neutral)],
            neutral,
            apart: None,
            output,
            pass: FullscreenPass::new(device, &[Binding::Texels; 5], Shared::Nothing, recipe),
        }
    }

    /// Exposes and tone maps the `light` that stands before the sky as it is before a surface, and leaves the sky's `share` of a blended pixel alone.
    #[must_use]
    pub fn with_effects(self, light: Target, share: Target) -> Self {
        Self {
            apart: Some([light, share]),
            ..self
        }
    }
}

impl Module for Tone {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let written = |target: &Target| frame.wrote(*target);
        let apart = self
            .apart
            .map(|apart| apart.map(|part| Some(part).filter(written)));
        let [sheer, share] = apart
            .unwrap_or_default()
            .map(|part| part.unwrap_or(self.neutral));
        let [hdr, exposure, lut] = self.reads;
        let reads = [hdr, exposure, lut, sheer, share];
        self.pass.record(frame, Attach::clear(self.output), &reads);
    }
}
