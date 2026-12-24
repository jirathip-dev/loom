use crate::recipe::Binding::{Depth, Texels, Uniform};
use crate::recipe::{EFFECTS, FullscreenPass, MEASURE, Recipe, Shared, Step, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BlendComponent, BlendFactor, BlendState, TextureFormat};

const EV: TextureFormat = TextureFormat::R16Float;
const TOWARDS: BlendComponent = BlendComponent {
    src_factor: BlendFactor::Constant,
    dst_factor: BlendFactor::OneMinusConstant,
    operation: wgpu::BlendOperation::Add,
};

/// Auto exposure: the lit pixels' mean luminance sets the exposure, which moves `adapt` of the way there each frame.
pub struct Exposure {
    pub ev: Target,
    pub key: f32,
    pub min: f32,
    pub max: f32,
    pub adapt: f32,
    hdr: Target,
    measured: bool,
    whole: Step,
    seen: Step,
}

fn recipe(parts: &[&str]) -> Recipe<'static> {
    Recipe {
        blend: Some(BlendState {
            color: TOWARDS,
            alpha: TOWARDS,
        }),
        ..Recipe::fullscreen("exposure", wgsl("exposure", parts), EV)
    }
}

impl Exposure {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let ev = device.target(TargetSpec::fixed("exposure", EV, (1, 1), 1));
        let whole = recipe(&[MEASURE, include_str!("../shaders/exposure.wgsl")]);
        let whole = FullscreenPass::new(device, &[Texels, Uniform], Shared::Nothing, whole);
        let seen = include_str!("../shaders/exposure_seen.wgsl");
        let seen = recipe(&[MEASURE, EFFECTS, seen]);
        let seen = FullscreenPass::on_use(device, &[Texels, Uniform, Depth], Shared::Effects, seen);
        Self {
            ev,
            key: 0.18,
            min: 1.0 / 64.0,
            max: 64.0,
            adapt: 0.05,
            hdr,
            measured: false,
            whole: Step::new(whole, |_| true).draws([([hdr], [Attach::keep(ev)])]),
            seen: Step::new(seen, |features| features.visibility),
        }
    }

    /// Measures only what a scene's visibility mask shows in sight, found through `depth`; with nothing in sight the exposure holds.
    #[must_use]
    pub fn with_effects(mut self, depth: Target) -> Self {
        self.whole.on = |features| !features.visibility;
        let to = [Attach::keep(self.ev)];
        let seen = self.seen.draws([([self.hdr, depth], to)]);
        Self { seen, ..self }
    }
}

impl Module for Exposure {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let (holds, adapt) = if self.measured {
            (1.0, self.adapt)
        } else {
            (0.0, 1.0)
        };
        let [key, min, max] = [self.key, self.min, self.max].map(f32::log2);
        self.whole.record_with(frame, [key, min, max, 0.0], adapt);
        self.seen.record_with(frame, [key, min, max, holds], adapt);
        self.measured = true;
    }
}
