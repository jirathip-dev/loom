use crate::recipe::{Binding, EFFECTS, FullscreenPass, MEASURE, Recipe, Shared, wgsl};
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
    pass: FullscreenPass,
    depth: Option<Target>,
    seen: Option<FullscreenPass>,
}

fn made(device: &Device, parts: &[&str], bindings: &[Binding], shared: Shared) -> FullscreenPass {
    let recipe = Recipe {
        blend: Some(BlendState {
            color: TOWARDS,
            alpha: TOWARDS,
        }),
        ..Recipe::fullscreen("exposure", wgsl("exposure", parts), EV)
    };
    FullscreenPass::new(device, bindings, shared, recipe)
}

impl Exposure {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let parts = [MEASURE, include_str!("../shaders/exposure.wgsl")];
        let bindings = [Binding::Texels, Binding::Uniform];
        Self {
            ev: device.target(TargetSpec::fixed("exposure", EV, (1, 1), 1)),
            key: 0.18,
            min: 1.0 / 64.0,
            max: 64.0,
            adapt: 0.05,
            hdr,
            measured: false,
            pass: made(device, &parts, &bindings, Shared::Nothing),
            depth: None,
            seen: None,
        }
    }

    /// Measures only what a scene's visibility mask shows in sight, found through `depth`; with nothing in sight the exposure holds.
    #[must_use]
    pub fn with_effects(self, depth: Target) -> Self {
        Self {
            depth: Some(depth),
            ..self
        }
    }
}

impl Module for Exposure {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let (to, adapt) = if self.measured {
            (Attach::keep(self.ev), self.adapt)
        } else {
            (Attach::clear(self.ev), 1.0)
        };
        let [key, min, max] = [self.key, self.min, self.max].map(f32::log2);
        if let Some(depth) = self.depth.filter(|_| frame.features().visibility) {
            let pass = self.seen.get_or_insert_with(|| {
                let shader = include_str!("../shaders/exposure_seen.wgsl");
                let bindings = [Binding::Texels, Binding::Uniform, Binding::Depth];
                let parts = [MEASURE, EFFECTS, shader];
                made(frame, &parts, &bindings, Shared::Effects)
            });
            let holds = if self.measured { 1.0 } else { 0.0 };
            let settings = [key, min, max, holds];
            pass.record_with(frame, to, &[self.hdr, depth], settings, adapt);
        } else {
            let settings = [key, min, max, 0.0];
            self.pass
                .record_with(frame, to, &[self.hdr], settings, adapt);
        }
        self.measured = true;
    }
}
