use crate::recipe::{Binding, FullscreenPass, HDR, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

const READS: [Binding; 4] = [
    Binding::Texels,
    Binding::Texels,
    Binding::Texels,
    Binding::Depth,
];

/// Depth of field: what lies out of the focus range is blurred in hdr, before bloom.
pub struct Focus {
    depth: Target,
    hdr: [Target; 2],
    share: [Target; 2],
    light: Option<[Target; 2]>,
    none: Target,
    pass: FullscreenPass,
}

impl Focus {
    /// Blurs `hdr`, and with it the sky's `share` of each pixel, found here when no pass has blended pixels before.
    pub fn new(device: &mut Device, hdr: Target, depth: Target, share: Target) -> Self {
        let recipe = Recipe::screen("focus", include_str!("../shaders/focus.wgsl"), HDR);
        Self {
            depth,
            hdr: [hdr, device.target(TargetSpec::screen("blurred", HDR))],
            share: [share, device.target(TargetSpec::screen("blurred sky", HDR))],
            light: None,
            none: device.target(TargetSpec::blank()),
            pass: FullscreenPass::on_use(device, &READS, Shared::Effects, recipe),
        }
    }

    /// Blurs the `light` that stands before the sky as the hdr that holds it, so `Tone` can still tell them apart.
    #[must_use]
    pub fn with_effects(self, device: &mut Device, light: Target) -> Self {
        Self {
            light: Some([
                light,
                device.target(TargetSpec::screen("blurred sheer", HDR)),
            ]),
            ..self
        }
    }
}

impl Module for Focus {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.focus.is_none() {
            return;
        }
        let light = self.light.filter(|[light, _]| frame.wrote(*light));
        let share = Some(self.share).filter(|[share, _]| frame.wrote(*share));
        let or_none = |part: Option<[Target; 2]>| part.map_or(self.none, |[image, _]| image);
        let reads = [self.hdr[0], or_none(share), or_none(light), self.depth];
        let parts: Vec<_> = [self.hdr, self.share].into_iter().chain(light).collect();
        let to: Vec<Attach> = parts.iter().map(|part| Attach::clear(part[1])).collect();
        self.pass.record_into(frame, &to, &reads);
        for [image, blurred] in parts {
            frame.copy("focus", blurred, image);
        }
    }
}
