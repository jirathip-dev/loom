use crate::recipe::{Caster, DEPTH, casting};
use crate::{Attach, CASCADES, Device, Extent, Frame, Module, Target, TargetSpec};
use wgpu::RenderPipeline;

const MAP_SIZE: u32 = 2048;

/// The sun's shadow map: one depth layer a cascade, drawn from the scene's draws.
pub struct Shadow {
    pub map: Target,
    pipeline: RenderPipeline,
    cascades: [Caster; CASCADES],
}

impl Shadow {
    pub fn new(device: &mut Device) -> Self {
        let map = device.target(TargetSpec {
            label: "shadow",
            format: DEPTH,
            extent: Extent::Fixed {
                width: MAP_SIZE,
                height: MAP_SIZE,
                layers: u32::try_from(CASCADES).unwrap_or(1),
            },
        });
        let gpu = device.wgpu();
        let (layout, pipeline) = casting(gpu, "shadow");
        Self {
            map,
            pipeline,
            cascades: std::array::from_fn(|_| Caster::new(gpu, &layout)),
        }
    }
}

impl Module for Shadow {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let matrices = frame.scene().cascades;
        for (layer, (caster, matrix)) in (0..).zip(self.cascades.iter().zip(&matrices)) {
            let bound = caster.set(frame.queue(), matrix);
            let mut pass = frame.pass("shadow", None, Some(Attach::clear(self.map).layer(layer)));
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bound, &[]);
            pass.draw_scene(None);
        }
    }
}
