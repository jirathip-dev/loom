use crate::recipe::Binding::{self, Filtered, Sampler, Texels, Uniform};
use crate::recipe::{ADD, FullscreenPass, HDR, Read, Recipe, Shared, Step, TENT, Write, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};

const READS: [Binding; 3] = [Filtered, Sampler, Uniform];
const OVER: [Binding; 5] = [Texels, Texels, Filtered, Sampler, Uniform];

/// Bright areas glow: what passes the threshold is blurred down a chain of halved targets, then added back to the hdr.
pub struct Bloom {
    pub threshold: f32,
    pub intensity: f32,
    hdr: Target,
    first: Target,
    glowing: [Target; 2],
    chain: [Step; 3],
    glow: Step,
}

impl Bloom {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let level = |times| device.target(TargetSpec::halved("bloom", HDR, times));
        let levels = [1, 2, 3, 4, 5].map(level);
        let [first, below @ ..] = levels;
        let glowing =
            ["glowing", "glowing sky"].map(|label| device.target(TargetSpec::screen(label, HDR)));
        let pairs = || levels.into_iter().zip(below);
        let step = |reads: &[_], parts: &[&str], blend| {
            let shader = wgsl("bloom", parts);
            let recipe = Recipe::fullscreen("bloom", shader, device.format(hdr));
            let recipe = Recipe { blend, ..recipe };
            let pass = FullscreenPass::new(device, reads, Shared::Nothing, recipe);
            Step::new(pass, |_| true)
        };
        let bright = step(
            &READS,
            &[include_str!("../shaders/bloom_bright.wgsl")],
            None,
        );
        let down = step(&READS, &[include_str!("../shaders/bloom_down.wgsl")], None);
        let up = [TENT, include_str!("../shaders/bloom_up.wgsl")];
        let glow = [TENT, include_str!("../shaders/bloom_glow.wgsl")];
        let to_below = pairs().map(|(above, below)| ([above], [Attach::clear(below)]));
        let to_above = pairs().map(|(above, below)| ([below], [Attach::keep(above)]));
        let made = Self {
            threshold: 1.0,
            intensity: 0.05,
            hdr,
            first,
            glowing,
            chain: [
                bright.draws([([hdr], [Attach::clear(first)])]),
                down.draws(to_below),
                step(&READS, &up, Some(ADD)).draws(to_above.rev()),
            ],
            glow: step(&OVER, &glow, None),
        };
        let none = device.blank();
        made.with_effects(none)
    }

    /// Adds the glow over the sky to the sky's `share` of a blended pixel too, so `Tone` leaves it alone as it does the sky.
    #[must_use]
    pub fn with_effects(self, share: Target) -> Self {
        let reads = [self.hdr.into(), Read::wrote(share), self.first.into()];
        let [image, sky] = self.glowing.map(|to| Write::from(Attach::clear(to)));
        let image = Write {
            over: Some(self.hdr),
            ..image
        };
        let sky = Write {
            over: Some(share),
            after: Some(share),
            ..sky
        };
        let glow = self.glow.draws([(reads, [image, sky])]);
        Self { glow, ..self }
    }
}

impl Module for Bloom {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let [chain, glow] = [1.0, self.intensity].map(|by| [self.threshold, by, 0.0, 0.0]);
        for step in &mut self.chain {
            step.record_with(frame, chain, 1.0);
        }
        self.glow.record_with(frame, glow, 1.0);
    }
}
