use super::panel::{Mesh, Panel, mesh};
use super::{Bound, Feel, Give, Laden, Soft};
use crate::Surface;
use crate::meet::along;
use crate::puts;
use crate::shape::finite_or;
use crate::world::{index, number};
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::SQRT_2;

const THINNEST: f32 = 1e-5;
const THICKEST: f32 = 0.1;
const LIGHTEST: f32 = 0.001;
const HEAVIEST: f32 = 1000.0;
const STIFFEST: f32 = 1000.0;
const LEAST: f32 = 1e-12;
const FLAT: f32 = 1e-3;
const ROUNDED: f32 = 16.0 * f32::EPSILON;
const LIFTED: f32 = 0.001;
const FOLDED: f32 = 0.1;

/// What a cloth is made of.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cloth {
    /// How thick it is, in metres.
    pub thick: f32,
    /// How many kilograms a square metre of it weighs: 0.05 is silk, 0.15 a shirt, 0.5 a blanket.
    pub weight: f32,
    /// What resists a bend, in newton metres: 0.000001 is silk, 0.00005 a shirt, 0.01 felt.
    pub bend: f32,
    /// How far apart the places are that it is followed by, in metres. A fold narrower than two of these is not seen.
    pub grain: f32,
}

impl Default for Cloth {
    fn default() -> Self {
        Self {
            thick: 0.001,
            weight: 0.15,
            bend: 5e-5,
            grain: 0.05,
        }
    }
}

impl Cloth {
    fn sound(self) -> Self {
        let own = Self::default();
        Self {
            thick: finite_or(self.thick, own.thick).clamp(THINNEST, THICKEST),
            weight: finite_or(self.weight, own.weight).clamp(LIGHTEST, HEAVIEST),
            bend: finite_or(self.bend, own.bend).clamp(0.0, STIFFEST),
            grain: self.grain,
        }
    }
}

/// Two places of a cloth that are held as far apart as they are at rest.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tie {
    pub ends: [u32; 2],
    pub long: f32,
    /// What resists a stretch, in newtons a metre, for a `firmness` of one.
    pub firm: f32,
}

/// How far a triangle is bent against those beside it: its own corners, and the corner of each neighbour that is across from the side they share. Along its first side, across it and aslant are told apart; from the three folds one by one, a cloth would be far stiffer along some ways of its triangles than along others.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fold {
    pub nodes: [u32; 6],
    /// How much each of those counts in how far it is bent each way, which is a way in space.
    pub shares: [[f32; 6]; 3],
    /// How far that is at rest: less than nothing if it is bent away from the way out of the triangle.
    pub bent: [f32; 3],
    pub firm: f32,
}

/// What a soft piece is if it is a cloth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Web {
    pub faces: Vec<[u32; 3]>,
    pub ties: Vec<Tie>,
    pub folds: Vec<Fold>,
    pub held: Vec<bool>,
    /// How far from its middle it is met.
    pub radius: f32,
    #[serde(default)]
    left: Vec<Vec3>,
    #[serde(default)]
    pub(super) turned: Vec<bool>,
    #[serde(default)]
    torn: Vec<u32>,
}

/// What of a cloth is met: one of its places, the line between two, or the triangle between three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spun {
    Node(u32),
    Line([u32; 2]),
    Face([u32; 3]),
}

/// What one place of a cloth catches of the air.
#[derive(Clone, Copy, Debug)]
pub enum Sheer {
    Whole(Vec3),
    Torn { lies: Mat3, broad: f32 },
}

fn at(nodes: &[Vec3], node: u32) -> Vec3 {
    nodes.get(index(node)).copied().unwrap_or_default()
}

/// How much each corner of a triangle counts at the place of its plane that is nearest to `on`; less than nothing beyond the side across from it.
pub fn shares([a, b, c]: [Vec3; 3], on: Vec3) -> [f32; 3] {
    let way = (b - a).cross(c - a);
    let whole = way.length_squared();
    if whole <= LEAST * LEAST {
        return [1.0, 0.0, 0.0];
    }
    let part = |p: Vec3, q: Vec3| (p - on).cross(q - on).dot(way) / whole;
    let [first, second] = [part(b, c), part(c, a)];
    [first, second, 1.0 - first - second]
}

