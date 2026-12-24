use crate::recipe::{Caster, DEPTH, casting};
use crate::{
    Attach, Device, Extent, Face, Frame, LAMP_AXES, MAX_LAMP_SHADOWS, Module, Target, TargetSpec,
};
use glam::Vec3;
use wgpu::RenderPipeline;

const MAP_SIZE: u32 = 512;
const LAYERS: usize = MAX_LAMP_SHADOWS * LAMP_AXES.len();

/// The nearest point lights' shadow maps: six depth layers a light. Records nothing until a scene asks for them.
pub struct Lamps {
    pub map: Target,
    made: Option<(RenderPipeline, Vec<Caster>)>,
}

impl Lamps {
    pub fn new(device: &mut Device) -> Self {
        let map = device.target(TargetSpec {
            label: "lamps",
            format: DEPTH,
            extent: Extent::Fixed {
                width: MAP_SIZE,
                height: MAP_SIZE,
                layers: u32::try_from(LAYERS).unwrap_or(1),
            },
        });
        Self { map, made: None }
    }
}

impl Module for Lamps {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let used = frame.features().lamps * LAMP_AXES.len();
        if used == 0 {
            return;
        }
        let (pipeline, casters) = self.made.get_or_insert_with(|| {
            let (layout, pipeline) = casting(frame.wgpu(), "lamps");
            let caster = |_| Caster::new(frame.wgpu(), &layout);
            (pipeline, (0..LAYERS).map(caster).collect())
        });
        let matrices = frame.effects().lamps;
        let lights = frame.scene().point_pos;
        let faces = lights.iter().flat_map(|&[x, y, z, radius]| {
            LAMP_AXES.map(|(along, _)| Face {
                at: Vec3::new(x, y, z),
                radius,
                along,
            })
        });
        let layers = casters.iter().zip(&matrices).zip(faces).take(used);
        for (layer, ((caster, matrix), face)) in (0..).zip(layers) {
            let bound = caster.set(frame.queue(), matrix);
            let mut pass = frame.pass("lamps", None, Some(Attach::clear(self.map).layer(layer)));
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bound, &[]);
            pass.draw_seen(face);
        }
    }
}
