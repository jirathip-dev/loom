use crate::recipe::{ADD, Binding, FullscreenPass, HDR, Recipe, Shared};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{BlendComponent, BlendFactor, BlendState};

const LEVELS: u32 = 5;
const READS: [Binding; 3] = [Binding::Filtered, Binding::Sampler, Binding::Uniform];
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
    hdr: Target,
    share: Option<Target>,
    levels: Vec<Target>,
    bright: FullscreenPass,
    down: FullscreenPass,
    up: FullscreenPass,
    glow: FullscreenPass,
    open: FullscreenPass,
}

impl Bloom {
    pub fn new(device: &mut Device, hdr: Target) -> Self {
        let level = |times| TargetSpec::halved("bloom", HDR, times);
        let levels = (1..=LEVELS)
            .map(|times| device.target(level(times)))
            .collect();
        let recipe = |shader, blend| Recipe {
            blend,
            ..Recipe::fullscreen("bloom", shader, device.format(hdr))
        };
        let made = |recipe| FullscreenPass::new(device, &READS, Shared::Nothing, recipe);
        let bright = wgpu::include_wgsl!("../shaders/bloom_bright.wgsl");
        let down = wgpu::include_wgsl!("../shaders/bloom_down.wgsl");
        let up = |blend| recipe(wgpu::include_wgsl!("../shaders/bloom_up.wgsl"), Some(blend));
        Self {
            threshold: 1.0,
            intensity: 0.05,
            hdr,
            share: None,
            levels,
            bright: made(recipe(bright, None)),
            down: made(recipe(down, None)),
            up: made(up(ADD)),
            glow: made(up(ADD)),
            open: FullscreenPass::on_use(device, &READS, Shared::Nothing, up(OPEN)),
        }
    }

    /// Adds the glow over the sky to the sky's `share` of a blended pixel too, so `Tone` leaves it alone as it does the sky.
    #[must_use]
    pub fn with_effects(self, share: Target) -> Self {
        Self {
            share: Some(share),
            ..self
        }
    }
}

impl Module for Bloom {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let share = self.share.filter(|share| frame.wrote(*share));
        let [chain, glow] = [1.0, self.intensity].map(|by| [self.threshold, by, 0.0, 0.0]);
        let mut blit = |pass: &mut FullscreenPass, from, to, settings| {
            pass.record_with(frame, to, &[from], settings, 1.0);
        };
        let mut from = self.hdr;
        for (index, &level) in self.levels.iter().enumerate() {
            let pass = match index {
                0 => &mut self.bright,
                _ => &mut self.down,
            };
            blit(pass, from, Attach::clear(level), chain);
            from = level;
        }
        for pair in self.levels.windows(2).rev() {
            if let [to, from] = *pair {
                blit(&mut self.up, from, Attach::keep(to), chain);
            }
        }
        if let Some(&first) = self.levels.first() {
            blit(&mut self.glow, first, Attach::keep(self.hdr), glow);
            if let Some(share) = share {
                blit(&mut self.open, first, Attach::keep(share), glow);
            }
        }
    }
}
