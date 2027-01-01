mod drive;
mod lips;
mod path;
mod pieces;
use super::panel::Mesh;
use super::{Against, Bound, SoftId, Thing};
use super::{Cell, Cloth, Give, Laden, Press, Soft, Web, pick};
use crate::World;
use crate::world::{index, number};
use glam::Vec3;
use path::{Cut, Net};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Line {
    through: Vec3,
    normal: Vec3,
}

impl Line {
    fn far(&self, place: Vec3) -> bool {
        self.normal.dot(place - self.through) > 0.0
    }
}

fn area(soft: &Soft, face: [u32; 3]) -> f32 {
    let [a, b, c] = face.map(|node| pick(&soft.rest, node));
    (b - a).cross(c - a).length() * 0.5
}

fn least(original: usize, cap: usize) -> usize {
    original.div_ceil(4).min(cap).max(1)
}

#[derive(Default)]
struct Corners {
    keys: BTreeMap<(u32, bool), u32>,
    source: Vec<u32>,
    weights: Vec<f32>,
}

impl Corners {
    fn corner(&mut self, node: u32, other: bool, weight: f32) -> u32 {
        let next = number(self.source.len());
        let own = *self.keys.entry((node, other)).or_insert(next);
        if own == next {
            self.source.push(node);
            self.weights.push(0.0);
        }
        if let Some(sum) = self.weights.get_mut(index(own)) {
            *sum += weight;
        }
        own
    }

    fn copy(&self, all: &[Vec3]) -> Vec<Vec3> {
        self.source.iter().map(|&n| pick(all, n)).collect()
    }

    fn piece(&self, soft: &Soft, total: &[f32]) -> Soft {
        let mut part = soft.clone();
        part.rest = self.copy(&soft.rest);
        part.at = self.copy(&soft.at);
        part.speeds = self.copy(&soft.speeds);
        if let Some(led) = &mut part.led {
            led.from = self.copy(&led.from);
            led.to = self.copy(&led.to);
            led.speeds = self.copy(&led.speeds);
        }
        part.masses = self
            .source
            .iter()
            .zip(&self.weights)
            .map(|(&node, w)| {
                let weight = total.get(index(node)).copied().unwrap_or_default();
                soft.masses.get(index(node)).copied().unwrap_or_default()
                    * (w / weight.max(f32::MIN_POSITIVE))
            })
            .collect();
        part.whole = part.masses.iter().sum();
        part.middle = part
            .rest
            .iter()
            .zip(&part.masses)
            .map(|(at, w)| *at * *w)
            .sum::<Vec3>()
            / part.whole;
        part.wide = part
            .rest
            .iter()
            .map(|p| p.distance(part.middle))
            .fold(0.0, f32::max);
        part.air = None;
        part.lies = None;
        part.give = Give::default();
        part.laden = Laden::default();
        part.borne = Vec3::ZERO;
        part.put = true;
        part.wake();
        part
    }
}

impl Corners {
    fn rebuild_web(&self, soft: &Soft, part: &mut Soft, faces: Vec<[u32; 3]>, turned: Vec<bool>) {
        if let Some(old) = &soft.web {
            let bend = old
                .folds
                .first()
                .zip(old.faces.first())
                .map_or(0.0, |(fold, &face)| fold.firm * area(soft, face).max(1e-12));
            let cloth = Cloth {
                thick: soft.thin,
                bend,
                ..Cloth::default()
            };
            let mesh = Mesh {
                nodes: part.rest.clone(),
                faces,
                turned,
            };
            let mut web = Web::new(&mesh, &cloth);
            web.held = self.source.iter().map(|&n| old.holds(n)).collect();
            part.web = Some(web);
        }
    }
}

#[derive(Default)]
struct Group {
    corners: Corners,
    faces: Vec<[u32; 3]>,
    turned: Vec<bool>,
    cells: Vec<Cell>,
    weights: Vec<f32>,
    from: Vec<usize>,
}

