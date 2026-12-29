use crate::shape::{finite_or, held_in};
use crate::world::{index, number};
use glam::Vec3;
use std::collections::BTreeMap;

/// The most places a cloth is followed by, unless its panels alone have more corners.
pub const MOST: usize = 4096;
const COARSER: f32 = 1.05;
const SAME: f32 = 1e-4;
const LEAST: f32 = 1e-10;
const ROUNDING: f32 = 2.0 * f32::EPSILON;
const TURNED: f32 = 4.0 * f32::EPSILON;
const SLIGHT: f32 = 1e-5;
const FINEST: f32 = 0.002;
const WIDEST: f32 = 1000.0;
const CUTS: u16 = 4096;
const BLUNT: f32 = 0.05;
const CANCELS: f32 = 1e-3;

/// A flat or bent piece of cloth between three or four corners, in order round it. One of four may have a corner bent inward, at any angle, but its sides may not cross: one whose sides do is left out, as is one that has no area. Panels that share two corners are one cloth there; corners are shared if each of their three numbers is the same but for rounding, so close layers stay apart wherever they are made. Rounding grows with a number: from 400 metres out it is a tenth of a millimetre, so make what is finer nearer the middle and put it there after.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Panel {
    Three([Vec3; 3]),
    Four([Vec3; 4]),
}

impl From<[Vec3; 3]> for Panel {
    fn from(corners: [Vec3; 3]) -> Self {
        Self::Three(corners)
    }
}

impl From<[Vec3; 4]> for Panel {
    fn from(corners: [Vec3; 4]) -> Self {
        Self::Four(corners)
    }
}

struct Crossed;

impl Panel {
    fn corners(&self) -> &[Vec3] {
        match self {
            Self::Three(corners) => corners,
            Self::Four(corners) => corners,
        }
    }

    fn area(&self) -> f32 {
        match self {
            Self::Three([a, b, c]) => (*b - *a).cross(*c - *a).length() * 0.5,
            Self::Four([a, b, c, d]) => {
                let each = [[a, b, c], [a, c, d]];
                let each = each.map(|[a, b, c]| (*b - *a).cross(*c - *a).length() * 0.5);
                each[0] + each[1]
            }
        }
    }

    fn hollow(&self) -> Result<Option<[Vec3; 4]>, Crossed> {
        let Self::Four([a, b, c, d]) = *self else {
            return Ok(None);
        };
        let out = (c - a).cross(d - b);
        let turns = [[a, b, c, d], [b, c, d, a], [c, d, a, b], [d, a, b, c]];
        let sides = turns.map(|[at, next, _, last]| [next - at, last - at]);
        let most = sides.iter().map(|[on, back]| on.cross(*back).length());
        let bends = sides.map(|[on, back]| on.cross(back).dot(out));
        let inward = bends.iter().filter(|bend| **bend < 0.0).count();
        if inward > 1 || out.length() < most.fold(0.0, f32::max) * CANCELS {
            return Err(Crossed);
        }
        let blunt = |[on, back]: [Vec3; 2], bend: f32| {
            let most = on.length() * back.length() * out.length();
            bend < 0.0 || (bend < most * BLUNT && on.dot(back) < 0.0)
        };
        let each = turns.into_iter().zip(sides).zip(bends);
        let each = each.filter(|((_, sides), bend)| blunt(*sides, *bend));
        let first = each.min_by(|(_, a), (_, b)| a.total_cmp(b));
        Ok(first.map(|((turn, _), _)| turn))
    }

    fn cut(self) -> impl Iterator<Item = Self> {
        let each = match self.hollow() {
            Ok(None) => [Some(self), None],
            Ok(Some([a, b, c, d])) => [Some([a, b, c].into()), Some([a, c, d].into())],
            Err(Crossed) => [None; 2],
        };
        each.into_iter().flatten()
    }

    fn sound(&self) -> bool {
        let corners = self.corners();
        let inside = |at: &Vec3| at.is_finite() && held_in(*at) == *at;
        let next = corners.iter().cycle().skip(1);
        let mut sides = corners.iter().zip(next);
        corners.iter().all(inside)
            && sides.all(|(a, b)| a.distance(*b) > SAME)
            && self.area() > LEAST
    }
}

