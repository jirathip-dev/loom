use crate::recipe::{Read, Screen};
use crate::{Attach, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::TextureFormat;

const SHADE: TextureFormat = TextureFormat::R8Unorm;

/// The sun's contact shadows, marched through the prepass's depth; the lit pass multiplies them into the shadow map's.
pub struct Contact {
    pub shade: Target,
    reads: [Target; 2],
    pass: Screen,
}

impl Contact {
    pub fn new(device: &mut Device, depth: Target, normal: Target) -> Self {
        let shade = device.target(TargetSpec {
            label: "contact",
            format: SHADE,
            extent: Extent::Screen,
        });
        let shader = include_str!("../shaders/contact.wgsl");
        let kinds = [Read::Depth, Read::Colour];
        Self {
            shade,
            reads: [depth, normal],
            pass: Screen::new(device, "contact", shader, &kinds, SHADE, None),
        }
    }
}

impl Module for Contact {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.contact.is_some() {
            self.pass
                .draw(frame, &self.reads, Attach::clear(self.shade));
        }
    }
}
