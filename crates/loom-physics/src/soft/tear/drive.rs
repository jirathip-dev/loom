use super::super::Row;
use super::{Cut, Line, Net, Opening, Slit, Soft, Tearing, pick};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

const WINDOW: f32 = 0.03;
const REACH: f32 = 0.055;
const ONWARD: f32 = 0.5;
const BESIDE: f32 = 0.001;

/// What a tear did in a step: where its tip came to, how hard it was pulled there, and the parts there are now.
pub type Torn = (Vec3, f32, Vec<Soft>);

struct Pull {
    ends: [u32; 2],
    place: Vec3,
    normal: Vec3,
    stress: f32,
}

impl Pull {
    fn new(ends: [u32; 2], [a, b]: [Vec3; 2], [p, q]: [Vec3; 2], scale: f32) -> Self {
        let long = a.distance(b);
        let stress = if long > 1e-7 {
            (p.distance(q) / long - 1.0).max(0.0) * scale
        } else {
            0.0
        };
        Self {
            place: a.midpoint(b),
            normal: (b - a).normalize_or_zero(),
            stress,
            ends,
        }
    }

    fn favour(&self, soft: &Soft, rule: &Tearing) -> (Line, f32) {
        let mut line = Line {
            through: self.place,
            normal: self.normal,
        };
        let mut factor = 1.0;
        for &([a, b], share) in &rule.lines {
            let way = b - a;
            if !way.is_finite() || way.length_squared() < 1e-12 || !share.is_finite() {
                continue;
            }
            let t = (self.place + soft.origin - a).dot(way) / way.length_squared();
            let near = a + way * t.clamp(0.0, 1.0) - soft.origin;
            let range = soft.grain.max(1e-5);
            let distance = near.distance(self.place) / range;
            let along = way.normalize_or_zero();
            let normal = self.normal - along * self.normal.dot(along);
            if distance > 1.0 || normal.length_squared() < 0.04 {
                continue;
            }
            let part = share.clamp(0.0, 1.0);
            let strength = part + (1.0 - part) * distance * distance;
            if strength < factor {
                factor = strength;
                line = Line {
                    through: near,
                    normal: normal.normalize_or_zero(),
                };
            }
        }
        (line, factor)
    }
}

impl Soft {
    fn pulls(&self) -> Vec<Pull> {
        let pair = |ends: [u32; 2], scale| {
            let before = ends.map(|node| pick(&self.rest, node));
            let now = ends.map(|node| pick(&self.at, node));
            Pull::new(ends, before, now, self.firmness * scale)
        };
        if let Some(web) = &self.web {
            return web
                .ties
                .iter()
                .map(|tie| pair(tie.ends, self.thin))
                .collect();
        }
        if self.row.is_some() {
            let rest: Vec<_> = Row::middles(&self.rest).collect();
            let now: Vec<_> = Row::middles(&self.at).collect();
            return rest
                .windows(2)
                .zip(now.windows(2))
                .zip(0_u32..)
                .filter_map(|((r, p), i)| {
                    let ([a, b], [x, y]) = (r, p) else {
                        return None;
                    };
                    Some(Pull::new([i, i + 1], [*a, *b], [*x, *y], self.firmness))
                })
                .collect();
        }
        let mut pulls = Vec::new();
        for cell in &self.cells {
            for axis in [1, 2, 4] {
                for (i, &a) in cell.nodes.iter().enumerate().filter(|(i, _)| i & axis == 0) {
                    if let Some(&b) = cell.nodes.get(i | axis) {
                        pulls.push(pair([a, b], 1.0));
                    }
                }
            }
        }
        pulls
    }

    pub(super) fn try_open(&mut self, dt: f32) -> Option<Torn> {
        let mut opening = self.tearing.take()?;
        let result = opening.advance(self, dt);
        self.tearing = Some(opening);
        result
    }
}

struct Pulls<'a> {
    each: &'a [Pull],
    means: &'a [f32],
    beside: BTreeMap<u32, Vec<usize>>,
    reach: f32,
}

struct Place<'a> {
    at: usize,
    pull: &'a Pull,
    line: Line,
    factor: f32,
}

