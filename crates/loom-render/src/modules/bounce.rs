use crate::recipe::{ADD, Binding, FullscreenPass, HDR, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

const GATHER: [Binding; 3] = [Binding::Texels, Binding::Depth, Binding::Texels];
const SPREAD: [Binding; 3] = [Binding::Texels, Binding::Texels, Binding::Depth];

/// Colour the lit image throws onto its neighbours: gathered at a quarter size, blurred along surfaces, added to the hdr.
pub struct Bounce {
    hdr: Target,
    depth: Target,
    normal: Target,
    gathered: Target,
    spread: Target,
    gather: FullscreenPass,
    blur: FullscreenPass,
    add: FullscreenPass,
}

impl Bounce {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, normal: Target) -> Self {
        let gathered = device.target(TargetSpec::halved("gathered bounce", HDR, 2));
        let spread = device.target(TargetSpec::screen("bounce", HDR));
        let made = |shader, bindings: &[Binding], blend| {
            let recipe = Recipe {
                blend,
                ..Recipe::screen("bounce", shader, HDR)
            };
            FullscreenPass::on_use(device, bindings, Shared::Effects, recipe)
        };
        let gather = include_str!("../shaders/bounce.wgsl");
        let blur = include_str!("../shaders/bounce_spread.wgsl");
        let add = include_str!("../shaders/add.wgsl");
        Self {
            hdr,
            depth,
            normal,
            gathered,
            spread,
            gather: made(gather, &GATHER, None),
            blur: made(blur, &SPREAD, None),
            add: made(add, &[Binding::Texels], Some(ADD)),
        }
    }
}

impl Module for Bounce {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.bounce.is_none() {
            return;
        }
        let lit = [self.hdr, self.depth, self.normal];
        let to = Attach::clear(self.gathered);
        self.gather.record(frame, to, &lit);
        let gathered = [self.gathered, self.hdr, self.depth];
        let to = Attach::clear(self.spread);
        self.blur.record(frame, to, &gathered);
        let to = Attach::keep(self.hdr);
        self.add.record(frame, to, &[self.spread]);
    }
}