/// The same for the place of the triangle itself that is nearest to `on`.
pub fn nearest(corners: [Vec3; 3], on: Vec3) -> [f32; 3] {
    let all = shares(corners, on);
    if all.iter().all(|share| *share >= 0.0) {
        return all;
    }
    let [a, b, c] = corners;
    let sides = [(a, b), (b, c), (c, a)].map(|(from, to)| {
        let share = along(from, to, on);
        (share, from.lerp(to, share).distance_squared(on))
    });
    let [first, second, third] = sides;
    if first.1 <= second.1 && first.1 <= third.1 {
        [1.0 - first.0, first.0, 0.0]
    } else if second.1 <= third.1 {
        [0.0, 1.0 - second.0, second.0]
    } else {
        [third.0, 0.0, 1.0 - third.0]
    }
}

fn bound<const N: usize>(nodes: [u32; N], shares: [f32; N]) -> Bound {
    let mut on = Bound::default();
    let own = on.nodes.iter_mut().zip(&mut on.shares);
    for ((node, share), (from, by)) in own.zip(nodes.into_iter().zip(shares)) {
        (*node, *share) = (from, by);
    }
    on
}

fn slope(from: Vec3, one: Vec3, other: Vec3) -> f32 {
    let (one, other) = (one - from, other - from);
    one.dot(other) / one.cross(other).length().max(LEAST)
}

fn wide([a, b, c]: [Vec3; 3]) -> f32 {
    (b - a).cross(c - a).length() * 0.5
}

impl Fold {
    fn new(face: [u32; 3], beside: [Option<u32>; 3], all: &[Vec3], stiff: f32) -> Self {
        let mut nodes = [0; 6];
        for (own, node) in nodes.iter_mut().zip(face.into_iter().chain(face)) {
            *own = node;
        }
        let mut shares = [[0.0; 6]; 3];
        let corners = face.map(|node| at(all, node));
        let out = Self::out(corners);
        let first = (corners[1] - corners[0]).normalize_or_zero();
        let second = out.cross(first);
        for (side, over) in beside.into_iter().enumerate() {
            let (Some(over), Some(own)) = (over, nodes.get_mut(side + 3)) else {
                continue;
            };
            *own = over;
            let ends = [side, (side + 1) % 3, (side + 2) % 3];
            let place = |end: usize| corners.get(end).copied().unwrap_or_default();
            let ([p, q, r], far) = (ends.map(place), at(all, over));
            let [pr, qr] = [slope(p, q, r), slope(q, p, r)];
            let [pd, qd] = [slope(p, q, far), slope(q, p, far)];
            let way = (q - p).cross(out).normalize_or_zero();
            let on = [first, second].map(|along| way.dot(along));
            let each = [on[0] * on[0], on[1] * on[1], on[0] * on[1] * SQRT_2];
            for (row, by) in shares.iter_mut().zip(each) {
                let places = [ends[0], ends[1], ends[2], side + 3];
                let own = [qr + qd, pr + pd, -pr - qr, -pd - qd];
                for (place, share) in places.into_iter().zip(own) {
                    if let Some(sum) = row.get_mut(place) {
                        *sum += by * share * 0.5;
                    }
                }
            }
        }
        let area = wide(corners);
        let places = nodes.map(|node| at(all, node));
        let far = places.map(Vec3::length).into_iter().fold(0.0, f32::max);
        let bent = shares.map(|row| {
            let each = places.iter().zip(row);
            let curl: Vec3 = each.map(|(at, share)| *at * share).sum();
            let rounded = row.map(f32::abs).iter().sum::<f32>() * far * ROUNDED;
            let long = curl.length();
            if long > (FLAT * area.sqrt()).max(rounded) {
                long * curl.dot(out).signum()
            } else {
                0.0
            }
        });
        Self {
            nodes,
            shares,
            bent,
            firm: stiff / area.max(LEAST),
        }
    }

    pub fn out([a, b, c]: [Vec3; 3]) -> Vec3 {
        (b - a).cross(c - a).normalize_or_zero()
    }
}