/// The places of a cloth at rest and the triangles between them.
#[derive(Debug, Default)]
pub struct Mesh {
    pub nodes: Vec<Vec3>,
    pub faces: Vec<[u32; 3]>,
    /// Which of those are wound the other way round than what they share a side with.
    pub turned: Vec<bool>,
}

struct Cut {
    corners: Vec<Vec3>,
    panels: Vec<Vec<u32>>,
    sides: BTreeMap<[u32; 2], u32>,
    longest: Vec<f32>,
    turned: Vec<bool>,
}

fn side(a: u32, b: u32) -> [u32; 2] {
    [a.min(b), a.max(b)]
}

impl Cut {
    fn new(panels: &[Panel]) -> Self {
        let each = || panels.iter().flat_map(Panel::corners);
        let low = each().copied().fold(Vec3::INFINITY, Vec3::min);
        let high = each().copied().fold(Vec3::NEG_INFINITY, Vec3::max);
        let turned = ((high - low).max_element() * TURNED).min(SLIGHT);
        let mut cut = Self {
            corners: Vec::new(),
            panels: Vec::new(),
            sides: BTreeMap::new(),
            longest: Vec::new(),
            turned: Vec::new(),
        };
        for panel in panels {
            let own = panel
                .corners()
                .iter()
                .map(|at| cut.corner(*at, turned))
                .collect();
            cut.panels.push(own);
        }
        cut.pair();
        cut.wind();
        cut
    }

    fn wind(&mut self) {
        let round = |panel: &Vec<u32>| {
            let next = panel.iter().cycle().skip(1);
            let each = panel.iter().zip(next);
            each.map(|(a, b)| (side(*a, *b), a < b)).collect::<Vec<_>>()
        };
        let sides: Vec<Vec<([u32; 2], bool)>> = self.panels.iter().map(round).collect();
        let mut beside: BTreeMap<[u32; 2], Vec<(usize, bool)>> = BTreeMap::new();
        for (panel, sides) in sides.iter().enumerate() {
            for (side, up) in sides {
                beside.entry(*side).or_default().push((panel, *up));
            }
        }
        let mut turned: Vec<Option<bool>> = vec![None; sides.len()];
        for first in 0..sides.len() {
            let mut row = vec![(first, false)];
            while let Some((panel, turns)) = row.pop() {
                let Some(own) = turned.get_mut(panel).filter(|own| own.is_none()) else {
                    continue;
                };
                *own = Some(turns);
                for (side, up) in sides.get(panel).into_iter().flatten() {
                    let next = beside.get(side).into_iter().flatten();
                    row.extend(next.map(|(next, other)| (*next, turns ^ (up == other))));
                }
            }
        }
        let turned = turned.into_iter();
        self.turned = turned.map(|own| own.unwrap_or(false)).collect();
    }

    fn corner(&mut self, at: Vec3, turned: f32) -> u32 {
        let same = |own: &Vec3| {
            let rounded = own.abs().max(at.abs()) * ROUNDING + turned;
            (*own - at).abs().cmple(rounded).all() && own.distance(at) <= SAME
        };
        let known = self.corners.iter().position(same);
        number(known.unwrap_or_else(|| {
            self.corners.push(at);
            self.corners.len() - 1
        }))
    }

    fn place(&self, corner: u32) -> Vec3 {
        self.corners.get(index(corner)).copied().unwrap_or_default()
    }

