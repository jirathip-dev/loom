/// The one setting of traced light. `Off` keeps and traces nothing: the frame is that of a `Gpu` to the last bit. `Low` casts a ray for every other pixel by turns, `Medium` one for each pixel, and `High` four; what a step costs lies with the size of the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Quality {
    #[default]
    Off,
    Low,
    Medium,
    High,
}

impl Quality {
    /// Every step, for a menu.
    pub const ALL: [Self; 4] = [Self::Off, Self::Low, Self::Medium, Self::High];

    pub(crate) fn steps(self) -> Option<Steps> {
        let steps = |rays, part| Some(Steps { rays, part });
        match self {
            Self::Off => None,
            Self::Low => steps(1, 2),
            Self::Medium => steps(1, 1),
            Self::High => steps(4, 1),
        }
    }
}

/// How many rays a pixel casts, and that one of `part` pixels casts them in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steps {
    pub rays: u32,
    pub part: u32,
}

/// Which effects are traced while the rays are on. One that is off is drawn as it is without rays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
    /// The sun's shadow, and that of fibres, in place of its shadow map.
    pub shadows: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Self { shadows: true }
    }
}

impl Effects {
    pub(crate) fn any(self) -> bool {
        self.shadows
    }
}

#[cfg(test)]
mod tests {
    use super::{Effects, Quality, Steps};

    #[test]
    fn off_is_the_default_and_each_step_casts_more_rays_than_the_one_before() {
        assert_eq!(Quality::default(), Quality::Off);
        let all = Quality::ALL.map(Quality::steps);
        let rays = |steps: Option<Steps>| steps.map_or(0, |own| own.rays * 12 / own.part);
        assert_eq!(all.map(rays), [0, 6, 12, 48]);
        assert!(Quality::ALL.is_sorted());
    }

    #[test]
    fn every_effect_is_on_unless_it_is_turned_off() {
        assert!(Effects::default().any());
        assert!(!Effects { shadows: false }.any());
    }
}
