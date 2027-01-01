use super::{Line, Soft, index, pick};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

/// The triangles or cubes of a soft thing, and which of them each of its places holds together.
pub struct Net<'a> {
    rest: &'a [Vec3],
    parts: Vec<&'a [u32]>,
    middles: Vec<Vec3>,
    beside: Vec<Vec<usize>>,
}

impl<'a> Net<'a> {
    pub fn of(soft: &'a Soft) -> Self {
        let faces = soft.faces().iter().map(|face| (face.as_slice(), 1.0 / 3.0));
        let cells = soft.cells.iter().map(|cell| (cell.nodes.as_slice(), 0.125));
        let mut net = Self {
            rest: &soft.rest,
            parts: Vec::new(),
            middles: Vec::new(),
            beside: vec![Vec::new(); soft.rest.len()],
        };
        for (at, (nodes, share)) in faces.chain(cells).enumerate() {
            for &node in nodes {
                if let Some(own) = net.beside.get_mut(index(node)) {
                    own.push(at);
                }
            }
            let sum: Vec3 = nodes.iter().map(|&node| pick(&soft.rest, node)).sum();
            net.middles.push(sum * share);
            net.parts.push(nodes);
        }
        net
    }

    pub fn nodes(&self, part: usize) -> &'a [u32] {
        self.parts.get(part).copied().unwrap_or(&[])
    }

    pub fn middle(&self, part: usize) -> Vec3 {
        self.middles.get(part).copied().unwrap_or_default()
    }

    pub fn beside(&self, node: u32) -> &[usize] {
        self.beside.get(index(node)).map_or(&[], Vec::as_slice)
    }

    fn along(&self, part: usize, node: u32) -> impl Iterator<Item = u32> + 'a {
        let nodes = self.nodes(part);
        let own = nodes.iter().position(|other| *other == node).unwrap_or(0);
        let cube = nodes.len() > 3;
        let each = nodes.iter().enumerate();
        let each = each.filter(move |(at, _)| {
            let way = own ^ at;
            way != 0 && (!cube || way.is_power_of_two())
        });
        each.map(|(_, node)| *node)
    }

    fn around(&self, from: &[u32], at: Vec3, reach: f32) -> BTreeSet<u32> {
        let mut seen: BTreeSet<u32> = from.iter().copied().collect();
        let mut left = from.to_vec();
        while let Some(node) = left.pop() {
            for &part in self.beside(node) {
                for next in self.along(part, node) {
                    if pick(self.rest, next).distance(at) <= reach && seen.insert(next) {
                        left.push(next);
                    }
                }
            }
        }
        seen
    }

    /// The places that lay at one place before it was opened.
    pub fn at(&self, place: Vec3) -> Vec<u32> {
        let each = (0_u32..).zip(self.rest);
        let each = each.filter(|(_, own)| **own == place);
        each.map(|(node, _)| node).collect()
    }
}

/// A cut through a net along the sides of its triangles or cubes that are nearest to a plane.
pub struct Cut<'a> {
    pub net: &'a Net<'a>,
    pub line: Line,
}

