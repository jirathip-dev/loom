use crate::recipe::{Binding, FullscreenPass, HDR, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

const READS: [Binding; 7] = [
    Binding::Texels,
    Binding::Texels,
    Binding::Filtered,
    Binding::Filtered,
    Binding::Filtered,
    Binding::Depth,
    Binding::Sampler,
];

#[derive(Clone, Copy)]
struct Part {
    image: Target,
    history: Target,
    settled: Target,
}

impl Part {
    fn new(device: &mut Device, image: Target, [history, settled]: [&'static str; 2]) -> Self {
        Self {
            image,
            history: device.target(TargetSpec::screen(history, HDR)),
            settled: device.target(TargetSpec::screen(settled, HDR)),
        }
    }
}

/// Blends each jittered frame into the last ones where the eye saw the same place, held within the colours around it now.
pub struct Settle {
    depth: Target,
    hdr: Part,
    sky: Part,
    light: Option<Part>,
    none: Target,
    pass: FullscreenPass,
}

impl Settle {
    /// Settles `hdr`, whose pixels are still all sky or all surface, and leaves in `share` how much of each is sky.
    pub fn new(device: &mut Device, hdr: Target, depth: Target, share: Target) -> Self {
        let recipe = Recipe::screen("settle", include_str!("../shaders/settle.wgsl"), HDR);
        Self {
            depth,
            hdr: Part::new(device, hdr, ["history", "settled"]),
            sky: Part::new(device, share, ["sky history", "settled sky"]),
            light: None,
            none: device.target(TargetSpec::blank()),
            pass: FullscreenPass::on_use(device, &READS, Shared::Effects, recipe),
        }
    }

    /// Settles the `light` that stands before the sky as the hdr that holds it, so `Tone` can still tell them apart.
    #[must_use]
    pub fn with_effects(self, device: &mut Device, light: Target) -> Self {
        let labels = ["sheer history", "settled sheer"];
        Self {
            light: Some(Part::new(device, light, labels)),
            ..self
        }
    }
}

impl Module for Settle {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.edges.is_none() {
            return;
        }
        let light = self.light.filter(|light| frame.wrote(light.image));
        let before = light.filter(|light| frame.last_wrote(light.history));
        let reads = [
            self.hdr.image,
            light.map_or(self.none, |light| light.image),
            self.hdr.history,
            self.sky.history,
            before.map_or(self.none, |light| light.history),
            self.depth,
        ];
        let parts: Vec<Part> = [self.hdr, self.sky].into_iter().chain(light).collect();
        let to: Vec<Attach> = parts
            .iter()
            .map(|part| Attach::clear(part.settled))
            .collect();
        self.pass.record_into(frame, &to, &reads);
        for part in parts {
            frame.copy("settle", part.settled, part.history);
            frame.copy("settle", part.settled, part.image);
        }
    }
}
