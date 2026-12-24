use crate::recipe::{Read, Screen, blank, image};
use crate::{Attach, Device, Frame, Module, Target};
use wgpu::TextureFormat;

#[derive(Clone, Copy)]
struct Part {
    image: Target,
    history: Target,
    settled: Target,
}

/// Blends each jittered frame into the last ones where the eye saw the same place, held within the colours around it now.
pub struct Settle {
    depth: Target,
    hdr: Part,
    sky: Part,
    light: Option<Part>,
    none: Target,
    pass: Screen,
}

impl Settle {
    /// Settles `hdr`, whose pixels are still all sky or all surface, and leaves in `share` how much of each is sky.
    pub fn new(device: &mut Device, hdr: Target, depth: Target, share: Target) -> Self {
        let shader = include_str!("../shaders/settle.wgsl");
        let mut kinds = [Read::Colour; 6];
        kinds[5] = Read::Depth;
        Self {
            depth,
            hdr: Part {
                image: hdr,
                history: image(device, "history"),
                settled: image(device, "settled"),
            },
            sky: Part {
                image: share,
                history: image(device, "sky history"),
                settled: image(device, "settled sky"),
            },
            light: None,
            none: blank(device),
            pass: Screen::new(
                device,
                "settle",
                shader,
                &kinds,
                TextureFormat::Rgba16Float,
                None,
            ),
        }
    }

    /// Settles the `light` that stands before the sky as the hdr that holds it, so `Tone` can still tell them apart.
    #[must_use]
    pub fn with_effects(self, device: &mut Device, light: Target) -> Self {
        Self {
            light: Some(Part {
                image: light,
                history: image(device, "sheer history"),
                settled: image(device, "settled sheer"),
            }),
            ..self
        }
    }
}

impl Module for Settle {
    fn record(&mut self, frame: &mut Frame<'_>) {
        if frame.features().look.edges.is_none() {
            return;
        }
        let light = self.light.filter(|light| frame.wrote(light.image));
        let before = light.filter(|light| frame.last_wrote(light.history));
        let reads = [
            self.hdr.image,
            light.map_or(self.none, |light| light.image),
            self.hdr.history,
            self.sky.history,
            before.map_or(self.none, |light| light.history),
            self.depth,
        ];
        let parts: Vec<Part> = [self.hdr, self.sky].into_iter().chain(light).collect();
        let to: Vec<Attach> = parts
            .iter()
            .map(|part| Attach::clear(part.settled))
            .collect();
        self.pass.draw_into(frame, &reads, &to);
        for part in parts {
            frame.copy("settle", part.settled, part.history);
            frame.copy("settle", part.settled, part.image);
        }
    }
}