impl Cut<'_> {
    pub fn far(&self, part: usize) -> bool {
        self.line.far(self.net.middle(part))
    }

    fn splits(&self, node: u32) -> bool {
        let beside = self.net.beside(node);
        let far = beside.iter().filter(|part| self.far(**part)).count();
        far > 0 && far < beside.len()
    }

    fn leads(&self, node: u32) -> BTreeSet<[u32; 2]> {
        let mut ends = [BTreeSet::new(), BTreeSet::new()];
        let [near, far] = &mut ends;
        for &part in self.net.beside(node) {
            let own = if self.far(part) {
                &mut *far
            } else {
                &mut *near
            };
            own.extend(self.net.along(part, node));
        }
        let at = |node: u32| pick(self.net.rest, node);
        let both = near
            .iter()
            .flat_map(|one| far.iter().map(|other| [*one, *other]));
        both.filter(|[one, other]| at(*one) == at(*other)).collect()
    }

    fn ahead(&self, node: u32) -> impl Iterator<Item = u32> {
        let leads = self.leads(node).into_iter();
        leads
            .filter(|[one, other]| one == other)
            .map(|[one, _]| one)
    }

    /// Where the cut may begin that is nearest to `at`, of what hangs together there with `from`.
    pub fn start(&self, from: &[u32], at: Vec3, reach: f32) -> Option<u32> {
        let near = self.net.around(from, at, reach).into_iter();
        let far = |node: &u32| pick(self.net.rest, *node).distance_squared(at);
        near.filter(|node| self.splits(*node))
            .min_by(|one, other| far(one).total_cmp(&far(other)))
    }

    /// The places that an open end at `end` leads on to.
    pub fn front(&self, end: Vec3) -> BTreeSet<u32> {
        let own = self.net.at(end);
        let beside = own.iter().flat_map(|node| {
            let parts = self.net.beside(*node).iter();
            parts.flat_map(|part| self.net.along(*part, *node))
        });
        let beside: BTreeSet<u32> = beside.collect();
        let open = |[one, other]: &[u32; 2]| one != other && own.contains(one);
        beside
            .into_iter()
            .filter(|node| self.leads(*node).iter().any(open))
            .collect()
    }

    /// All that the cut opens from there on until it ends at the outside.
    pub fn whole(&self, from: impl IntoIterator<Item = u32>) -> BTreeSet<u32> {
        let mut seen: BTreeSet<u32> = from.into_iter().collect();
        let mut left: Vec<u32> = seen.iter().copied().collect();
        while let Some(node) = left.pop() {
            left.extend(self.ahead(node).filter(|next| seen.insert(*next)));
        }
        seen
    }

    /// Opens place after place, the nearest to `tip` first, as far as `travel` takes it.
    pub fn run(&self, from: &[(u32, f32)], tip: Vec3, travel: &mut f32) -> Vec<u32> {
        let at = |node: u32| pick(self.net.rest, node);
        let mut front: BTreeMap<u32, f32> = from.iter().copied().collect();
        let mut opened = Vec::new();
        loop {
            let off = |node: u32| at(node).distance_squared(tip);
            let next = front.iter().map(|(node, way)| (*node, *way));
            let next = next.min_by(|one, other| off(one.0).total_cmp(&off(other.0)));
            let Some((node, way)) = next.filter(|(_, way)| *way <= *travel) else {
                return opened;
            };
            *travel -= way;
            front.remove(&node);
            opened.push(node);
            for next in self.ahead(node).filter(|next| !opened.contains(next)) {
                let way = at(next).distance(at(node));
                let own = front.entry(next).or_insert(way);
                *own = own.min(way);
            }
        }
    }

    /// Whether more is left to open from a place that has just been.
    pub fn goes_on(&self, node: u32, opened: &BTreeSet<u32>) -> bool {
        self.ahead(node).any(|next| !opened.contains(&next))
    }

    fn tied(&self, part: usize, opened: &BTreeSet<u32>) -> impl Iterator<Item = usize> {
        let far = self.far(part);
        let each = self.net.nodes(part).iter().flat_map(move |node| {
            let open = opened.contains(node);
            let beside = self.net.beside(*node).iter().copied();
            beside.filter(move |other| !open || self.far(*other) == far)
        });
        each.filter(move |other| *other != part)
    }

    /// Whether every part that hangs together beside `opened` is still made of no less than `least`.
    pub fn leaves(&self, opened: &BTreeSet<u32>, least: usize) -> bool {
        let mut sound = BTreeSet::new();
        let beside = opened.iter().flat_map(|node| self.net.beside(*node));
        for &part in beside {
            if sound.contains(&part) {
                continue;
            }
            let mut seen = BTreeSet::from([part]);
            let mut left = vec![part];
            let mut enough = seen.len() >= least;
            while let Some(part) = left.pop().filter(|_| !enough) {
                for next in self.tied(part, opened) {
                    if seen.insert(next) {
                        left.push(next);
                    }
                    enough |= sound.contains(&next) || seen.len() >= least;
                }
            }
            if !enough {
                return false;
            }
            sound.extend(seen);
        }
        true
    }

    /// For each triangle or cube the number of the part it hangs together with once `opened` is open, and how many such parts there are.
    pub fn groups(&self, opened: &BTreeSet<u32>) -> (Vec<usize>, usize) {
        let mut groups = vec![usize::MAX; self.net.parts.len()];
        let mut count = 0;
        for first in 0..groups.len() {
            let mut left = vec![first];
            let mut new = false;
            while let Some(part) = left.pop() {
                let Some(own) = groups.get_mut(part).filter(|own| **own == usize::MAX) else {
                    continue;
                };
                (*own, new) = (count, true);
                left.extend(self.tied(part, opened));
            }
            count += usize::from(new);
        }
        (groups, count)
    }
}
