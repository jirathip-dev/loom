use crate::recipe::{Binding::Texels, FullscreenPass, Read, Recipe, Shared, Step};
use crate::{Attach, Device, Frame, Module, Target};

/// Tone mapping with FXAA, from the lit image into the output, under an exposure and a grade when given.
pub struct Tone {
    reads: [Target; 3],
    output: Target,
    step: Step,
}

impl Tone {
    pub fn new(
        device: &mut Device,
        hdr: Target,
        output: Target,
        exposure: Option<Target>,
        lut: Option<Target>,
    ) -> Self {
        let none = device.blank();
        let shader = wgpu::include_wgsl!("../shaders/tone.wgsl");
        let recipe = Recipe::fullscreen("tone", shader, device.format(output));
        let pass = FullscreenPass::new(device, &[Texels; 5], Shared::Nothing, recipe);
        let made = Self {
            reads: [hdr, exposure.unwrap_or(none), lut.unwrap_or(none)],
            output,
            step: Step::new(pass, |_| true),
        };
        made.with_effects(none, none)
    }

    /// Exposes and tone maps the `light` that stands before the sky as it is before a surface, and leaves the sky's `share` of a blended pixel alone.
    #[must_use]
    pub fn with_effects(self, light: Target, share: Target) -> Self {
        let reads = self.reads.map(Read::from).into_iter();
        let reads = reads.chain([light, share].map(Read::wrote));
        let step = self.step.draws([(reads, [Attach::clear(self.output)])]);
        Self { step, ..self }
    }
}

impl Module for Tone {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.step.record(frame);
    }
}
