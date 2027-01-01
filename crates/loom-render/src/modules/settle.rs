use crate::recipe::Binding::{self, Depth, Filtered, Sampler, Texels};
use crate::recipe::{FullscreenPass, HDR, Read, Recipe, Shared, Step, Write};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

const READS: [Binding; 8] = [
    Texels, Texels, Filtered, Filtered, Filtered, Depth, Texels, Sampler,
];

/// Blends each jittered frame into the last ones where the eye saw the same place of the same thing, held within the colours around it now.
pub struct Settle {
    reads: [Target; 3],
    kept: [[Target; 2]; 3],
    light: Target,
    moved: Target,
    step: Step,
}

impl Settle {
    const SOURCE: &str = include_str!("../shaders/settle.wgsl");

    /// Settles `hdr`, whose pixels are still all sky or all surface, and leaves in `share` how much of each is sky.
    pub fn new(device: &mut Device, hdr: Target, depth: Target, share: Target) -> Self {
        Self::of(device, Self::SOURCE, [hdr, share, depth])
    }

    fn of(device: &mut Device, source: &str, reads: [Target; 3]) -> Self {
        let recipe = Recipe::screen("settle", source, HDR);
        let pass = FullscreenPass::on_use(device, &READS, Shared::Effects, recipe);
        let none = device.blank();
        let mut kept = |label| device.target(TargetSpec::screen(label, HDR));
        let made = Self {
            reads,
            kept: [
                ["history", "settled"].map(&mut kept),
                ["sky history", "settled sky"].map(&mut kept),
                ["sheer history", "settled sheer"].map(&mut kept),
            ],
            light: none,
            moved: none,
            step: Step::new(pass, |features| features.look.edges.is_some()),
        };
        made.wired()
    }

    /// Settles the `light` that stands before the sky as the hdr that holds it, so `Tone` can still tell them apart.
    #[must_use]
    pub fn with_effects(self, _: &mut Device, light: Target) -> Self {
        Self { light, ..self }.wired()
    }

    /// Looks for what moved where `moved`, a `Motion`'s, says it was; without it only the eye's own movement is known.
    #[must_use]
    pub fn with_motion(self, moved: Target) -> Self {
        Self { moved, ..self }.wired()
    }

    fn wired(self) -> Self {
        let [hdr, share, depth] = self.reads;
        let light = self.light;
        let [last_hdr, last_share, last_light] = self.kept.map(|[history, _]| history);
        let before = Read::last_wrote(last_light);
        let moved = Read::wrote(self.moved);
        let past = [
            last_hdr.into(),
            last_share.into(),
            before,
            depth.into(),
            moved,
        ];
        let reads = [hdr.into(), Read::wrote(light)].into_iter().chain(past);
        let images = [hdr, share, light].into_iter().zip(self.kept);
        let writes = images.map(|(image, [history, settled])| Write {
            to: Attach::clear(settled),
            over: Some(image),
            kept: Some(history),
            after: (image == light).then_some(light),
        });
        let step = self.step.draws([(reads, writes)]);
        Self { step, ..self }
    }
}

impl Module for Settle {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.step.record(frame);
    }
}

#[cfg(test)]
mod tests;