fn torn(faces: &[[u32; 3]], turned: &[bool]) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    let sides = faces.iter().zip(turned).flat_map(|([a, b, c], turned)| {
        let (b, c) = if *turned { (c, b) } else { (b, c) };
        [[*a, *b], [*b, *c], [*c, *a]]
    });
    let again = sides.filter(|side| !seen.insert(*side));
    let torn: BTreeSet<u32> = again.flatten().collect();
    torn.into_iter().collect()
}

impl Web {
    pub(super) fn new(
        Mesh {
            nodes,
            faces,
            turned,
        }: &Mesh,
        cloth: &Cloth,
    ) -> Self {
        let side = |a: u32, b: u32| [a.min(b), a.max(b)];
        let mut sides: BTreeMap<[u32; 2], Vec<(usize, u32, f32)>> = BTreeMap::new();
        for (own, [a, b, c]) in faces.iter().enumerate() {
            let area = wide([a, b, c].map(|node| at(nodes, *node)));
            for (from, to, over) in [(a, b, c), (b, c, a), (c, a, b)] {
                let side = sides.entry(side(*from, *to)).or_default();
                side.push((own, *over, area));
            }
        }
        let ties = sides.iter().map(|([a, b], beside)| {
            let long = at(nodes, *a).distance(at(nodes, *b));
            let area: f32 = beside.iter().map(|(.., area)| area).sum();
            Tie {
                ends: [*a, *b],
                long,
                firm: area * cloth.thick / (long * long).max(LEAST),
            }
        });
        let across = |own: usize, from: u32, to: u32| {
            let beside = sides.get(&side(from, to))?;
            let place = beside.iter().position(|(face, ..)| *face == own)?;
            let next = beside.get(place ^ 1);
            let next = next.or_else(|| beside.get(place.checked_sub(1)?));
            next.map(|(_, over, _)| *over)
        };
        let folds = faces.iter().enumerate().map(|(own, [a, b, c])| {
            let beside = [(a, b), (b, c), (c, a)].map(|(from, to)| across(own, *from, *to));
            Fold::new([*a, *b, *c], beside, nodes, cloth.bend)
        });
        Self {
            ties: ties.collect(),
            folds: folds.collect(),
            faces: faces.clone(),
            held: vec![false; nodes.len()],
            radius: cloth.thick * 0.5 + LIFTED,
            left: Vec::new(),
            turned: turned.clone(),
            torn: torn(faces, turned),
        }
    }

    /// How far each place is from where it is told to be.
    pub fn gone(&self) -> Vec<Vec3> {
        let mut gone = self.left.clone();
        gone.resize(self.held.len(), Vec3::ZERO);
        gone
    }

    pub fn holds(&self, node: u32) -> bool {
        self.held.get(index(node)).copied().unwrap_or(false)
    }

    /// Whether it is pinned wherever a push on this place of it bears.
    pub fn bears(&self, on: &Bound) -> bool {
        let borne = on.nodes.iter().zip(on.shares);
        let mut borne = borne.filter(|(_, share)| *share != 0.0);
        borne.all(|(node, _)| self.holds(*node))
    }

    /// What it is that `bead` names: its places come first, then its lines, then its triangles.
    pub fn spun(&self, bead: u32) -> Option<Spun> {
        let mut at = index(bead);
        if at < self.held.len() {
            return Some(Spun::Node(bead));
        }
        at -= self.held.len();
        if let Some(tie) = self.ties.get(at) {
            return Some(Spun::Line(tie.ends));
        }
        let face = self.faces.get(at - self.ties.len())?;
        Some(Spun::Face(*face))
    }

    /// The number of its first triangle among what is met.
    pub fn first_face(&self) -> u32 {
        number(self.held.len() + self.ties.len())
    }

    /// The place of `spun` that is nearest to `on` when its places are at `all`.
    pub fn grasp(spun: Spun, on: Vec3, all: &[Vec3]) -> Bound {
        match spun {
            Spun::Node(node) => bound([node], [1.0]),
            Spun::Line(ends) => {
                let [from, to] = ends.map(|node| at(all, node));
                let share = along(from, to, on);
                bound(ends, [1.0 - share, share])
            }
            Spun::Face(face) => bound(face, nearest(face.map(|node| at(all, node)), on)),
        }
    }