impl<'a> Pulls<'a> {
    fn new(each: &'a [Pull], means: &'a [f32], reach: f32) -> Self {
        let mut beside: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (at, pull) in each.iter().enumerate() {
            for end in pull.ends {
                beside.entry(end).or_default().push(at);
            }
        }
        Self {
            each,
            means,
            beside,
            reach,
        }
    }

    fn mean(&self, from: &[u32], (at, way): (Vec3, Vec3), near: bool) -> f32 {
        let mut seen = BTreeSet::new();
        let mut known: BTreeSet<u32> = from.iter().copied().collect();
        let mut left = from.to_vec();
        while let Some(node) = left.pop() {
            for &own in self.beside.get(&node).into_iter().flatten() {
                let Some(pull) = self.each.get(own) else {
                    continue;
                };
                if pull.place.distance(at) <= self.reach && seen.insert(own) {
                    left.extend(pull.ends.into_iter().filter(|end| known.insert(*end)));
                }
            }
        }
        let (mut sum, mut weight) = (0.0, 0.0);
        for own in seen {
            if let (Some(pull), Some(mean)) = (self.each.get(own), self.means.get(own)) {
                let off = pull.place.distance(at) / self.reach;
                let share = if near { 1.0 - off } else { 1.0 };
                let share = way.dot(pull.normal).abs() * share;
                sum += mean * share;
                weight += share;
            }
        }
        sum / f32::max(weight, 1e-6)
    }

    fn hardest(&self, soft: &Soft, rule: &Tearing) -> Vec<Place<'a>> {
        let each = self.each.iter().zip(self.means).enumerate();
        let each = each.filter(|(_, (_, mean))| **mean > 0.0);
        let each = each.filter_map(|(at, (pull, mean))| {
            let (line, factor) = pull.favour(soft, rule);
            let ratio = mean / factor.max(1e-6);
            let place = Place {
                at,
                pull,
                line,
                factor,
            };
            (ratio >= rule.strength).then_some((ratio, place))
        });
        let mut each: Vec<_> = each.collect();
        each.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        each.into_iter().map(|(_, place)| place).collect()
    }

    fn tears(&self, place: &Place, rule: &Tearing) -> Option<f32> {
        let pull = place.pull;
        let stress = self.mean(&pull.ends, (pull.place, pull.normal), true);
        (stress >= rule.strength * place.factor).then_some(stress)
    }
}

struct Run<'a> {
    cut: Cut<'a>,
    tip: Vec3,
    front: Vec<(u32, f32)>,
    ends: Vec<Vec3>,
    pull: f32,
}

impl Opening {
    fn advance(&mut self, soft: &Soft, dt: f32) -> Option<Torn> {
        let rule = self.rule.clone()?;
        let count = soft.row.as_ref().map_or_else(
            || soft.faces().len() + soft.cells.len(),
            |row| row.turns.len(),
        );
        if count < 2 * self.minimum {
            return None;
        }
        let pulls = soft.pulls();
        self.means.resize(pulls.len(), 0.0);
        let share = dt / (WINDOW + dt);
        for (mean, pull) in self.means.iter_mut().zip(&pulls) {
            *mean += (pull.stress - *mean) * share;
        }
        let shares = rule.lines.iter().map(|(_, share)| share.clamp(0.0, 1.0));
        let weakest = shares.fold(1.0, f32::min) * rule.strength;
        let most = self.means.iter().copied().fold(0.0, f32::max);
        if most <= 0.0 || most < weakest * ONWARD {
            return None;
        }
        let means = std::mem::take(&mut self.means);
        let pulls = Pulls::new(&pulls, &means, REACH.max(soft.grain * 1.2));
        let torn = if soft.row.is_some() {
            self.snap(soft, &rule, (&pulls, count))
        } else {
            self.tear(soft, &rule, (&pulls, dt))
        };
        self.means = means;
        torn
    }

