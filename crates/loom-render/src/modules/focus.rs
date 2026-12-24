use crate::recipe::Binding::{Depth, Texels};
use crate::recipe::{FullscreenPass, HDR, Read, Recipe, Shared, Step, Write};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

/// Depth of field: what lies out of the focus range is blurred in hdr, before bloom.
pub struct Focus {
    reads: [Target; 3],
    blurred: [Target; 3],
    step: Step,
}

impl Focus {
    /// Blurs `hdr`, and with it the sky's `share` of each pixel, found here when no pass has blended pixels before.
    pub fn new(device: &mut Device, hdr: Target, depth: Target, share: Target) -> Self {
        let recipe = Recipe::screen("focus", include_str!("../shaders/focus.wgsl"), HDR);
        let reads = [Texels, Texels, Texels, Depth];
        let pass = FullscreenPass::on_use(device, &reads, Shared::Effects, recipe);
        let made = Self {
            reads: [hdr, share, depth],
            blurred: ["blurred", "blurred sky", "blurred sheer"]
                .map(|label| device.target(TargetSpec::screen(label, HDR))),
            step: Step::new(pass, |features| features.look.focus.is_some()),
        };
        let none = device.blank();
        made.with_effects(device, none)
    }

    /// Blurs the `light` that stands before the sky as the hdr that holds it, so `Tone` can still tell them apart.
    #[must_use]
    pub fn with_effects(self, _: &mut Device, light: Target) -> Self {
        let [hdr, share, depth] = self.reads;
        let reads = [
            hdr.into(),
            Read::wrote(share),
            Read::wrote(light),
            depth.into(),
        ];
        let images = [hdr, share, light].into_iter().zip(self.blurred);
        let writes = images.map(|(image, blurred)| Write {
            to: Attach::clear(blurred),
            copies: vec![image],
            after: (image == light).then_some(light),
        });
        let step = self.step.draws([(reads, writes)]);
        Self { step, ..self }
    }
}

impl Module for Focus {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.step.record(frame);
    }
}
