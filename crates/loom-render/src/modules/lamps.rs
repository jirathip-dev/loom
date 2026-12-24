use crate::recipe::{Casters, DEPTH};
use crate::{Device, Face, Frame, LAMP_AXES, MAX_LAMP_SHADOWS, Module, Target, TargetSpec};
use glam::Vec3;

const SIDE: u32 = 512;
const LAYERS: usize = MAX_LAMP_SHADOWS * LAMP_AXES.len();

/// The nearest point lights' shadow maps: six depth layers a light. Records nothing until a scene asks for them.
pub struct Lamps {
    pub map: Target,
    casters: Option<Casters>,
}

impl Lamps {
    pub fn new(device: &mut Device) -> Self {
        let layers = u32::try_from(LAYERS).unwrap_or(1);
        Self {
            map: device.target(TargetSpec::fixed("lamps", DEPTH, (SIDE, SIDE), layers)),
            casters: None,
        }
    }
}

impl Module for Lamps {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let used = frame.features().lamps * LAMP_AXES.len();
        if used == 0 {
            return;
        }
        let casters = self
            .casters
            .get_or_insert_with(|| Casters::new(frame.wgpu(), "lamps", LAYERS));
        let lights = frame.scene().point_pos;
        let faces = lights.iter().flat_map(|&[x, y, z, radius]| {
            let at = Vec3::new(x, y, z);
            LAMP_AXES.map(|(along, _)| Some(Face { at, radius, along }))
        });
        let matrices = frame.effects().lamps;
        casters.record(frame, self.map, matrices.into_iter().zip(faces).take(used));
    }
}
