use crate::Scene;
use crate::material::{finite_non_neg, finite_unit, settings};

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
    pub reflections: Option<WaterReflections>,
}

settings! {
    /// Light from the scene's own sky and horizon above and the lit ground below, added to the flat ambient.
    pub struct EnvironmentLight {
        /// The ground's albedo: how much of the sun and the sky it throws back up.
        pub ground: [f32; 3] = [0.25, 0.22, 0.18] => |ground: [f32; 3]| ground.map(finite_unit),
        /// How much falls on a surface by its normal.
        pub diffuse: f32 = 0.5 => finite_non_neg,
        /// How much a surface mirrors, sharper the smoother it is.
        pub specular: f32 = 1.0 => finite_non_neg,
    }

    /// Short shadows of the sun found on the screen, where the shadow map is too coarse to hold them.
    pub struct ContactShadows {
        /// How far in metres a shadow reaches.
        pub length: f32 = 0.3 => metres,
    }

    /// Colour thrown from each lit surface on the screen onto its neighbours.
    pub struct LightBounce {
        pub strength: f32 = 1.0 => finite_non_neg,
        /// How far in metres the colour carries.
        pub radius: f32 = 1.5 => metres,
    }

    /// Sunlight seen in the air, dark where the shadow cascades are.
    pub struct SunShafts {
        /// The share of the sun's light a metre of air scatters.
        pub density: f32 = 0.01 => finite_unit,
        /// How far in metres from the eye the air is lit.
        pub reach: f32 = 60.0 => metres,
    }

    /// Edges smoothed over frames: each is drawn a part of a pixel aside and blended into the last ones.
    pub struct SmoothEdges {
        /// The share of a pixel kept from the last frames, at most 0.98.
        pub history: f32 = 0.9 => |history| finite_unit(history).min(0.98),
    }

    /// Blur by distance from the eye.
    pub struct DepthOfField {
        /// The metres from the eye that are sharpest.
        pub distance: f32 = 10.0 => metres,
        /// The metres before and behind it that stay sharp; the blur is full at twice that.
        pub range: f32 = 4.0 => |range| metres(range).max(0.01),
        /// The largest blur's radius, a share of the image's height, at most 0.03.
        pub blur: f32 = 0.008 => |blur| finite_unit(blur).min(0.03),
    }

    /// What stands by `Water` seen in it: only what the last frame showed, and the sky's colour where it showed nothing.
    pub struct WaterReflections {
        /// The share of a reflection seen looking straight down, where real water has nearly none; it grows to all of it along the surface.
        pub strength: f32 = 0.35 => finite_unit,
        /// How far in metres from the water a thing still shows in it.
        pub reach: f32 = 15.0 => metres,
    }
}

fn metres(value: f32) -> f32 {
    finite_non_neg(value).min(FARTHEST)
}

impl Look {
    fn sanitized(self) -> Self {
        let environment = self.environment.map(EnvironmentLight::sanitized);
        let contact = self.contact.map(ContactShadows::sanitized);
        let bounce = self.bounce.map(LightBounce::sanitized);
        let shafts = self.shafts.map(SunShafts::sanitized);
        let edges = self.edges.map(SmoothEdges::sanitized);
        let focus = self.focus.map(DepthOfField::sanitized);
        let reflections = self.reflections.map(WaterReflections::sanitized);
        Self {
            environment: environment.filter(|light| light.diffuse + light.specular > 0.0),
            contact: contact.filter(|shadows| shadows.length > 0.0),
            bounce: bounce.filter(|bounce| bounce.strength * bounce.radius > 0.0),
            shafts: shafts.filter(|shafts| shafts.density * shafts.reach > 0.0),
            soft_occlusion: self.soft_occlusion,
            edges: edges.filter(|edges| edges.history > 0.0),
            focus: focus.filter(|focus| focus.blur > 0.0),
            reflections: reflections.filter(|water| water.strength * water.reach > 0.0),
        }
    }
}

impl Scene {
    /// Sets how this frame is finished.
    pub fn look(&mut self, look: Look) {
        self.look = look.sanitized();
    }
}

#[cfg(test)]
mod tests;