    /// The place of it that is nearest to `on` when its places are at `all`.
    pub fn bound(&self, on: Vec3, all: &[Vec3]) -> Bound {
        let near = self.faces.iter().map(|face| {
            let corners = face.map(|node| at(all, node));
            let shares = nearest(corners, on);
            let each = corners.into_iter().zip(shares);
            let there: Vec3 = each.map(|(at, share)| at * share).sum();
            (there.distance_squared(on), *face, shares)
        });
        let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
        near.map_or_else(Bound::default, |(_, face, shares)| bound(face, shares))
    }

    /// How fast the fastest of its ties turns or gives, in radians a second.
    pub fn whips(&self, speeds: &[Vec3]) -> f32 {
        let each = self.ties.iter().map(|tie| {
            let [one, other] = tie.ends.map(|end| at(speeds, end));
            one.distance(other) / tie.long.max(LEAST)
        });
        each.fold(0.0, f32::max)
    }

    /// Its triangles, each wound as those beside it are.
    pub fn wound(&self) -> impl Iterator<Item = [u32; 3]> {
        let turned = self.turned.iter().chain(std::iter::repeat(&false));
        let each = self.faces.iter().zip(turned);
        each.map(|([a, b, c], turned)| if *turned { [*a, *c, *b] } else { [*a, *b, *c] })
    }

    fn sides<'a>(&'a self, all: &'a [Vec3]) -> impl Iterator<Item = (usize, Vec3)> + 'a {
        let turned = self.turned.iter().chain(std::iter::repeat(&false));
        self.faces.iter().zip(turned).flat_map(|(face, turned)| {
            let [a, b, c] = face.map(|node| at(all, node));
            let own = (b - a).cross(c - a) / 6.0;
            let own = if *turned { -own } else { own };
            face.map(|node| (index(node), own))
        })
    }

    /// What each of its places catches of the air when they are at `all`.
    pub fn sails(&self, all: &[Vec3]) -> Vec<Sheer> {
        let mut sails = vec![Sheer::Whole(Vec3::ZERO); all.len()];
        for node in &self.torn {
            if let Some(sail) = sails.get_mut(index(*node)) {
                let (lies, broad) = (Mat3::ZERO, 0.0);
                *sail = Sheer::Torn { lies, broad };
            }
        }
        for (node, own) in self.sides(all) {
            match sails.get_mut(node) {
                Some(Sheer::Whole(sail)) => *sail += own,
                Some(Sheer::Torn { lies, broad }) => {
                    let way = own.normalize_or_zero();
                    *lies += Mat3::from_cols(own * way.x, own * way.y, own * way.z);
                    *broad += own.length();
                }
                None => {}
            }
        }
        sails
    }

    fn outs(&self, all: &[Vec3]) -> impl Iterator<Item = Vec3> {
        let mut outs = vec![[Vec3::ZERO; 2]; all.len()];
        for (node, own) in self.sides(all) {
            if let Some([wound, most]) = outs.get_mut(node) {
                *wound += own;
                *most += if own.dot(*most) < 0.0 { -own } else { own };
            }
        }
        outs.into_iter().map(|[wound, most]| {
            let folded = wound.length() < most.length() * FOLDED;
            if folded { most } else { wound }.normalize_or_zero()
        })
    }
}

