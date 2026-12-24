use crate::recipe::Binding::{Depth, DepthLayers, Texels};
use crate::recipe::{ADD, FullscreenPass, HDR, Recipe, Shared, Step};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

/// Sunlight in the air: each eye ray is marched through the shadow cascades at half size, then added to the hdr.
pub struct Shafts {
    hdr: Target,
    seen: [Target; 2],
    march: Step,
    add: Step,
}

impl Shafts {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, map: Target) -> Self {
        let gathered = device.target(TargetSpec::halved("shafts", HDR, 1));
        let step = |shader, bindings: &[_], blend| {
            let screen = Recipe::screen("shafts", shader, HDR);
            let recipe = Recipe { blend, ..screen };
            let pass = FullscreenPass::on_use(device, bindings, Shared::Effects, recipe);
            Step::new(pass, |features| features.look.shafts.is_some())
        };
        let march = include_str!("../shaders/shafts.wgsl");
        let add = include_str!("../shaders/shafts_add.wgsl");
        let seen = [gathered, depth];
        Self {
            hdr,
            seen,
            march: step(march, &[Depth, DepthLayers], None)
                .draws([([depth, map], [Attach::clear(gathered)])]),
            add: step(add, &[Texels, Depth], Some(ADD)).draws([(seen, [Attach::keep(hdr)])]),
        }
    }

    /// Draws the shafts before the sky into `light` too, first of what stands there, so `Tone` exposes them.
    #[must_use]
    pub fn with_effects(self, light: Target) -> Self {
        let to = [Attach::keep(self.hdr), Attach::clear(light)];
        let add = self.add.draws([(self.seen, to)]);
        Self { add, ..self }
    }
}

impl Module for Shafts {
    fn record(&mut self, frame: &mut Frame<'_>) {
        self.march.record(frame);
        self.add.record(frame);
    }
}
