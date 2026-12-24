use crate::recipe::{ADD, Read, Screen};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

const HDR: TextureFormat = TextureFormat::Rgba16Float;

/// Sunlight in the air: each eye ray is marched through the shadow cascades at half size, then added to the hdr.
pub struct Shafts {
    hdr: Target,
    depth: Target,
    map: Target,
    gathered: Target,
    light: Option<Target>,
    march: Screen,
    add: Screen,
}

impl Shafts {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, map: Target) -> Self {
        let gathered = device.target(TargetSpec {
            label: "shafts",
            format: HDR,
            extent: Extent::Halved(1),
        });
        let march = include_str!("../shaders/shafts.wgsl");
        let add = include_str!("../shaders/shafts_add.wgsl");
        let (air, seen) = ([Read::Depth, Read::Layers], [Read::Colour, Read::Depth]);
        Self {
            hdr,
            depth,
            map,
            gathered,
            light: None,
            march: Screen::new(device, "shafts", march, &air, HDR, None),
            add: Screen::new(device, "shafts", add, &seen, HDR, Some(ADD)),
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
        let air = [self.depth, self.map];
        self.march.draw(frame, &air, Attach::clear(self.gathered));
        let seen = [self.gathered, self.depth];
        let to = [Some(Attach::keep(self.hdr)), self.light.map(Attach::clear)];
        let to: Vec<Attach> = to.into_iter().flatten().collect();
        self.add.draw_into(frame, &seen, &to);
    }
}
