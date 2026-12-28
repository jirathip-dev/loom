use super::deep::{Holds, Probe, Slack, deepest};
use super::near::On;
use super::pose::Layer;
use super::triangle::Triangle;
use crate::Bounds;
use glam::{DVec3, Vec3};

const MORE: f64 = 1e-7;

struct Shell<'a> {
    layer: &'a Layer,
    slack: f64,
}

impl Shell<'_> {
    fn seen(&self, p: DVec3, slack: f64) -> Probe {
        let place = self.layer.outside_within(p, DVec3::ZERO, slack);
        let inside = !self.layer.clear(p);
        let far = place.at.distance(p);
        Probe {
            on: place.on,
            exit: place.at,
            inside,
            far,
            most: if inside { far } else { -far },
        }
    }
}

impl Holds for Shell<'_> {
    fn holds(&self) -> Option<Bounds> {
        let whole = self.layer.body().whole().copied()?;
        let round = Vec3::splat(self.layer.round);
        Some(Bounds {
            min: (whole.min - round).map(f32::next_down),
            max: (whole.max + round).map(f32::next_up),
        })
    }

    fn probe(&mut self, p: DVec3) -> Option<Probe> {
        Some(self.seen(p, self.slack))
    }

    fn refined(&mut self, p: DVec3, _near: Probe) -> Option<Probe> {
        Some(self.seen(p, 0.0))
    }

    fn furthest(&self, probe: &Probe, corners: &[DVec3]) -> f64 {
        let far = corners.iter().map(|corner| corner.distance(probe.exit));
        far.fold(0.0, f64::max)
    }

    fn frees(&self, piece: &Triangle, probe: &Probe, most: f64) -> bool {
        let middle = piece.iter().sum::<DVec3>() / 3.0;
        let side = if probe.inside { most } else { -most };
        let way = (probe.exit - middle).normalize_or_zero() * side;
        let moved = piece.map(|corner| corner + way);
        let [first, ..] = moved;
        let round = f64::from(self.layer.round);
        !self.layer.body().comes_within(round, &moved) && !self.layer.holds(first)
    }
}

/// The places of two things where the core of one is deepest under the outside of the other, all its parts and their `round` together, and whether it is the first whose core that is; `None` where that is no deeper than `known`, which is how deep they are at `on`.
pub fn covered(
    layers: [&Layer; 2],
    on: [On; 2],
    known: f64,
    slack: Slack,
) -> Option<([On; 2], bool)> {
    let ([one, other], [own, there]) = (layers, on);
    let search = |core: &Layer, layer: &Layer, known: f64, guess: On| {
        let (round, back) = (f64::from(layer.round), f64::from(core.round));
        let floor = known - back + round * MORE;
        let meets = round > 0.0 && known >= back;
        let found = meets.then(|| {
            let there = Shell {
                layer,
                slack: slack.deeper / 3.0,
            };
            let guesses = [Some(guess), None];
            deepest(core.body(), there, true, floor, slack, guesses)
        });
        found.flatten().map(|found| (found, found.under + back))
    };
    let first = search(one, other, known, own);
    let known = first.map_or(known, |(_, deep)| deep);
    let second = search(other, one, known, there);
    let second = second.map(|(found, _)| ([found.other, found.own], false));
    second.or_else(|| first.map(|(found, _)| ([found.own, found.other], true)))
}
