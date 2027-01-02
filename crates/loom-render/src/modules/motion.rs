use crate::recipe::{COAT, EFFECTS, MOTION, PLACE, Recipe, depth, moved, moved_coat, wgsl};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::{CompareFunction, RenderPipeline, TextureFormat};

const SOLID: &[&str] = &[
    EFFECTS,
    MOTION,
    PLACE,
    include_str!("../shaders/motion.wgsl"),
];
const FIBRES: &[&str] = &[
    EFFECTS,
    MOTION,
    COAT,
    include_str!("../shaders/figures/motion.wgsl"),
];

/// How far each pixel of what moves went since the last frame, for smooth edges to find its history.
pub struct Motion {
    /// A part of the image's sides, zero where only the eye moved; written only by a frame in which something moves, and once.
    pub moved: Target,
    depth: Target,
    made: [Option<RenderPipeline>; 2],
}

impl Motion {
    pub fn new(device: &mut Device, depth: Target) -> Self {
        let spec = TargetSpec::screen("moved", TextureFormat::Rg16Float);
        Self {
            moved: device.target(spec),
            depth,
            made: [None, None],
        }
    }

    fn made(
        device: &Device,
        make: fn(&wgpu::Device, Recipe) -> RenderPipeline,
        parts: &[&str],
    ) -> RenderPipeline {
        let shader = wgsl("motion", parts);
        let equal = depth(false, CompareFunction::Equal);
        let recipe = Recipe {
            layouts: &[device.scene_layout(), device.effects_layout()],
            ..Recipe::mesh("motion", shader, TextureFormat::Rg16Float, equal)
        };
        make(device.wgpu(), recipe)
    }
}

impl Module for Motion {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let (bodies, coats) = frame.moved();
        if !bodies || frame.wrote(self.moved) {
            return;
        }
        let [solid, fibres] = &mut self.made;
        let solid = solid.get_or_insert_with(|| Self::made(frame, moved, SOLID));
        let to = Attach::clear(self.moved);
        let depth = Attach::read(self.depth);
        if coats {
            fibres.get_or_insert_with(|| Self::made(frame, moved_coat, FIBRES));
        }
        let mut pass = frame.pass("motion", Some(to), Some(depth));
        pass.set_pipeline(solid);
        pass.bind_scene(0);
        pass.bind_effects(1);
        pass.draw_moved();
        if let Some(fibres) = fibres.as_ref().filter(|_| coats) {
            pass.set_pipeline(fibres);
            pass.draw_moved_coats();
        }
    }
}