impl Soft {
    /// A thin cloth that hangs, folds and rests on things, such as a cape, a blanket, a flag or a tent: `panels` of three or four corners each, at rest where its own space is the world's. Panels that share a side are one there, so four that meet at a top are a tent, and it does not matter which way round the corners of each are told. It keeps the form its panels have, as far as what it is made of resists a bend. Its `firmness` is what resists a stretch: 1,000,000 does for most. It is made coarser where it would need more than 4096 places to follow.
    #[must_use]
    pub fn cloth<P: Into<Panel>>(panels: impl IntoIterator<Item = P>, of: Cloth) -> Self {
        let cloth = of.sound();
        let (mesh, origin) = mesh(panels.into_iter().map(Into::into), cloth.grain);
        let web = Web::new(&mesh, &cloth);
        let sails = mesh.faces.iter().map(|face| {
            let [a, b, c] = face.map(|node| at(&mesh.nodes, node));
            (face, (b - a).cross(c - a).length() / 6.0)
        });
        let mut masses = vec![0.0; mesh.nodes.len()];
        for (face, area) in sails {
            for node in face {
                if let Some(mass) = masses.get_mut(index(*node)) {
                    *mass += area * cloth.weight;
                }
            }
        }
        for mass in &mut masses {
            *mass = f32::max(*mass, LEAST);
        }
        let whole: f32 = masses.iter().sum();
        let middle = mesh.nodes.iter().zip(&masses);
        let middle = middle.map(|(at, mass)| *at * *mass).sum::<Vec3>() / whole;
        let wide = mesh.nodes.iter().map(|at| at.distance(middle));
        Self {
            surface: Surface::default(),
            firmness: 1e6,
            damping: 2.0,
            drag: 0.0,
            rough: false,
            tearing: None,
            grain: web.ties.iter().map(|tie| tie.long).fold(0.0, f32::max),
            thin: cloth.thick,
            wide: wide.fold(0.0, f32::max),
            brace: 1.0,
            whole,
            origin,
            middle,
            at: mesh.nodes.iter().map(|own| origin + *own).collect(),
            speeds: vec![Vec3::ZERO; mesh.nodes.len()],
            rest: mesh.nodes,
            masses,
            cells: Vec::new(),
            parts: Vec::new(),
            beads: Vec::new(),
            row: None,
            web: Some(web),
            air: None,
            turn: Quat::IDENTITY,
            led: None,
            still: 0.0,
            asleep: None,
            put: true,
            puts: puts::NONE,
            felt: Feel::default(),
            borne: Vec3::ZERO,
            laden: Laden::default(),
            give: Give::default(),
            lies: None,
        }
    }

    /// The triangles of a cloth, by the numbers that its `places` have; none if it is no cloth. Each is wound as its panel is.
    #[must_use]
    pub fn faces(&self) -> &[[u32; 3]] {
        self.web.as_ref().map_or(&[], |web| web.faces.as_slice())
    }

    /// Where each place of a cloth is now, to draw it by its `faces`; none if it is no cloth.
    #[must_use]
    pub fn places(&self) -> &[Vec3] {
        self.web.as_ref().map_or(&[], |_| self.at.as_slice())
    }

    pub(crate) const fn web(&self) -> Option<&Web> {
        self.web.as_ref()
    }

    pub(crate) fn keep_gone(&mut self, before: &[Vec3], gone: &[Vec3]) {
        if let Some(web) = &mut self.web {
            let each = self.at.iter().zip(before.iter().zip(gone));
            let left = each.zip(&web.held).map(|((at, (was, gone)), held)| {
                let left = *was - *at + *gone;
                let most = at.abs() * f32::EPSILON;
                let rounded = !held && left.abs().cmple(most).all();
                if rounded { left } else { Vec3::ZERO }
            });
            web.left = left.collect();
        }
    }

    pub(super) fn forget_gone(&mut self) {
        if let Some(web) = &mut self.web {
            web.left.clear();
        }
    }

    pub(super) fn hold_node(&mut self, at: Vec3) {
        let Some(web) = &mut self.web else {
            return;
        };
        let near = self.rest.iter().map(|own| own.distance_squared(at));
        let near = near.zip(&mut web.held);
        if let Some((_, held)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
            *held = true;
        }
    }

    pub(super) fn cloth_skin(&self) -> impl Iterator<Item = (Vec3, Vec3)> {
        let half = self.thin * 0.5;
        let web = self.web.iter();
        web.flat_map(move |web| {
            web.outs(&self.at)
                .zip(&self.at)
                .flat_map(move |(out, at)| [out, -out].map(|out| (*at + out * half, out)))
        })
    }

    pub(crate) fn cloth_grasp(&self, bead: u32, at: Vec3) -> Option<(Bound, bool)> {
        let web = self.web.as_ref()?;
        let on = Web::grasp(web.spun(bead)?, at, &self.at);
        Some((on, web.bears(&on)))
    }
}
