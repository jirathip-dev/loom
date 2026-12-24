use crate::recipe::Binding::{self, Depth, Texels};
use crate::recipe::{ADD, FullscreenPass, HDR, Recipe, Shared, Step};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

/// Colour the lit image throws onto its neighbours: gathered at a quarter size, blurred along surfaces, added to the hdr.
pub struct Bounce {
    steps: [Step; 3],
}

impl Bounce {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, normal: Target) -> Self {
        let gathered = device.target(TargetSpec::halved("gathered bounce", HDR, 2));
        let spread = device.target(TargetSpec::screen("bounce", HDR));
        let step = |shader, blend, reads: &[(Binding, Target)], to| {
            let (bindings, reads): (Vec<_>, Vec<_>) = reads.iter().copied().unzip();
            let screen = Recipe::screen("bounce", shader, HDR);
            let recipe = Recipe { blend, ..screen };
            let pass = FullscreenPass::on_use(device, &bindings, Shared::Effects, recipe);
            let step = Step::new(pass, |features| features.look.bounce.is_some());
            step.draws([(reads, [to])])
        };
        let gather = include_str!("../shaders/bounce.wgsl");
        let blur = include_str!("../shaders/bounce_spread.wgsl");
        let add = include_str!("../shaders/add.wgsl");
        let lit = [(Texels, hdr), (Depth, depth), (Texels, normal)];
        let soft = [(Texels, gathered), (Texels, hdr), (Depth, depth)];
        Self {
            steps: [
                step(gather, None, &lit, Attach::clear(gathered)),
                step(blur, None, &soft, Attach::clear(spread)),
                step(add, Some(ADD), &[(Texels, spread)], Attach::keep(hdr)),
            ],
        }
    }
}

impl Module for Bounce {
    fn record(&mut self, frame: &mut Frame<'_>) {
        for step in &mut self.steps {
            step.record(frame);
        }
    }
}
