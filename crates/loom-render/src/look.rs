use crate::Scene;
use crate::material::{finite_non_neg, finite_unit};

const FARTHEST: f32 = 10_000.0;

/// How a frame is finished, a setting a feature: each `None` or `false` costs nothing and changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub environment: Option<EnvironmentLight>,
    pub contact: Option<ContactShadows>,
    pub bounce: Option<LightBounce>,
    pub shafts: Option<SunShafts>,
    /// Blurs the ambient occlusion along each surface.
    pub soft_occlusion: bool,
    pub edges: Option<SmoothEdges>,
    pub focus: Option<DepthOfField>,
}

/// Light from the scene's own sky and horizon above and the lit ground below, added to the flat ambient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvironmentLight {
    /// The ground's albedo: how much of the sun and the sky it throws back up.
    pub ground: [f32; 3],
    /// How much falls on a surface by its normal.
    pub diffuse: f32,
    /// How much a surface mirrors, sharper the smoother it is.
    pub specular: f32,
}

impl Default for EnvironmentLight {
    fn default() -> Self {
        Self {
            ground: [0.25, 0.22, 0.18],
            diffuse: 0.5,
            specular: 1.0,
        }
    }
}

/// Short shadows of the sun found on the screen, where the shadow map is too coarse to hold them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactShadows {
    /// How far in metres a shadow reaches.
    pub length: f32,
}

impl Default for ContactShadows {
    fn default() -> Self {
        Self { length: 0.3 }
    }
}

/// Colour thrown from each lit surface on the screen onto its neighbours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightBounce {
    pub strength: f32,
    /// How far in metres the colour carries.
    pub radius: f32,
}

impl Default for LightBounce {
    fn default() -> Self {
        Self {
            strength: 1.0,
            radius: 1.5,
        }
    }
}

/// Sunlight seen in the air, dark where the shadow cascades are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunShafts {
    /// The share of the sun's light a metre of air scatters.
    pub density: f32,
    /// How far in metres from the eye the air is lit.
    pub reach: f32,
}

impl Default for SunShafts {
    fn default() -> Self {
        Self {
            density: 0.01,
            reach: 60.0,
        }
    }
}

/// Edges smoothed over frames: each is drawn a part of a pixel aside and blended into the last ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothEdges {
    /// The share of a pixel kept from the last frames, at most 0.98.
    pub history: f32,
}

impl Default for SmoothEdges {
    fn default() -> Self {
        Self { history: 0.9 }
    }
}

/// Blur by distance from the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthOfField {
    /// The metres from the eye that are sharpest.
    pub distance: f32,
    /// The metres before and behind it that stay sharp; the blur is full at twice that.
    pub range: f32,
    /// The largest blur's radius, a share of the image's height, at most 0.03.
    pub blur: f32,
}

impl Default for DepthOfField {
    fn default() -> Self {
        Self {
            distance: 10.0,
            range: 4.0,
            blur: 0.008,
        }
    }
}

fn metres(value: f32) -> f32 {
    finite_non_neg(value).min(FARTHEST)
}

impl Look {
    fn sanitized(self) -> Self {
        let environment = self.environment.map(|light| EnvironmentLight {
            ground: light.ground.map(finite_unit),
            diffuse: finite_non_neg(light.diffuse),
            specular: finite_non_neg(light.specular),
        });
        let contact = self.contact.map(|shadows| ContactShadows {
            length: metres(shadows.length),
        });
        let bounce = self.bounce.map(|bounce| LightBounce {
            strength: finite_non_neg(bounce.strength),
            radius: metres(bounce.radius),
        });
        let shafts = self.shafts.map(|shafts| SunShafts {
            density: finite_unit(shafts.density),
            reach: metres(shafts.reach),
        });
        let edges = self.edges.map(|edges| SmoothEdges {
            history: finite_unit(edges.history).min(0.98),
        });
        let focus = self.focus.map(|focus| DepthOfField {
            distance: metres(focus.distance),
            range: metres(focus.range).max(0.01),
            blur: finite_unit(focus.blur).min(0.03),
        });
        Self {
            environment: environment.filter(|light| light.diffuse + light.specular > 0.0),
            contact: contact.filter(|shadows| shadows.length > 0.0),
            bounce: bounce.filter(|bounce| bounce.strength * bounce.radius > 0.0),
            shafts: shafts.filter(|shafts| shafts.density * shafts.reach > 0.0),
            soft_occlusion: self.soft_occlusion,
            edges: edges.filter(|edges| edges.history > 0.0),
            focus: focus.filter(|focus| focus.blur > 0.0),
        }
    }
}

impl Scene {
    /// Sets how this frame is finished.
    pub fn look(&mut self, look: Look) {
        self.look = look.sanitized();
    }
}