    fn pair(&mut self) {
        let mut groups: Vec<Vec<[u32; 2]>> = Vec::new();
        for panel in &self.panels {
            match panel.as_slice() {
                [a, b, c] => groups.push(vec![side(*a, *b), side(*b, *c), side(*c, *a)]),
                [a, b, c, d] => {
                    groups.push(vec![side(*a, *b), side(*c, *d)]);
                    groups.push(vec![side(*b, *c), side(*d, *a)]);
                }
                _ => {}
            }
        }
        for group in &groups {
            for own in group {
                let next = number(self.sides.len());
                self.sides.entry(*own).or_insert(next);
            }
        }
        loop {
            let mut changed = false;
            for group in &groups {
                let each = group.iter().filter_map(|own| self.sides.get(own));
                let least = each.copied().min().unwrap_or(0);
                for own in group {
                    if let Some(known) = self.sides.get_mut(own).filter(|known| **known != least) {
                        *known = least;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        self.longest = vec![0.0; self.sides.len()];
        for ([a, b], group) in &self.sides {
            let long = self.place(*a).distance(self.place(*b));
            if let Some(own) = self.longest.get_mut(index(*group)) {
                *own = own.max(long);
            }
        }
    }

    fn count(&self, (a, b): (u32, u32), grain: f32) -> u16 {
        let group = self.sides.get(&side(a, b)).copied().unwrap_or(0);
        let long = self.longest.get(index(group)).copied().unwrap_or(0.0);
        let enough = (1..CUTS).find(|count| f32::from(*count) * grain >= long * 0.999);
        enough.unwrap_or(CUTS)
    }

    fn many(&self, grain: f32) -> u32 {
        let inner = |side: (u32, u32)| u32::from(self.count(side, grain)) - 1;
        let sides = self.sides.keys().map(|[a, b]| inner((*a, *b)));
        let within = self.panels.iter().map(|panel| match panel.as_slice() {
            [a, b, c, _] => inner((*a, *b)) * inner((*b, *c)),
            [a, b, ..] => {
                let inner = inner((*a, *b));
                inner * inner.saturating_sub(1) / 2
            }
            _ => 0,
        });
        let each = sides.chain(within);
        each.fold(number(self.corners.len()), u32::saturating_add)
    }

    fn mesh(&self, grain: f32) -> Mesh {
        let mut laid = Laid {
            cut: self,
            mesh: Mesh {
                nodes: self.corners.clone(),
                faces: Vec::new(),
                turned: Vec::new(),
            },
            seams: BTreeMap::new(),
        };
        for (panel, turned) in self.panels.iter().zip(&self.turned) {
            match panel.as_slice() {
                [a, b, c] => laid.three([*a, *b, *c], self.count((*a, *b), grain)),
                [a, b, c, d] => {
                    let counts = [(*a, *b), (*b, *c)].map(|side| self.count(side, grain));
                    laid.four([*a, *b, *c, *d], counts);
                }
                _ => {}
            }
            let Mesh {
                faces, turned: all, ..
            } = &mut laid.mesh;
            all.resize(faces.len(), *turned);
        }
        laid.mesh
    }
}

struct Laid<'a> {
    cut: &'a Cut,
    mesh: Mesh,
    seams: BTreeMap<([u32; 2], u16), u32>,
}

impl Laid<'_> {
    fn add(&mut self, at: Vec3) -> u32 {
        self.mesh.nodes.push(at);
        number(self.mesh.nodes.len() - 1)
    }

    fn on_side(&mut self, (a, b): (u32, u32), at: u16, count: u16) -> u32 {
        if at == 0 {
            return a;
        }
        if at >= count {
            return b;
        }
        let from_first = if a < b { at } else { count - at };
        let key = (side(a, b), from_first);
        if let Some(known) = self.seams.get(&key) {
            return *known;
        }
        let [low, high] = key.0.map(|corner| self.cut.place(corner));
        let share = f32::from(from_first) / f32::from(count);
        let node = self.add(low.lerp(high, share));
        self.seams.insert(key, node);
        node
    }

    fn three(&mut self, [a, b, c]: [u32; 3], count: u16) {
        let [at, along, across] = [a, b, c].map(|corner| self.cut.place(corner));
        let step = |by: u16| f32::from(by) / f32::from(count);
        let mut below: Vec<u32> = Vec::new();
        for up in 0..=count {
            let long = count - up;
            let row: Vec<u32> = (0..=long)
                .map(|on| {
                    if up == 0 {
                        self.on_side((a, b), on, count)
                    } else if on == 0 {
                        self.on_side((a, c), up, count)
                    } else if on == long {
                        self.on_side((b, c), up, count)
                    } else {
                        self.add(at + (along - at) * step(on) + (across - at) * step(up))
                    }
                })
                .collect();
            let pairs = below.iter().zip(below.iter().skip(1));
            let pairs = pairs.zip(&row).map(|((p, q), r)| [*p, *q, *r]);
            self.mesh.faces.extend(pairs);
            let turned = row.iter().zip(row.iter().skip(1));
            let turned = turned.zip(below.iter().skip(1));
            let turned = turned.map(|((p, q), r)| [*q, *p, *r]);
            self.mesh.faces.extend(turned);
            below = row;
        }
    }

    fn four(&mut self, [a, b, c, d]: [u32; 4], [wide, high]: [u16; 2]) {
        let places = [a, b, c, d].map(|corner| self.cut.place(corner));
        let mut below: Vec<u32> = Vec::new();
        for up in 0..=high {
            let rise = f32::from(up) / f32::from(high);
            let ends = [
                places[0].lerp(places[3], rise),
                places[1].lerp(places[2], rise),
            ];
            let row: Vec<u32> = (0..=wide)
                .map(|on| {
                    if up == 0 {
                        self.on_side((a, b), on, wide)
                    } else if up == high {
                        self.on_side((d, c), on, wide)
                    } else if on == 0 {
                        self.on_side((a, d), up, high)
                    } else if on == wide {
                        self.on_side((b, c), up, high)
                    } else {
                        self.add(ends[0].lerp(ends[1], f32::from(on) / f32::from(wide)))
                    }
                })
                .collect();
            let low = below.iter().zip(below.iter().skip(1));
            let top = row.iter().zip(row.iter().skip(1));
            for (on, ((p, q), (s, r))) in (up..).zip(low.zip(top)) {
                let faces = if on % 2 == 0 {
                    [[*p, *q, *r], [*p, *r, *s]]
                } else {
                    [[*p, *q, *s], [*q, *r, *s]]
                };
                self.mesh.faces.extend(faces);
            }
            below = row;
        }
    }
}

/// Cuts `panels` into triangles whose sides along a panel's own are at most `grain` long, or as much longer as it takes to need no more than `MOST` places. Panels meet place by place wherever they share a side.
pub fn mesh(panels: impl Iterator<Item = Panel>, grain: f32) -> (Mesh, Vec3) {
    let panels = panels.filter(Panel::sound).flat_map(Panel::cut);
    let mut panels: Vec<Panel> = panels.filter(Panel::sound).collect();
    if panels.is_empty() {
        let corners = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z, Vec3::Z];
        panels.push(Panel::Four(corners.map(|at| at * 0.1)));
    }
    let origin = panels.first().and_then(|panel| panel.corners().first());
    let origin = origin.copied().unwrap_or_default();
    let mut cut = Cut::new(&panels);
    let mut grain = finite_or(grain, 0.05).clamp(FINEST, WIDEST);
    let widest = cut.longest.iter().copied().fold(0.0, f32::max);
    while index(cut.many(grain)) > MOST && grain < widest {
        grain *= COARSER;
    }
    for corner in &mut cut.corners {
        *corner -= origin;
    }
    (cut.mesh(grain), origin)
}

#[cfg(test)]
mod tests {
    use super::{Cut, MOST, Panel, mesh};
    use glam::Vec3;
    use std::collections::BTreeMap;

