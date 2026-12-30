use crate::Thing;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const DARK: f32 = 0.45;
const DARKER: f32 = 0.1;
const GLOSSY: f32 = 0.08;
const DULL: f32 = 0.3;

/// How wet a place is: how full of water it is, and how much of a film lies on it, both from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Damp {
    /// What makes it darker, and draws fibres together: `loom_render::Worn` takes it as `wet`.
    pub soaked: f32,
    /// What makes it shine.
    pub film: f32,
}

impl Damp {
    /// What its colour is multiplied by: 1 dry and 0.55 full of water, as fibres are drawn. A film alone darkens a little.
    #[must_use]
    pub fn shade(&self) -> f32 {
        1.0 - DARK * self.soaked - DARKER * self.film * (1.0 - self.soaked)
    }

    /// How rough it looks where it is as rough as `dry` without water: a film makes it glossy, and what is in it takes a third of the way there.
    #[must_use]
    pub fn roughness(&self, dry: f32) -> f32 {
        let smooth = self.film.max(self.soaked * DULL);
        dry * (1.0 - smooth) + GLOSSY.min(dry) * smooth
    }
}

/// A wet place on a thing, as wet as it says up to half of `radius` from its middle, and from there on less, to nothing at its edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stain {
    /// What is wet: none is the ground.
    pub on: Option<Thing>,
    /// Where, in the thing's own space at rest, in which its mesh is made too: `Piece::matrix`, or `Soft::bind` and `Soft::at`, say where that is in the world.
    pub at: Vec3,
    /// The way out there, at rest. None if it is wet right through, as a cloth is.
    pub normal: Option<Vec3>,
    pub radius: f32,
    pub damp: Damp,
}

/// All that is wet at one time, as plain values to save beside a frame of a film and to draw it from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stains {
    each: Vec<Stain>,
    widest: f32,
}

fn fades(share: f32) -> f32 {
    let on = (share * 2.0 - 1.0).clamp(0.0, 1.0);
    1.0 - on * on * (3.0 - 2.0 * on)
}

impl FromIterator<Stain> for Stains {
    fn from_iter<T: IntoIterator<Item = Stain>>(each: T) -> Self {
        let mut each: Vec<Stain> = each.into_iter().collect();
        each.sort_by(|a, b| a.on.cmp(&b.on).then(a.at.x.total_cmp(&b.at.x)));
        let widest = each.iter().map(|own| own.radius).fold(0.0, f32::max);
        Self { each, widest }
    }
}

impl Stains {
    /// Every wet place, those of one thing together.
    #[must_use]
    pub fn each(&self) -> &[Stain] {
        &self.each
    }

    /// Those of one thing.
    #[must_use]
    pub fn on(&self, on: Option<Thing>) -> &[Stain] {
        let start = self.each.partition_point(|own| own.on < on);
        let end = self.each.partition_point(|own| own.on <= on);
        self.each.get(start..end).unwrap_or_default()
    }

    /// How wet a thing is at a place of its own space at rest where `out` is the way out of it, such as a corner of its mesh. With no way out it is what is wettest there, on whichever side.
    #[must_use]
    pub fn at(&self, on: Option<Thing>, at: Vec3, out: Vec3) -> Damp {
        let own = self.on(on);
        let first = at.x - self.widest;
        let start = own.partition_point(|own| own.at.x.total_cmp(&first).is_lt());
        let near = own.iter().skip(start);
        let near = near.take_while(|own| own.at.x <= at.x + self.widest);
        let near = near.filter(|own| {
            let way = own.normal.map(|normal| normal.dot(out));
            out == Vec3::ZERO || way.is_none_or(|way| way > 0.0)
        });
        near.fold(Damp::default(), |all, own| {
            let much = fades(own.at.distance(at) / own.radius);
            Damp {
                soaked: all.soaked.max(own.damp.soaked * much),
                film: all.film.max(own.damp.film * much),
            }
        })
    }

    /// Those of one thing as no more than `most` balls, for what can take only so many, such as the 256 places of a figure's fibres: those that are close together become one that is as wide as they are. Each is within one of the balls, unless `most` is 0.
    #[must_use]
    pub fn gathered(&self, on: Option<Thing>, most: usize) -> Vec<Stain> {
        let own = self.on(on);
        let low = own.iter().fold(Vec3::INFINITY, |low, own| low.min(own.at));
        let mut now = own.to_vec();
        let mut size = self.widest.max(f32::MIN_POSITIVE);
        while now.len() > most && size.is_finite() {
            size *= 2.0;
            let mut groups: BTreeMap<[u32; 3], Vec<Stain>> = BTreeMap::new();
            for own in own {
                let square = ((own.at - low) / size).floor() + 0.0;
                let square = square.to_array().map(f32::to_bits);
                groups.entry(square).or_default().push(*own);
            }
            now = groups
                .values()
                .filter_map(|group| together(group))
                .collect();
        }
        now.truncate(most);
        now
    }
}

fn together(group: &[Stain]) -> Option<Stain> {
    let wide = |own: &Stain| own.radius * own.radius;
    let all: f32 = group.iter().map(wide).sum();
    let share = |of: &dyn Fn(&Stain) -> f32| {
        let sum: f32 = group.iter().map(|own| of(own) * wide(own)).sum();
        sum / all
    };
    let at = group.iter().map(|own| own.at * wide(own)).sum::<Vec3>() / all;
    let far = group.iter().map(|own| own.at.distance(at) + own.radius);
    Some(Stain {
        on: group.first()?.on,
        at,
        normal: None,
        radius: far.fold(0.0, f32::max),
        damp: Damp {
            soaked: share(&|own| own.damp.soaked),
            film: share(&|own| own.damp.film),
        },
    })
}
