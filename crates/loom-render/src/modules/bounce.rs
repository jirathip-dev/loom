use crate::recipe::{ADD, Read, Screen};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

const HDR: TextureFormat = TextureFormat::Rgba16Float;

/// Colour the lit image throws onto its neighbours: gathered at a quarter size, blurred along surfaces, added to the hdr.
pub struct Bounce {
    hdr: Target,
    depth: Target,
    normal: Target,
    gathered: Target,
    spread: Target,
    gather: Screen,
    blur: Screen,
    add: Screen,
}

impl Bounce {
    pub fn new(device: &mut Device, hdr: Target, depth: Target, normal: Target) -> Self {
        let mut target = |label, extent| {
            device.target(TargetSpec {
                label,
                format: HDR,
                extent,
            })
        };
        let gathered = target("gathered bounce", Extent::Halved(2));
        let spread = target("bounce", Extent::Screen);
        let made = |shader, reads: &[Read], blend| {
            Screen::new(device, "bounce", shader, reads, HDR, blend)
        };
        Self {
            hdr,
            depth,
            normal,
            gathered,
            spread,
            gather: made(
                include_str!("../shaders/bounce.wgsl"),
                &[Read::Colour, Read::Depth, Read::Colour],
                None,
            ),
            blur: made(
                include_str!("../shaders/bounce_spread.wgsl"),
                &[Read::Colour, Read::Colour, Read::Depth],
                None,
            ),
            add: made(
                include_str!("../shaders/add.wgsl"),
                &[Read::Colour],
                Some(ADD),
            ),
        }
    }
}

impl Module for Bounce {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.bounce.is_none() {
            return;
        }
        let lit = [self.hdr, self.depth, self.normal];
        self.gather.draw(frame, &lit, Attach::clear(self.gathered));
        let gathered = [self.gathered, self.hdr, self.depth];
        self.blur.draw(frame, &gathered, Attach::clear(self.spread));
        self.add.draw(frame, &[self.spread], Attach::keep(self.hdr));
    }
}
