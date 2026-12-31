use std::collections::BTreeSet;
use std::sync::Arc;

use loom_audio::{Mixer, Play};
use loom_physics::Vec3;
use loom_render::Mat4;

use super::cast::Cast;
use super::feel::{Thing, Told, Voices, Wets};
use super::form::Form;
use super::script::{BEFORE, SECS};
use super::stage::{Detail, Stage, Tick};
use crate::number::{real, whole};

#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub cast: Cast,
    pub forms: Arc<Vec<Form>>,
    pub ticks: Vec<Tick>,
    /// Each sound at its second of the scene.
    pub plays: Vec<(f32, Play)>,
    pub mixer: Mixer,
    /// Which things touched at any time.
    pub met: BTreeSet<(Thing, Thing)>,
    pub least_volume: f32,
    rate: u32,
    frame: usize,
}

fn mixed(one: Mat4, other: Mat4, share: f32) -> Mat4 {
    one + (other - one) * share
}

fn bones(one: &[Mat4], other: &[Mat4], share: f32) -> Vec<Mat4> {
    let both = one.iter().zip(other);
    both.map(|(one, other)| mixed(*one, *other, share))
        .collect()
}

impl Run {
    pub(crate) fn new(cast: Cast, detail: Detail, long: (f32, u32)) -> Option<Self> {
        Self::listened(cast, detail, long, |_, _, _| {})
    }

    pub(crate) fn listened(
        cast: Cast,
        detail: Detail,
        (secs, frames): (f32, u32),
        mut each: impl FnMut(f32, Vec<Told>, Wets),
    ) -> Option<Self> {
        let mut voices = Voices::new(&cast, None)?;
        let mut stage = Stage::new(cast, detail)?;
        let (mut ticks, mut plays) = (Vec::new(), Vec::new());
        let mut least_volume = f32::MAX;
        let dt = 1.0 / real(detail.rate);
        let steps = whole((secs.min(SECS) + BEFORE) * real(detail.rate)).max(0);
        for _ in 0..steps {
            let (told, wet) = stage.step();
            let at = stage.secs();
            let heard = voices.heard(dt, &told, &wet);
            each(at, told, wet);
            least_volume = least_volume.min(stage.least_volume());
            if at >= -0.5 * dt {
                plays.extend(heard.into_iter().map(|own| (at.max(0.0), own)));
                ticks.push(stage.tick());
            }
        }
        let frame = detail.rate / frames.max(1);
        Some(Self {
            cast: stage.cast,
            forms: stage.forms,
            ticks,
            plays,
            mixer: voices.mixer,
            met: stage.feel.every,
            least_volume,
            rate: detail.rate,
            frame: usize::try_from(frame).unwrap_or(1).max(1),
        })
    }

    pub(crate) fn at(&self, secs: f32) -> Tick {
        let far = (secs * real(self.rate)).max(0.0);
        let last = self.ticks.len().saturating_sub(1);
        let nth = |at: f32| usize::try_from(whole(at)).unwrap_or(0).min(last);
        let (first, share) = (nth(far.floor()), far.fract());
        let worn = (nth(far.round()) + self.frame / 2) / self.frame * self.frame;
        let tick = |at: usize| self.ticks.get(at.min(last));
        let (Some(one), Some(next), Some(worn)) = (tick(first), tick(first + 1), tick(worn)) else {
            return Tick::default();
        };
        let palettes = one.palettes.iter().zip(&next.palettes);
        let [left, right] = &one.faces;
        let [to_left, to_right] = &next.faces;
        let beads = one.beads.iter().map(|(name, own)| {
            let then = next.beads.iter().find(|other| other.0 == *name);
            let goes = then.filter(|then| landed(*own) == landed(then.1));
            (*name, goes.map_or(*own, |then| mixed(*own, then.1, share)))
        });
        Tick {
            palettes: palettes
                .map(|(one, next)| bones(one, next, share))
                .collect(),
            worn: worn.worn.clone(),
            ground: worn.ground.clone(),
            faces: [bones(left, to_left, share), bones(right, to_right, share)],
            hard: mixed(one.hard, next.hard, share),
            beads: beads.collect(),
            water: if share < 0.5 { &one.water } else { &next.water }.clone(),
        }
    }
}

fn landed(own: Mat4) -> bool {
    let size = |axis: loom_render::Mat4, way: Vec3| axis.transform_vector3(way).length();
    let (wide, high) = (size(own, Vec3::X), size(own, Vec3::Y));
    (wide - high).abs() > 0.02 * wide
}
