use crate::recipe::Binding::{Compare, Depth, DepthLayers, Filtered, Texels};
use crate::recipe::{
    Binding, COAT, EFFECTS, HDR, LIT_EFFECTS, LIT_PLAIN, LIVING, PLACE, STYLE, Surface,
    SurfacePass, WEATHER, WEATHER_NONE,
};
use crate::{Attach, Device, Frame, Module, Target, TargetSpec};
use wgpu::CompareFunction;

const SHADER: &str = include_str!("../shaders/lit.wgsl");
const FIGURES: &str = include_str!("../shaders/figures/lit_figures.wgsl");
const ALL: &str = "const HOLDS: f32 = 1.0;";
const DUSTED: &str = "const HOLDS: f32 = 0.45;";
const READS: [Binding; 9] = [
    DepthLayers,
    Compare,
    Texels,
    Texels,
    DepthLayers,
    Texels,
    Depth,
    Filtered,
    Depth,
];
const PLAIN: Surface = Surface {
    label: "lit",
    target: HDR,
    depth: CompareFunction::Equal,
    reads: Some(READS.split_at(3).0),
    effects: false,
    solid: &[PLACE, STYLE, LIT_PLAIN, WEATHER_NONE, SHADER, LIVING],
    coat: &[
        PLACE,
        STYLE,
        LIT_PLAIN,
        WEATHER_NONE,
        SHADER,
        LIVING,
        COAT,
        FIGURES,
    ],
};
const RELIT: Surface = Surface {
    reads: Some(READS.split_at(8).0),
    effects: true,
    solid: &[
        PLACE,
        STYLE,
        EFFECTS,
        LIT_EFFECTS,
        WEATHER_NONE,
        SHADER,
        LIVING,
    ],
    coat: &[
        PLACE,
        STYLE,
        EFFECTS,
        LIT_EFFECTS,
        WEATHER_NONE,
        SHADER,
        LIVING,
        COAT,
        FIGURES,
    ],
    ..PLAIN
};
const WEATHERED: Surface = Surface {
    reads: Some(&READS),
    solid: &[
        PLACE,
        STYLE,
        EFFECTS,
        LIT_EFFECTS,
        ALL,
        WEATHER,
        SHADER,
        LIVING,
    ],
    coat: &[
        PLACE,
        STYLE,
        EFFECTS,
        LIT_EFFECTS,
        DUSTED,
        WEATHER,
        SHADER,
        LIVING,
        COAT,
        FIGURES,
    ],
    ..RELIT
};

/// The lit scene in HDR: the material model under the sun, its shadows and the ambient occlusion.
pub struct Lit {
    pub hdr: Target,
    depth: Target,
    map: Target,
    occlusion: Target,
    effects: Option<[Target; 3]>,
    seen: Option<Target>,
    cover: Option<Target>,
    plain: SurfacePass,
    relit: SurfacePass,
    weathered: SurfacePass,
}

impl Lit {
    pub fn new(device: &mut Device, depth: Target, map: Target, occlusion: Target) -> Self {
        Self {
            hdr: device.target(TargetSpec::screen("hdr", HDR)),
            depth,
            map,
            occlusion,
            effects: None,
            seen: None,
            cover: None,
            plain: SurfacePass::new(device, PLAIN),
            relit: SurfacePass::new(device, RELIT),
            weathered: SurfacePass::new(device, WEATHERED),
        }
    }

    /// Lets a scene's decals (`paint`), point light shadows (`lamps`), contact shadows, environment light and visibility mask reach the surfaces.
    #[must_use]
    pub fn with_effects(mut self, paint: Target, lamps: Target, contact: Target) -> Self {
        self.effects = Some([paint, lamps, contact]);
        self
    }

    /// Lets water show what the last frame `seen` did, with the effects it goes with.
    #[must_use]
    pub fn with_reflections(mut self, seen: Target) -> Self {
        self.seen = Some(seen);
        self
    }

    /// Lets rain and snow lie on the surfaces, except under what `cover` shows from above, with the effects it goes with.
    #[must_use]
    pub fn with_weather(mut self, cover: Target) -> Self {
        self.cover = Some(cover);
        self
    }
}

impl Module for Lit {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let features = frame.features();
        let effects = self.effects.filter(|_| features.relit());
        let mut reads = vec![self.map, self.occlusion];
        let mut pass = &mut self.plain;
        if let Some([paint, lamps, contact]) = effects {
            let paint = (1..).contains(&features.decals).then_some(paint);
            let lamps = (1..).contains(&features.lamps).then_some(lamps);
            let contact = features.look.contact.map(|_| contact);
            reads.push(paint.unwrap_or(self.occlusion));
            reads.push(lamps.unwrap_or(self.map));
            reads.push(contact.unwrap_or(self.occlusion));
            let seen = self.seen.filter(|&seen| frame.last_wrote(seen));
            reads.extend([self.depth, seen.unwrap_or(frame.blank())]);
            pass = &mut self.relit;
            if let Some(cover) = self.cover.filter(|_| features.weather.any()) {
                reads.push(cover);
                pass = &mut self.weathered;
            }
        }
        let to = [Attach::clear(self.hdr), Attach::read(self.depth)];
        pass.record(frame, to, &reads);
    }
}
