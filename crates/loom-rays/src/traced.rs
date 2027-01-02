use crate::clean::{Reads, Turn};
use crate::lost::Lost;
use crate::scene::{Casters, World};
use crate::stages::Stages;
use crate::ticket::Ticket;
use crate::times::{CLEANED, TRACED, Times};
use crate::{Cast, Effects, Quality, Shadows};
use loom_render::{Device, Frame, FrameStats, Gpu, GpuError, MeshId, Module, RAYS, Scene, Target};

const TURNS: u32 = 1 << 20;

struct Parts {
    reads: Reads,
    world: World,
    stages: Stages,
    shadows: Shadows,
    turn: u32,
    follows: bool,
}

/// All that is traced in a game's frame: one scene for the rays of every effect, one setting, one cleanup.
pub struct Traced {
    quality: Quality,
    /// Which effects are traced while `quality` is not `Off`.
    pub effects: Effects,
    pub cast: Cast,
    parts: Option<Parts>,
}

impl Traced {
    /// Traced light for the default list of `gpu`, whose lit pass then reads it. It is at `Quality::Medium` on a device that `offscreen` or `on_window` of this crate opened with rays, and stays `Off` on any other, where nothing is made.
    pub fn new(gpu: &mut Gpu) -> Self {
        let Gpu { device, modules } = gpu;
        let reads = Reads {
            depth: modules.prepass.depth,
            normal: modules.prepass.normal,
            moved: modules.motion.moved,
        };
        let made = Self::reading(device, reads);
        if let Some([shade, instead]) = made.targets() {
            modules.lit.trace(device, shade, instead);
        }
        made
    }

    /// `new` for a list of the caller's own: it records this after what draws `reads` and before its lit pass, which takes `targets`.
    pub fn reading(device: &mut Device, reads: Reads) -> Self {
        let able = device.wgpu().features().contains(RAYS);
        let parts = able.then(|| Parts {
            reads,
            shadows: Shadows::new(device),
            world: World::new(device.wgpu()),
            stages: Stages::new(device.wgpu(), device.queue()),
            turn: 0,
            follows: false,
        });
        Self {
            quality: if able { Quality::Medium } else { Quality::Off },
            effects: Effects::default(),
            cast: Cast::default(),
            parts,
        }
    }

    /// The traced shadow and the map that shadows nothing, for `Lit::with_traced`; none where the device has no rays.
    #[must_use]
    pub fn targets(&self) -> Option<[Target; 2]> {
        self.parts.as_ref().map(|parts| parts.shadows.targets())
    }

    /// Whether this device traces at all: where it does not, a menu has nothing to offer.
    #[must_use]
    pub fn able(&self) -> bool {
        self.parts.is_some()
    }

    /// The setting as it is in force.
    #[must_use]
    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// Sets the one setting from the next frame on, and gives what is in force then: `Off` where the device has no rays.
    pub fn set_quality(&mut self, to: Quality) -> Quality {
        self.quality = if self.able() { to } else { Quality::Off };
        self.quality
    }

    fn on(&self) -> bool {
        self.quality != Quality::Off && self.effects.any()
    }

    /// Readies `device` for the next frame, before `Device::frame` opens it: for a caller that records this module itself. With the rays off it lets go of all that they kept.
    pub fn ready(&mut self, device: &mut Device) {
        let on = self.on();
        let Some(parts) = &mut self.parts else {
            return;
        };
        if on != parts.follows {
            device.follow_moves(on);
            parts.follows = on;
            if !on {
                parts.world.clear();
                parts.stages.forget();
            }
        }
    }

    /// `Gpu::render` with traced light.
    pub fn render(&mut self, gpu: &mut Gpu, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.drawn(gpu, scene, false)
    }

    /// `Gpu::render_ahead` with traced light.
    pub fn render_ahead(&mut self, gpu: &mut Gpu, scene: &Scene) -> Result<FrameStats, GpuError> {
        self.drawn(gpu, scene, true)
    }