    fn sides(faces: &[[u32; 3]]) -> BTreeMap<[u32; 2], usize> {
        let mut sides = BTreeMap::new();
        for [a, b, c] in faces {
            for [from, to] in [[a, b], [b, c], [c, a]] {
                *sides.entry([*from.min(to), *from.max(to)]).or_insert(0) += 1;
            }
        }
        sides
    }

    fn area(nodes: &[Vec3], faces: &[[u32; 3]]) -> f32 {
        let each = faces.iter().map(|face| {
            let [a, b, c] = face.map(|node| nodes[usize::try_from(node).unwrap()]);
            (b - a).cross(c - a).length() * 0.5
        });
        each.sum()
    }

    #[test]
    fn panels_that_share_a_side_are_one_cloth_there() {
        let top = Vec3::Y;
        let foot = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z];
        let next = foot.iter().cycle().skip(1);
        let tent = foot.iter().zip(next).map(|(a, b)| [*a, *b, top].into());
        let (tent, _) = mesh(tent, 0.2);
        let sides = sides(&tent.faces);
        let brims = sides.values().filter(|count| **count == 1).count();
        assert!(sides.values().all(|count| *count <= 2));
        assert_eq!(brims, 4 * 8, "only the foot is open");
        let (nodes, faces) = (tent.nodes.len(), tent.faces.len());
        assert_eq!(nodes + faces, sides.len() + 1, "a sheet without a hole");
        let whole = 4.0 * 3.0_f32.sqrt() * 0.5;
        assert!((area(&tent.nodes, &tent.faces) - whole).abs() < 1e-4);
    }

