use crate::recipe::Binding::{Depth, Texels};
use crate::recipe::{FullscreenPass, HDR, Read, Recipe, Shared, Step, Write};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

/// Depth of field: what lies out of the focus range is blurred in hdr, before bloom. The blur is gathered at half the size and joined to the sharp image along the depth.
pub struct Focus {
    reads: [Target; 3],
    blurred: [Target; 3],
    soft: [Target; 4],
    gather: Step,
    join: Step,
}

impl Focus {
    /// Blurs `hdr`, and with it the sky's `share` of each pixel, found here when no pass has blended pixels before.
    pub fn new(device: &mut Device, hdr: Target, depth: Target, share: Target) -> Self {
        let step = |shader, reads: &[_]| {
            let recipe = Recipe::screen("focus", shader, HDR);
            let pass = FullscreenPass::on_use(device, reads, Shared::Effects, recipe);
            Step::new(pass, |features| features.look.focus.is_some())
        };
        let plain = [Texels, Texels, Texels, Depth];
        let both = [plain, [Texels; 4]].concat();
        let gather = step(include_str!("../shaders/focus.wgsl"), &plain);
        let join = step(include_str!("../shaders/focus_join.wgsl"), &both);
        let made = Self {
            reads: [hdr, share, depth],
            blurred: ["blurred", "blurred sky", "blurred sheer"]
                .map(|label| device.target(TargetSpec::screen(label, HDR))),
            soft: ["soft", "soft sky", "soft sheer", "soft weight"]
                .map(|label| device.target(TargetSpec::halved(label, HDR, 1))),
            gather,
            join,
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
            over: Some(image),
            after: (image == light).then_some(light),
            ..Attach::clear(blurred).into()
        });
        let soft = self.soft.map(Attach::clear);
        let both = reads.into_iter().chain(self.soft.map(Read::from));
        let gather = self.gather.draws([(reads, soft)]);
        let join = self.join.draws([(both, writes)]);
        Self {
            gather,
            join,
            ..self
        }
    }
}

impl Module for Focus {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.gather.record(frame);
        self.join.record(frame);
    }
}