    fn snap(&self, soft: &Soft, rule: &Tearing, (pulls, count): (&Pulls, usize)) -> Option<Torn> {
        let each = pulls.hardest(soft, rule).into_iter();
        let mut each = each.filter_map(|place| {
            let at = place.at + 1;
            let sound = at.min(count - at) >= self.minimum;
            let stress = sound.then(|| pulls.tears(&place, rule))??;
            Some((at, place.pull.place, stress))
        });
        let (at, place, pull) = each.next()?;
        let parts = soft.separate_row(at)?;
        let parts = parts.into_iter().map(|part| (part, Vec::new())).collect();
        let tip = soft.at(&soft.bound(place));
        Some((tip, pull, self.hand_on(parts)))
    }

    fn tear(&mut self, soft: &Soft, rule: &Tearing, (pulls, dt): (&Pulls, f32)) -> Option<Torn> {
        let net = Net::of(soft);
        self.forget_closed(&net);
        let run = self.goes_on(rule, (&net, pulls), soft);
        let run = run.or_else(|| self.begins(rule, (&net, pulls), soft));
        let Some(run) = run else {
            self.travel = 0.0;
            return None;
        };
        let line = run.cut.line;
        let goes_on = self.tip.is_some_and(|(last, _)| last == line);
        let before = if goes_on { self.travel } else { 0.0 };
        self.travel = before + dt * rule.speed;
        let opened = run.cut.run(&run.front, run.tip, &mut self.travel);
        self.tip = Some((line, run.tip));
        let last = *opened.last()?;
        let opened: BTreeSet<u32> = opened.into_iter().collect();
        self.tip = Some((line, pick(&soft.rest, last)));
        let new = opened.iter().map(|node| pick(&soft.rest, *node));
        let mut ends = run.ends;
        ends.extend(new);
        ends.retain(|end| {
            let mut left = run.cut.front(*end).into_iter();
            let own = net.at(*end);
            let mut own = own.iter().filter(|node| opened.contains(node));
            left.any(|node| !opened.contains(&node))
                || own.any(|node| run.cut.goes_on(*node, &opened))
        });
        self.slits.retain(|slit| slit.line != line);
        if !ends.is_empty() {
            self.slits.push(Slit { line, ends });
        }
        for node in &opened {
            let at = pick(&soft.rest, *node);
            if !self.lips.contains(&at) {
                self.lips.push(at);
            }
        }
        let parts = run.cut.open(soft, &opened, &self.weights);
        let tip = pick(&soft.at, last);
        Some((tip, run.pull, self.hand_on(parts)))
    }

    fn forget_closed(&mut self, net: &Net) {
        for slit in &mut self.slits {
            let cut = Cut {
                net,
                line: slit.line,
            };
            slit.ends.retain(|end| !cut.front(*end).is_empty());
        }
        self.slits.retain(|slit| !slit.ends.is_empty());
    }

