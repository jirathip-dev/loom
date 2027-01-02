use super::Reel;
use loom_render::{Handout, Look, Weather};

const AS_IT_IS: f32 = 1.0;

/// Something a scene has that a traced frame does not show, or shows another way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Missing {
    Cutaway,
    Visibility,
    WrappedLight,
    TintedAmbient,
    Rim,
    WeatherOnFibres,
    PatternOnFibres,
    GlowOnFibres,
    ShineOnFibres,
    StretchedView,
    SkewedView,
    MirrorStrength,
    LightInSkin,
    ShineAlongHair,
    DrawnShade,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cutaway => "the cutaway, which opens what stands before the eye",
            Self::Visibility => "the visibility mask, which hides what was not seen",
            Self::WrappedLight => "a material's wrapped light",
            Self::TintedAmbient => "a material's tint of the light from all around",
            Self::Rim => "a material's rim",
            Self::WeatherOnFibres => "rain and snow on a figure's fibres",
            Self::PatternOnFibres => "the pattern of a material's texture on a figure's fibres",
            Self::GlowOnFibres => "the light of its own that a material gives a figure's fibres",
            Self::ShineOnFibres => "a metal's shine or water's waves on a figure's fibres",
            Self::StretchedView => "a view that is not as wide as its picture",
            Self::SkewedView => {
                "a view that is mirrored, or whose middle or ends are not straight before the eye"
            }
            Self::MirrorStrength => "how strongly the environment light is mirrored, other than 1",
            Self::LightInSkin => "what sets skin apart: the light that goes into it, its oil and its wet places",
            Self::ShineAlongHair => "what sets hair drawn as strips apart: light and shine along its strands, and its dark roots",
            Self::DrawnShade => "what sets a cel surface apart: its flat shade with a clean edge, and a colour that no exposure changes",
        })
    }
}

impl Reel {
    pub(super) fn lacks<const N: usize>(&mut self, of: [(bool, Missing); N]) {
        let had = of.into_iter().filter(|(had, _)| *had);
        self.missing.extend(had.map(|(_, what)| what));
    }

    pub(super) fn told(&mut self, out: &Handout) {
        let Handout {
            scene: _,
            eye: _,
            look,
            weather,
            placed: _,
            draws: _,
            coats,
            particles: _,
            falling: _,
            decals: _,
            lamp_shadows: _,
            cutaway,
            masked,
        } = out;
        let Look {
            environment,
            contact: _,
            bounce: _,
            shafts: _,
            soft_occlusion: _,
            edges: _,
            focus: _,
            reflections: _,
        } = look;
        let Weather {
            rain: _,
            snow: _,
            wet,
            lying,
        } = weather;
        let mirrored = environment.map_or(AS_IT_IS, |light| light.specular);
        self.lacks([
            ((mirrored - AS_IT_IS).abs() > 0.0, Missing::MirrorStrength),
            (*cutaway, Missing::Cutaway),
            (*masked, Missing::Visibility),
            (
                !coats.is_empty() && wet.max(*lying) > 0.0,
                Missing::WeatherOnFibres,
            ),
        ]);
    }
}
