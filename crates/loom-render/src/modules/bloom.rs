use crate::recipe::Binding::{self, Filtered, Sampler, Uniform};
use crate::recipe::{ADD, FullscreenPass, HDR, Recipe, Shared, Step, Write, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BlendComponent, BlendFactor, BlendState};

const READS: [Binding; 3] = [Filtered, Sampler, Uniform];
const UP: &str = include_str!("../shaders/bloom_up.wgsl");
const OPEN: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::DstAlpha,
        ..ADD.color
    },
    ..ADD
};

/// Bright areas glow: what passes the threshold is blurred down a chain of halved targets, then added back to the hdr.
pub struct Bloom {
    pub threshold: f32,
    pub intensity: f32,
    first: Target,
    chain: [Step; 3],
    glow: Step,
    open: Step,
}

impl Bloom {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let level = |times| device.target(TargetSpec::halved("bloom", HDR, times));
        let levels = [1, 2, 3, 4, 5].map(level);
        let [first, below @ ..] = levels;
        let pairs = || levels.into_iter().zip(below);
        let step = |make: fn(&Device, &[_], _, _) -> _, shader, blend| {
            let shader = wgsl("bloom", &[shader]);
            let recipe = Recipe::fullscreen("bloom", shader, device.format(hdr));
            let recipe = Recipe { blend, ..recipe };
            Step::new(make(device, &READS, Shared::Nothing, recipe), |_| true)
        };
        let ready = FullscreenPass::new;
        let bright = step(ready, include_str!("../shaders/bloom_bright.wgsl"), None);
        let down = step(ready, include_str!("../shaders/bloom_down.wgsl"), None);
        let to_below = pairs().map(|(above, below)| ([above], [Attach::clear(below)]));
        let to_above = pairs().map(|(above, below)| ([below], [Attach::keep(above)]));
        Self {
            threshold: 1.0,
            intensity: 0.05,
            first,
            chain: [
                bright.draws([([hdr], [Attach::clear(first)])]),
                down.draws(to_below),
                step(ready, UP, Some(ADD)).draws(to_above.rev()),
            ],
            glow: step(ready, UP, Some(ADD)).draws([([first], [Attach::keep(hdr)])]),
            open: step(FullscreenPass::on_use, UP, Some(OPEN)),
        }
    }

    /// Adds the glow over the sky to the sky's `share` of a blended pixel too, so `Tone` leaves it alone as it does the sky.
    #[must_use]
    pub fn with_effects(self, share: Target) -> Self {
        let to = Write {
            after: Some(share),
            ..Attach::keep(share).into()
        };
        let open = self.open.draws([([self.first], [to])]);
        Self { open, ..self }
    }
}

impl Module for Bloom {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let [chain, glow] = [1.0, self.intensity].map(|by| [self.threshold, by, 0.0, 0.0]);
        for step in &mut self.chain {
            step.record_with(frame, chain, 1.0);
        }
        self.glow.record_with(frame, glow, 1.0);
        self.open.record_with(frame, glow, 1.0);
    }
}