impl Cut<'_> {
    fn open(&self, soft: &Soft, opened: &BTreeSet<u32>, weights: &[f32]) -> Vec<(Soft, Vec<f32>)> {
        let (of, count) = self.groups(opened);
        let mut groups: Vec<Group> = (0..count).map(|_| Group::default()).collect();
        let mut total = vec![0.0; soft.rest.len()];
        let mut of = of.into_iter().enumerate();
        let mut corner = |corners: &mut Corners, node: u32, far: bool, weight: f32| {
            if let Some(sum) = total.get_mut(index(node)) {
                *sum += weight;
            }
            corners.corner(node, far && opened.contains(&node), weight)
        };
        if let Some(web) = &soft.web {
            let turned = web.turned.iter().copied().chain(std::iter::repeat(false));
            for ((&face, turned), (at, own)) in web.faces.iter().zip(turned).zip(&mut of) {
                let Some(group) = groups.get_mut(own) else {
                    continue;
                };
                let (far, weight) = (self.far(at), area(soft, face));
                let face = face.map(|node| corner(&mut group.corners, node, far, weight));
                group.faces.push(face);
                group.turned.push(turned);
            }
        }
        let weights = weights.iter().copied().map(Some);
        let weights = weights.chain(std::iter::repeat(None));
        for ((cell, weight), (at, own)) in soft.cells.iter().zip(weights).zip(&mut of) {
            let Some(group) = groups.get_mut(own) else {
                continue;
            };
            let (far, weight) = (self.far(at), weight.unwrap_or(cell.full));
            let mut next = cell.clone();
            next.nodes = cell
                .nodes
                .map(|node| corner(&mut group.corners, node, far, weight));
            group.cells.push(next);
            group.weights.push(weight);
            group.from.push(at);
        }
        let parts = groups.into_iter().map(|mut group| {
            let mut part = group.corners.piece(soft, &total);
            let faces = std::mem::take(&mut group.faces);
            let turned = std::mem::take(&mut group.turned);
            group.corners.rebuild_web(soft, &mut part, faces, turned);
            part.cells = std::mem::take(&mut group.cells);
            if !part.cells.is_empty() {
                part.rebuild_skin(soft, (self, &group.from), opened);
                if count > 1 {
                    part.rebuild_cells(&group.weights);
                }
            }
            (part, group.weights)
        });
        let mut parts: Vec<_> = parts.collect();
        parts.sort_by(|(a, _), (b, _)| b.whole.total_cmp(&a.whole));
        parts
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
/// Strength in newtons per metre of cloth or per square metre of a solid or stem.
pub struct Tearing {
    pub strength: f32,
    pub speed: f32,
    /// Endpoints in the original object's space and the share of strength there.
    pub lines: Vec<([Vec3; 2], f32)>,
}

impl Tearing {
    #[must_use]
    pub const fn new(strength: f32) -> Self {
        Self {
            strength,
            speed: 2.0,
            lines: Vec::new(),
        }
    }
    #[must_use]
    pub fn along(mut self, ends: [Vec3; 2], share: f32) -> Self {
        self.lines.push((ends, share));
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Slit {
    line: Line,
    ends: Vec<Vec3>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Opening {
    rule: Option<Tearing>,
    minimum: usize,
    slits: Vec<Slit>,
    tip: Option<(Line, Vec3)>,
    travel: f32,
    means: Vec<f32>,
    lips: Vec<Vec3>,
    lying: Vec<Vec3>,
    kin: Option<u32>,
    weights: Vec<f32>,
}

impl Soft {
    /// Switches tearing on or off. A pause leaves the slit and its original size floor in place.
    pub fn set_tearing(&mut self, rule: Option<Tearing>) {
        let rule = rule.filter(|r| {
            r.strength.is_finite() && r.strength > 0.0 && r.speed.is_finite() && r.speed > 0.0
        });
        if let Some(current) = &mut self.tearing {
            current.rule = rule;
            current.means.clear();
        } else if rule.is_some() {
            let minimum = if let Some(row) = &self.row {
                least(row.turns.len(), 8).max(2)
            } else if self.web.is_some() {
                least(self.faces().len(), 12)
            } else {
                least(self.cells.len(), 8)
            };
            self.tearing = Some(Box::new(Opening {
                rule,
                minimum,
                slits: Vec::new(),
                tip: None,
                travel: 0.0,
                means: Vec::new(),
                lips: Vec::new(),
                lying: Vec::new(),
                kin: None,
                weights: self.cell_weights(),
            }));
        }
    }

    #[must_use]
    pub fn tearable(mut self, rule: Tearing) -> Self {
        self.set_tearing(Some(rule));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
/// A change of surface in the last step. The heaviest piece keeps its name.
pub struct Tear {
    pub original: SoftId,
    pub pieces: Vec<SoftId>,
    pub tip: Vec3,
    pub pull: f32,
}

impl Tear {
    /// Choose a piece by a fibre root or triangle centre, in the original, unposed coordinates.
    #[must_use]
    pub fn piece_at(&self, world: &World, at: Vec3) -> Option<SoftId> {
        self.pieces
            .iter()
            .copied()
            .filter_map(|id| Some((id, world.soft(id)?.distance_to(at))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    #[must_use]
    pub fn bind(&self, world: &World, at: Vec3) -> Option<(SoftId, Bound)> {
        let id = self.piece_at(world, at)?;
        Some((id, world.soft(id)?.bind(at)))
    }

    fn take_press(&self, press: &mut Press, world: &World, old: &Soft) {
        let own = || {
            let at = old.under(press.at).blend(&old.rest);
            self.piece_at(world, old.origin + at)
        };
        let original = Thing::Soft(self.original);
        if press.soft == self.original {
            press.soft = own().unwrap_or(press.soft);
        } else if press.other == Some(original) {
            press.other = own().map(Thing::Soft).or(press.other);
        }
    }
}

impl World {
    #[must_use]
    pub fn tears(&self) -> &[Tear] {
        &self.softs.tears
    }

    pub(crate) fn open_tears(&mut self, dt: f32) {
        let mut changes = Vec::new();
        for (slot, entry) in self.softs.each.iter_mut().enumerate() {
            let Some(soft) = entry.as_mut() else { continue };
            if soft.tearing.is_none() || soft.asleep() {
                continue;
            }
            if let Some(change) = soft.try_open(dt) {
                changes.push((slot, change));
            }
        }
        for (slot, (tip, pull, parts)) in changes {
            let Some(id) = self.softs.name(slot) else {
                continue;
            };
            let mut parts = parts.into_iter();
            let Some(large) = parts.next() else { continue };
            self.rouse_thing(id.into());
            self.rouse_beside(id.into());
            self.softs
                .touching
                .retain(|d| d.soft != id.slot && d.other != Against::Soft(id.slot));
            self.softs
                .pressed
                .retain(|(s, o)| *s != id.slot && *o != Some(id.into()));
            let Some(own) = self.own_soft(id) else {
                continue;
            };
            let old = std::mem::replace(own, large);
            self.number(&std::collections::BTreeSet::from([Thing::Soft(id)]));
            let mut pieces = vec![id];
            pieces.extend(parts.map(|part| self.add_soft(part)));
            let event = Tear {
                original: id,
                pieces,
                tip,
                pull,
            };
            let mut seams = std::mem::take(&mut self.softs.seams);
            for seam in seams.iter_mut().flatten() {
                seam.rebind(&event, self, old.origin, &old.rest);
            }
            self.softs.seams = seams;
            let mut presses = std::mem::take(&mut self.softs.presses);
            for press in &mut presses {
                event.take_press(press, self, &old);
            }
            self.softs.presses = presses;
            self.softs.tears.push(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn sheet(wide: f32, long: f32, grain: f32) -> Soft {
        let corners = [(0.0, 0.0), (wide, 0.0), (wide, long), (0.0, long)];
        let of = Cloth {
            grain,
            ..Cloth::default()
        };
        Soft::cloth([corners.map(|(x, z)| Vec3::new(x, 0.0, z))], of)
    }

    pub(super) fn stem(slices: &[[f32; 3]], links: u8) -> Soft {
        let slices = slices.iter().map(|[at, wide, thick]| crate::Slice {
            at: Vec3::X * *at,
            wide: *wide,
            thick: *thick,
        });
        Soft::bendy(slices, Vec3::Z, 500.0, links)
    }

    fn cut(soft: &Soft, line: Line, from: Vec3, least: usize) -> Option<(BTreeSet<u32>, Parts)> {
        let net = Net::of(soft);
        let cut = Cut { net: &net, line };
        let all: Vec<u32> = (0..number(soft.rest.len())).collect();
        let whole = cut.whole([cut.start(&all, from, f32::MAX)?]);
        let weights = soft.cell_weights();
        cut.leaves(&whole, least)
            .then(|| (whole.clone(), cut.open(soft, &whole, &weights)))
    }
    type Parts = Vec<(Soft, Vec<f32>)>;

    fn quarters(halves: &Parts, min: usize, line: impl Fn(f32) -> Line) {
        for (half, _) in halves {
            let mut quarter = [0.05, 0.15].into_iter();
            let quarter = quarter.find_map(|z| cut(half, line(z), line(z).through, min));
            let (_, parts) = quarter.unwrap();
            for (piece, _) in parts {
                assert_eq!(piece.faces().len(), min);
                assert!(cut(&piece, line(0.025), Vec3::ZERO, min).is_none());
            }
        }
    }

    #[test]
    fn prop_pinned_sheet_keeps_every_triangle_pin_and_gram() {
        for (grain, count, min) in [(0.05, 16, 4), (0.025, 64, 12)] {
            let mut sheet = sheet(0.1, 0.2, grain).held(Vec3::ZERO);
            sheet.hold(Vec3::new(0.1, 0.0, 0.2));
            sheet.throw(Vec3::X, Vec3::ZERO);
            let line = |at| Line {
                through: Vec3::Z * at - sheet.origin,
                normal: Vec3::Z,
            };
            let original = sheet.faces().len();
            assert_eq!((original, least(original, 12)), (count, min));
            assert!(cut(&sheet, line(0.005), Vec3::ZERO, min).is_none());
            let (whole, halves) = cut(&sheet, line(0.1), line(0.1).through, min).unwrap();
            if count == 16 {
                quarters(&halves, min, line);
            }
            let net = Net::of(&sheet);
            let own = Cut {
                net: &net,
                line: line(0.1),
            };
            for size in 1..=whole.len() {
                let some = whole.iter().copied().take(size).collect();
                let parts = own.open(&sheet, &some, &[]);
                let parts: Vec<_> = parts.into_iter().map(|(part, _)| part).collect();
                assert_eq!(parts.len(), if size == whole.len() { 2 } else { 1 });
                let faces = parts.iter().map(|part| part.faces().len());
                assert_eq!(faces.sum::<usize>(), original);
                let mass = parts.iter().map(Soft::mass).sum::<f32>();
                assert!((mass - sheet.mass()).abs() < 1e-6);
                let held = parts.iter().filter_map(Soft::web).flat_map(|web| &web.held);
                assert_eq!(held.filter(|held| **held).count(), 2);
                for part in &parts {
                    assert!(part.faces().len() >= min);
                    assert!(part.speeds.iter().all(|speed| *speed == Vec3::X));
                }
            }
        }
    }

    #[test]
    fn prop_each_cube_takes_along_what_it_weighs() {
        for densities in [[100.0, 900.0], [900.0, 100.0], [300.0, 300.0]] {
            for grain in [0.1, 0.05, 0.025] {
                let half = Vec3::splat(0.05);
                let cubes = [-0.05_f32, 0.05].into_iter().zip(densities);
                let cubes = cubes.map(|(x, density)| crate::Part {
                    at: Vec3::X * x,
                    density,
                    ..crate::Shape::Block { half }.into()
                });
                let soft = Soft::stuffed(cubes, grain);
                let line = Line {
                    through: -soft.origin,
                    normal: Vec3::X,
                };
                let (_, parts) = cut(&soft, line, line.through, 1).unwrap();
                let [(one, ones), (other, others)] = <[_; 2]>::try_from(parts).unwrap();
                let heavy = densities[0].max(densities[1]) * 0.001;
                let light = densities[0].min(densities[1]) * 0.001;
                assert!((one.mass() - heavy).abs() < heavy * 1e-3, "{}", one.mass());
                assert!((other.mass() - light).abs() < light * 1e-3);
                for (part, weights) in [(&one, &ones), (&other, &others)] {
                    assert!((weights.iter().sum::<f32>() - part.mass()).abs() < 1e-5);
                    let again = part.cell_weights();
                    let off = again.iter().zip(weights).map(|(a, b)| (a - b).abs());
                    assert!(
                        off.fold(0.0, f32::max) < 1e-5,
                        "the form tells another weight"
                    );
                }
            }
        }
    }
}