    fn drawn(&mut self, gpu: &mut Gpu, scene: &Scene, ahead: bool) -> Result<FrameStats, GpuError> {
        self.ready(&mut gpu.device);
        if !self.on() {
            return if ahead {
                gpu.render_ahead(scene)
            } else {
                gpu.render(scene)
            };
        }
        let Some(mut frame) = gpu.device.frame(scene)? else {
            return Ok(FrameStats::default());
        };
        gpu.modules
            .record_around(&mut frame, |frame| self.record(frame));
        if ahead {
            frame.submit_ahead()
        } else {
            frame.submit()
        }
    }

    /// How long each stage took in the last frame that has told, some frames ago. None with the rays off, before the first has told, if that frame stamped nothing, and on a GPU that cannot. One that stamps passes alone, as Apple's, tells none while `Device::time_passes` is on, and may do two stages at once.
    pub fn times(&mut self) -> Option<Times> {
        self.parts.as_mut()?.stages.told()
    }

    /// The shapes that were last found missing from a scene, and how many were in all. The shadow map is read beside the rays from when one is known until none is.
    #[must_use]
    pub fn lost(&self) -> (&[Lost], u64) {
        self.parts.as_ref().map_or((&[], 0), |parts| {
            let (last, all) = &parts.world.lost;
            (last, *all)
        })
    }

    /// How many frames' shapes have been looked for and answered for: an answer comes a frame or two late.
    #[must_use]
    pub fn searched(&self) -> u64 {
        let parts = self.parts.as_ref();
        parts.map_or(0, |parts| parts.world.searched())
    }
}

impl Parts {
    fn mark(&self, frame: &mut Frame<'_>, nth: usize) {
        self.stages.mark(frame.output().encoder, nth);
    }
}

impl Module for Traced {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let steps = self.quality.steps().filter(|_| self.effects.any());
        let Some((parts, steps)) = self.parts.as_mut().zip(steps) else {
            return;
        };
        let cast = self.cast;
        let casters = Casters {
            bodies: frame.casters(),
            coats: frame.caster_coats(),
        };
        parts.turn = (parts.turn + 1) % TURNS;
        let turn = Turn {
            turn: parts.turn,
            part: steps.part,
        };
        let with = (parts.reads, turn);
        let on = frame.output();
        let ticket = Ticket::of(on.encoder);
        let probes = parts.world.probes();
        (parts.stages).begin((on.gpu, &mut *on.encoder), &ticket, probes);
        let built = (parts.world).stand((on.gpu, on.encoder), &casters, cast, &ticket);
        parts.mark(frame, 1);
        if built {
            let on = frame.output();
            (parts.world).search((on.gpu, on.encoder), &mut parts.stages);
        }
        parts.mark(frame, 2);
        let stood = parts.world.stood().filter(|_| built);
        if let Some(stood) = &stood {
            parts.stages.stamp_next(frame, TRACED.map(Some));
            (parts.shadows).trace(frame, with, (steps, cast), stood);
        }
        parts.mark(frame, 3);
        if let Some(stood) = &stood {
            parts.stages.stamp_next(frame, CLEANED.map(Some));
            parts.shadows.clean(frame, with, stood.whole);
        }
        parts.mark(frame, 4);
        let freed = parts.world.meshes().filter(|mesh| !frame.holds(*mesh));
        let freed: Vec<MeshId> = freed.collect();
        let on = frame.output();
        let told = (&ticket, &mut parts.stages);
        (parts.world).build((on.gpu, on.encoder), &casters, cast, told, &freed);
        parts.mark(frame, 5);
        let on = frame.output();
        parts.stages.end((on.gpu, on.encoder));
    }
}

#[cfg(test)]
impl Traced {
    pub(crate) fn world(&mut self) -> &mut World {
        &mut self.parts.as_mut().unwrap().world
    }

    pub(crate) fn stages(&self) -> &Stages {
        &self.parts.as_ref().unwrap().stages
    }
}