    #[test]
    fn a_ribbon_is_cut_by_its_two_lengths_and_faces_one_way() {
        let ribbon = [
            Vec3::ZERO,
            Vec3::X * 2.0,
            Vec3::new(2.0, 0.0, 0.1),
            Vec3::Z * 0.1,
        ];
        let (ribbon, _) = mesh([Panel::from(ribbon)].into_iter(), 0.05);
        assert_eq!(ribbon.nodes.len(), 41 * 3);
        for face in &ribbon.faces {
            let [a, b, c] = face.map(|node| ribbon.nodes[usize::try_from(node).unwrap()]);
            assert!((b - a).cross(c - a).y < 0.0);
        }
    }

    #[test]
    fn none_takes_more_places_than_the_most_and_all_are_counted() {
        let four = |wide: f32, long: f32| {
            let corners = [(0.0, 0.0), (wide, 0.0), (wide, long), (0.0, long)];
            Panel::from(corners.map(|(x, z)| Vec3::new(x, 0.0, z)))
        };
        let three = |side: f32| Panel::from([Vec3::ZERO, Vec3::X * side, Vec3::Y * side]);
        let foot = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z];
        let next = foot.iter().cycle().skip(1);
        let tent = foot.iter().zip(next).map(|(a, b)| [*a, *b, Vec3::Y].into());
        let row = (0..40_u8).map(|at| {
            let (x, y) = (f32::from(at) * 0.1, 0.02);
            let corners = [(x, 0.0), (x + 0.1, 0.0), (x + 0.1, y), (x, y)];
            Panel::from(corners.map(|(x, y)| Vec3::new(x, y, 0.0)))
        });
        let forms: [Vec<Panel>; 7] = [
            vec![four(1.0, 1.0)],
            vec![four(10.0, 0.002)],
            vec![four(1000.0, 0.01)],
            vec![three(1.0)],
            tent.collect(),
            row.collect(),
            vec![four(1.0, 1.0), three(3.0)],
        ];
        for (at, form) in forms.into_iter().enumerate() {
            for grain in [1.0 / 64.0, 1.0 / 63.0, 0.002, 0.005, 0.013, 0.1, 5.0] {
                let (made, _) = mesh(form.iter().copied(), grain);
                let count = made.nodes.len();
                assert!(count <= MOST, "form {at} at {grain}: {count}");
                assert!(Cut::new(&form).many(grain) >= u32::try_from(count).unwrap());
                let mut used: Vec<u32> = made.faces.iter().flatten().copied().collect();
                used.sort_unstable();
                used.dedup();
                assert_eq!(used.len(), count, "form {at} at {grain}: some lie loose");
            }
        }
        let (just, _) = mesh([four(1.0, 1.0)].into_iter(), 1.0 / 63.0);
        assert_eq!(
            just.nodes.len(),
            MOST,
            "one that just fits is left as it is"
        );
        let (finer, _) = mesh([four(10.0, 0.002)].into_iter(), 0.002);
        assert!(finer.nodes.len() > MOST / 2);
    }

    #[test]
    fn more_places_than_can_be_counted_are_still_too_many() {
        let squares = |count: u16, side: f32| {
            let each = (0..count).map(move |at| {
                let up = Vec3::Y * f32::from(at);
                let corners = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Z, Vec3::Z];
                Panel::from(corners.map(|on| on * side + up))
            });
            each.collect::<Vec<Panel>>()
        };
        for (count, side) in [(255, 8.198), (256, 8.198), (257, 8.198), (900, 900.0)] {
            let panels = squares(count, side);
            let many = Cut::new(&panels).many(0.002);
            assert!(many > 4_000_000_000, "{count} of {side} m: {many}");
            let (made, _) = mesh(panels.into_iter(), 0.002);
            let places = made.nodes.len();
            assert!(places <= MOST, "{count} of {side} m: {places}");
        }
    }

    #[test]
    fn one_too_fine_is_made_coarser_and_one_of_no_use_is_left_out() {
        let square = |size: f32| {
            let corners = [Vec3::ZERO, Vec3::X, Vec3::X + Vec3::Y, Vec3::Y];
            Panel::from(corners.map(|at| at * size))
        };
        let (fine, _) = mesh([square(1.0)].into_iter(), 0.001);
        assert!(fine.nodes.len() <= MOST && fine.nodes.len() > MOST / 2);
        let bad = [square(f32::NAN), square(0.0), Panel::from([Vec3::ONE; 3])];
        let (none, _) = mesh(bad.into_iter(), f32::NAN);
        assert!(none.faces.len() >= 2);
    }
}