    fn goes_on<'a>(
        &self,
        rule: &Tearing,
        (net, pulls): (&'a Net<'a>, &Pulls),
        soft: &Soft,
    ) -> Option<Run<'a>> {
        let mut found = Vec::new();
        for slit in &self.slits {
            for &end in &slit.ends {
                let (at, normal) = (end, slit.line.normal);
                let stress = pulls.mean(&net.at(at), (at, normal), false);
                let sample = Pull {
                    ends: [0; 2],
                    place: at,
                    normal,
                    stress,
                };
                let holds = rule.strength * ONWARD * sample.favour(soft, rule).1;
                if stress >= holds && stress > 0.0 {
                    found.push((stress / holds.max(f32::MIN_POSITIVE), stress, slit, end));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        found.into_iter().find_map(|(_, pull, slit, tip)| {
            let cut = Cut {
                net,
                line: slit.line,
            };
            let front = cut.front(tip);
            let every = slit.ends.iter().flat_map(|end| cut.front(*end));
            let way = |node: u32| pick(&soft.rest, node).distance(tip);
            cut.leaves(&cut.whole(every), self.minimum).then(|| Run {
                front: front.iter().map(|node| (*node, way(*node))).collect(),
                ends: slit.ends.clone(),
                cut,
                tip,
                pull,
            })
        })
    }

    fn begins<'a>(
        &self,
        rule: &Tearing,
        (net, pulls): (&'a Net<'a>, &Pulls),
        soft: &Soft,
    ) -> Option<Run<'a>> {
        let reach = pulls.reach.max(soft.grain * 2.0);
        pulls.hardest(soft, rule).into_iter().find_map(|place| {
            let stress = pulls.tears(&place, rule)?;
            [BESIDE, -BESIDE].into_iter().find_map(|beside| {
                let mut line = place.line;
                line.through += line.normal * (soft.grain * beside);
                let cut = Cut { net, line };
                let first = cut.start(&place.pull.ends, place.pull.place, reach)?;
                let leaves = cut.leaves(&cut.whole([first]), self.minimum);
                leaves.then(|| Run {
                    tip: pick(&soft.rest, first),
                    front: vec![(first, 0.0)],
                    ends: Vec::new(),
                    cut,
                    pull: stress,
                })
            })
        })
    }

    fn hand_on(&self, parts: Vec<(Soft, Vec<f32>)>) -> Vec<Soft> {
        let whole = parts.len() == 1;
        let each = parts.into_iter().map(|(mut part, weights)| {
            let mut slits = self.slits.clone();
            for slit in &mut slits {
                slit.ends.retain(|end| part.rest.contains(end));
            }
            slits.retain(|slit| !slit.ends.is_empty());
            let own = |all: &[Vec3]| {
                let all = all.iter().copied();
                all.filter(|at| part.rest.contains(at)).collect()
            };
            let (lips, lying) = (own(&self.lips), own(&self.lying));
            part.tearing = Some(Box::new(Self {
                rule: self.rule.clone(),
                minimum: self.minimum,
                slits,
                tip: self.tip.filter(|_| whole),
                travel: if whole { self.travel } else { 0.0 },
                means: Vec::new(),
                lips,
                lying,
                kin: self.kin,
                weights,
            }));
            part
        });
        each.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{sheet, stem};
    use super::*;
    use crate::{Shape, World};

    fn samples() -> [Soft; 3] {
        let half = Vec3::new(0.1, 0.05, 0.05);
        let block = Soft::stuffed([Shape::Block { half }], 0.05);
        let stem = stem(&[[0.0, 0.02, 0.015], [0.2, 0.02, 0.015]], 7);
        [sheet(0.2, 0.1, 0.05), block, stem]
    }

    #[test]
    fn prop_each_piece_keeps_its_share_and_the_first_name_stays() {
        for rate in [24u16, 60, 144] {
            for (kind, mut soft) in samples().into_iter().enumerate() {
                let centre = soft.middle + soft.origin;
                let ends = [centre - Vec3::Z * 0.1, centre + Vec3::Z * 0.1];
                let mass = soft.mass();
                soft.set_tearing(Some(Tearing::new(0.1).along(ends, 0.2)));
                let mut world = World::default();
                let id = world.add_soft(soft);
                for _ in 0..rate {
                    let own = world.own_soft(id).unwrap();
                    for (p, rest) in own.at.iter_mut().zip(&own.rest) {
                        *p = *rest * Vec3::new(1.3, 1.0, 1.0);
                    }
                    world.open_tears(1.0 / f32::from(rate));
                    if world.softs().count() == 2 {
                        break;
                    }
                }
                let parts = world.softs().map(|(_, part)| part).collect::<Vec<_>>();
                assert_eq!(parts.len(), 2, "kind {kind}, {rate} Hz");
                assert!((parts.iter().map(|p| p.mass()).sum::<f32>() - mass).abs() < mass * 1e-5);
                let event = world.tears().last().unwrap();
                assert_eq!(event.pieces.first(), Some(&id));
                let mut skins = parts.iter().flat_map(|part| part.skin());
                assert!(skins.all(|(p, n)| p.is_finite() && n.is_finite()));
                for part in parts {
                    let rip = part.tearing.as_ref().unwrap();
                    if let Some(row) = part.row() {
                        assert!(row.turns.len() >= rip.minimum.max(2));
                    } else {
                        assert!(part.faces().len() + part.cells.len() >= rip.minimum);
                    }
                }
            }
        }
    }
}
