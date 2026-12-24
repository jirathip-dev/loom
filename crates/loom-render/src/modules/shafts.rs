use crate::recipe::{ADD, Binding, FullscreenPass, HDR, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

const AIR: [Binding; 2] = [Binding::Depth, Binding::DepthLayers];
const SEEN: [Binding; 2] = [Binding::Texels, Binding::Depth];

/// Sunlight in the air: each eye ray is marched through the shadow cascades at half size, then added to the hdr.
pub struct Shafts {
    hdr: Target,
    depth: Target,
    map: Target,
    gathered: Target,
    light: Option<Target>,
    march: FullscreenPass,
    add: FullscreenPass,
}

impl Shafts {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, map: Target) -> Self {
        let gathered = device.target(TargetSpec::halved("shafts", HDR, 1));
        let march = Recipe::screen("shafts", include_str!("../shaders/shafts.wgsl"), HDR);
        let add = Recipe {
            blend: Some(ADD),
            ..Recipe::screen("shafts", include_str!("../shaders/shafts_add.wgsl"), HDR)
        };
        Self {
            hdr,
            depth,
            map,
            gathered,
            light: None,
            march: FullscreenPass::on_use(device, &AIR, Shared::Effects, march),
            add: FullscreenPass::on_use(device, &SEEN, Shared::Effects, add),
        }
    }

    /// Draws the shafts before the sky into `light` too, first of what stands there, so `Tone` exposes them.
    #[must_use]
    pub fn with_effects(self, light: Target) -> Self {
        Self {
            light: Some(light),
            ..self
        }
    }
}

impl Module for Shafts {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.shafts.is_none() {
            return;
        }
        let to = Attach::clear(self.gathered);
        self.march.record(frame, to, &[self.depth, self.map]);
        let to = [Some(Attach::keep(self.hdr)), self.light.map(Attach::clear)];
        let to: Vec<Attach> = to.into_iter().flatten().collect();
        let seen = [self.gathered, self.depth];
        self.add.record_into(frame, &to, &seen);
    }
}
