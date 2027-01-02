use crate::recipe::Binding::{Compare, Depth, DepthLayers, Filtered, Texels};
use crate::recipe::{
    Binding, CEL, COAT, EFFECTS, HDR, LIT_CONTACT, LIT_EFFECTS, LIT_PLAIN, LIT_TRACED, LIVING,
    PLACE, STYLE, Surface, SurfacePass, WEATHER, WEATHER_NONE,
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
const TRACED_READS: [Binding; 10] = [
    DepthLayers,
    Compare,
    Texels,
    Texels,
    DepthLayers,
    Texels,
    Depth,
    Filtered,
    Depth,
    DepthLayers,
];
const PLAIN: Surface = Surface {
    label: "lit",
    target: HDR,
    depth: CompareFunction::Equal,
    reads: Some(READS.split_at(3).0),
    effects: false,
    solid: &[PLACE, STYLE, LIT_PLAIN, WEATHER_NONE, SHADER, LIVING, CEL],
    coat: &[
        PLACE,
        STYLE,
        LIT_PLAIN,
        WEATHER_NONE,
        SHADER,
        LIVING,
        CEL,
        COAT,
        FIGURES,
    ],
};
macro_rules! relit {
    ($shadow:ident, $dry:expr, $wet:expr) => {
        [
            Surface {
                reads: Some($dry),
                effects: true,
                solid: &[
                    PLACE,
                    STYLE,
                    EFFECTS,
                    LIT_EFFECTS,
                    $shadow,
                    WEATHER_NONE,
                    SHADER,
                    LIVING,
                    CEL,
                ],
                coat: &[
                    PLACE,
                    STYLE,
                    EFFECTS,
                    LIT_EFFECTS,
                    $shadow,
                    WEATHER_NONE,
                    SHADER,
                    LIVING,
                    CEL,
                    COAT,
                    FIGURES,
                ],
                ..PLAIN
            },
            Surface {
                reads: Some($wet),
                effects: true,
                solid: &[
                    PLACE,
                    STYLE,
                    EFFECTS,
                    LIT_EFFECTS,
                    $shadow,
                    ALL,
                    WEATHER,
                    SHADER,
                    LIVING,
                    CEL,
                ],
                coat: &[
                    PLACE,
                    STYLE,
                    EFFECTS,
                    LIT_EFFECTS,
                    $shadow,
                    DUSTED,
                    WEATHER,
                    SHADER,
                    LIVING,
                    CEL,
                    COAT,
                    FIGURES,
                ],
                ..PLAIN
            },
        ]
    };
}

const MAPPED: [Surface; 2] = relit!(LIT_CONTACT, READS.split_at(8).0, &READS);
const TRACED: [Surface; 2] = relit!(LIT_TRACED, &TRACED_READS, &TRACED_READS);

struct Traced {
    shade: Target,
    instead: Target,
    passes: [SurfacePass; 2],
}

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
    mapped: [SurfacePass; 2],
    traced: Option<Traced>,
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
            mapped: MAPPED.map(|surface| SurfacePass::new(device, surface)),
            traced: None,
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

    /// Lights the scene by the sun's shadow in `shade`, as large as the screen and 0 where the sun does not reach, in each frame that wrote it before this pass: whatever its `Look`, with the effects it goes with, and in place of the contact shadows. `instead` is a depth target of `CASCADES` layers cleared to 1, which shadows nothing: a frame that wrote it too reads it in place of the shadow map, but for the sunlight that goes round or through skin; any other frame has the shadows of both.
    #[must_use]
    pub fn with_traced(mut self, device: &Device, shade: Target, instead: Target) -> Self {
        self.trace(device, shade, instead);
        self
    }

    /// `with_traced` for a pass that is in a list already.
    pub fn trace(&mut self, device: &Device, shade: Target, instead: Target) {
        self.traced = Some(Traced {
            shade,
            instead,
            passes: TRACED.map(|surface| SurfacePass::new(device, surface)),
        });
    }
}

impl Module for Lit {
    fn record(&mut self, frame: &mut Frame<'_>) {
        let features = frame.features();
        let traced = self.traced.as_mut();
        let traced = traced.filter(|traced| frame.wrote(traced.shade));
        let relit = features.relit() || traced.is_some();
        let Some([paint, lamps, contact]) = self.effects.filter(|_| relit) else {
            let to = [Attach::clear(self.hdr), Attach::read(self.depth)];
            return self.plain.record(frame, to, &[self.map, self.occlusion]);
        };
        let paint = (1..).contains(&features.decals).then_some(paint);
        let lamps = (1..).contains(&features.lamps).then_some(lamps);
        let contact = features.look.contact.map(|_| contact);
        let seen = self.seen.filter(|&seen| frame.last_wrote(seen));
        let cover = self.cover.filter(|_| features.weather.any());
        let rays = traced.is_some();
        let (map, shade, [dry, wet]) = match traced {
            Some(traced) => {
                let map = Some(traced.instead).filter(|&map| frame.wrote(map));
                let map = map.unwrap_or(self.map);
                (map, Some(traced.shade), &mut traced.passes)
            }
            None => (self.map, contact, &mut self.mapped),
        };
        let mut reads = vec![
            map,
            self.occlusion,
            paint.unwrap_or(self.occlusion),
            lamps.unwrap_or(self.map),
            shade.unwrap_or(self.occlusion),
            self.depth,
            seen.unwrap_or(frame.blank()),
        ];
        if rays {
            reads.extend([cover.unwrap_or(self.depth), self.map]);
        } else {
            reads.extend(cover);
        }
        let pass = if cover.is_some() { wet } else { dry };
        let to = [Attach::clear(self.hdr), Attach::read(self.depth)];
        pass.record(frame, to, &reads);
    }
}
