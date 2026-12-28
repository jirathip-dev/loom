use super::near::{Body, On, Open};
use super::noise;
use super::tree::{Node, apart, middle, off};
use super::triangle::{Share, Triangle, nearest, over};
use crate::Bounds;
use crate::figure::corners;
use glam::{DVec3, Vec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// The deepest place of one body inside another, the place of the other's surface nearest to it, and how far that is.
#[derive(Clone, Copy, Debug)]
pub struct Deep {
    pub own: On,
    pub other: On,
    pub under: f64,
}

/// What the searches may miss, in metres.
#[derive(Clone, Copy, Debug)]
pub struct Slack {
    /// Where the surfaces cross, the inside of a triangle whose corners are all out may be missed, if it is no deeper than this.
    pub unseen: f64,
    /// How much deeper than what was found the deepest place may be.
    pub deeper: f64,
    /// The same as a share of the depth.
    pub share: f64,
    /// How much further off than the nearest place of the surface the one found may be.
    pub nearest: f64,
    /// The same of the nearest places of the two bodies.
    pub apart: f64,
}

#[derive(Clone, Copy, Debug)]
enum Part {
    Node(usize),
    Piece(usize, [Share; 3]),
}

#[derive(Clone, Copy, Debug)]
struct Ahead {
    most: f64,
    turn: usize,
    part: Part,
}

impl Ord for Ahead {
    fn cmp(&self, other: &Self) -> Ordering {
        let most = self.most.total_cmp(&other.most);
        most.then(other.turn.cmp(&self.turn))
    }
}

impl PartialOrd for Ahead {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Ahead {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Ahead {}

/// What the outside of a thing is like from one place.
#[derive(Clone, Copy, Debug)]
pub struct Probe {
    /// The place of the thing's surface that the way out goes by, and where that way ends.
    pub on: On,
    pub exit: DVec3,
    pub inside: bool,
    /// How far the end is.
    pub far: f64,
    /// No less than how deep the place is; below 0 for one that is out.
    pub most: f64,
}

/// A thing that another may be deep in. `probe` sees its outside from a place, maybe a little further off than it is, and `refined` just as far. `furthest` is no less than how deep any place between some corners is. `frees` tells that no place of a piece is deeper than `most`, as all of it is out once it is moved that far. One that `ends` may hold a piece that crosses nothing and whose corners are all out; `beneath` is how much each corner counts at such a place, which is inside whatever `probe` tells of it.
pub trait Holds {
    fn holds(&self) -> Option<Bounds>;

    fn probe(&mut self, p: DVec3) -> Option<Probe>;

    fn refined(&mut self, p: DVec3, near: Probe) -> Option<Probe>;

    fn furthest(&self, probe: &Probe, corners: &[DVec3]) -> f64;

    fn frees(&self, _piece: &Triangle, _probe: &Probe, _most: f64) -> bool {
        false
    }

    fn may_hold(&mut self, _own: &Bounds) -> bool {
        true
    }

    fn ends(&self) -> bool {
        false
    }

    fn beneath(&mut self, _piece: &Triangle, _least: f64) -> Option<DVec3> {
        None
    }
}

/// A body whose outside is its surface.
#[derive(Debug)]
pub struct Bare<'a> {
    body: Body<'a>,
    holds: Bounds,
    slack: f64,
    guess: usize,
    open: Open,
}

impl<'a> Bare<'a> {
    /// `slack` is how much further off than the nearest place of the surface the one that `probe` finds may be.
    pub fn new(body: Body<'a>, slack: f64) -> Option<Self> {
        Some(Self {
            holds: body.holds()?,
            body,
            slack,
            guess: 0,
            open: Open::new(),
        })
    }
}

impl Holds for Bare<'_> {
    fn holds(&self) -> Option<Bounds> {
        Some(self.holds)
    }

    fn probe(&mut self, p: DVec3) -> Option<Probe> {
        let (on, far) = self
            .body
            .nearest(p, self.slack, self.guess, &mut self.open)?;
        self.guess = on.triangle;
        let near = off(&self.holds, p) <= 0.0;
        let inside = near && self.body.around(p, &mut self.open);
        Some(Probe {
            on,
            exit: self.body.at(on)?,
            inside,
            far,
            most: if inside || self.body.ground {
                far
            } else {
                self.slack - far
            },
        })
    }

    fn refined(&mut self, p: DVec3, near: Probe) -> Option<Probe> {
        let from = near.on.triangle;
        let (on, far) = self.body.nearest(p, 0.0, from, &mut self.open)?;
        Some(Probe { on, far, ..near })
    }

    fn furthest(&self, probe: &Probe, corners: &[DVec3]) -> f64 {
        let of = self.body.triangles.get(probe.on.triangle);
        of.map_or(f64::INFINITY, |of| {
            let far = corners.iter().map(|corner| nearest(*corner, of).1);
            far.fold(0.0, f64::max).sqrt()
        })
    }

    fn may_hold(&mut self, own: &Bounds) -> bool {
        !self.body.ground || self.body.hangs(own, &mut self.open)
    }

    fn ends(&self) -> bool {
        self.body.ground
    }

    fn beneath(&mut self, piece: &Triangle, least: f64) -> Option<DVec3> {
        self.body.beneath(piece, least, &mut self.open)
    }
}

struct Search<'a, H> {
    one: Body<'a>,
    other: H,
    holds: Bounds,
    slack: Slack,
    crossing: bool,
    parts: BinaryHeap<Ahead>,
    turn: usize,
    deep: f64,
    best: Option<Deep>,
}

impl<H: Holds> Search<'_, H> {
    fn enough(&self, part: Part) -> f64 {
        if self.deep > 0.0 {
            return self.deep + self.slack.deeper.max(self.deep * self.slack.share);
        }
        match part {
            Part::Node(_) => 0.0,
            Part::Piece(..) => self.slack.unseen,
        }
    }

    fn try_place(&mut self, triangle: usize, of: &Triangle, share: Share) -> Option<Probe> {
        let p = over(of, share);
        let probe = self.other.probe(p)?;
        if probe.inside {
            self.keep(On { triangle, share }, p, probe);
        }
        Some(probe)
    }

    fn keep(&mut self, own: On, p: DVec3, probe: Probe) {
        if probe.far <= self.deep {
            return;
        }
        let sure = self.other.refined(p, probe);
        if let Some(sure) = sure.filter(|sure| sure.far > self.deep) {
            self.deep = sure.far;
            self.best = Some(Deep {
                own,
                other: sure.on,
                under: sure.far,
            });
        }
    }

    fn push(&mut self, most: f64, part: Part) {
        if most > self.enough(part) {
            self.turn += 1;
            let turn = self.turn;
            self.parts.push(Ahead { most, turn, part });
        }
    }

    fn node(&mut self, at: usize, most: f64) {
        let Some(own) = self.one.boxes.get(at).copied() else {
            return;
        };
        if apart(&own, &self.holds) > 0.0 {
            return;
        }
        if !self.other.may_hold(&own) {
            return;
        }
        let corners = corners(own).map(Vec3::as_dvec3);
        let centre = middle(&own);
        if let Some(probe) = self.other.probe(centre) {
            let size = centre.distance(own.max.as_dvec3());
            let plain = self.other.furthest(&probe, &corners);
            let most = most.min(probe.most + size).min(plain);
            self.push(most, Part::Node(at));
        }
    }

    fn piece(&mut self, triangle: usize, shares: [Share; 3], most: f64) {
        let Some(of) = self.one.triangles.get(triangle).copied() else {
            return;
        };
        let corners = shares.map(|share| over(&of, share));
        let [a, b, c] = shares;
        let third = |i: fn(Share) -> f64| (i(a) + i(b) + i(c)) / 3.0;
        let share = [third(|[u, _]| u), third(|[_, v]| v)];
        let Some(probe) = self.try_place(triangle, &of, share) else {
            return;
        };
        let centre = over(&of, share);
        if self.other.ends() && !probe.inside {
            let under = self.other.beneath(&corners, noise(centre));
            let Some(under) = under else { return };
            let of_all = |i: fn(Share) -> f64| under.dot(shares.map(i).into());
            let share = [of_all(|[u, _]| u), of_all(|[_, v]| v)];
            let p = over(&of, share);
            if let Some(probe) = self.other.probe(p) {
                self.keep(On { triangle, share }, p, probe);
            }
        }
        let far = corners.map(|corner| corner.distance(centre));
        let size = far.into_iter().fold(0.0, f64::max);
        let plain = self.other.furthest(&probe, &corners);
        let most = most.min(probe.most + size).min(plain);
        let part = Part::Piece(triangle, shares);
        let enough = self.enough(part);
        if most > enough && !self.other.frees(&corners, &probe, enough) {
            self.push(most, part);
        }
    }

    fn open_leaf(&mut self, triangle: usize, most: f64) {
        let Some(of) = self.one.triangles.get(triangle).copied() else {
            return;
        };
        let whole = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let mut inside = false;
        for share in whole {
            let probe = self.try_place(triangle, &of, share);
            inside |= probe.is_some_and(|probe| probe.inside);
        }
        if inside || self.crossing || self.other.ends() {
            self.piece(triangle, whole, most);
        }
    }

    fn halve(&mut self, triangle: usize, shares: [Share; 3], most: f64) {
        let Some(of) = self.one.triangles.get(triangle).copied() else {
            return;
        };
        let [a, b, c] = shares;
        let long = |from, to| over(&of, from).distance_squared(over(&of, to));
        let (ab, bc, ca) = (long(a, b), long(b, c), long(c, a));
        let (a, b, c) = if ab >= bc && ab >= ca {
            (a, b, c)
        } else if bc >= ca {
            (b, c, a)
        } else {
            (c, a, b)
        };
        let mid = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
        self.try_place(triangle, &of, mid);
        let line = long(b, c) <= 0.0 || long(c, a) <= 0.0;
        let c = if line { mid } else { c };
        for half in [[a, mid, c], [mid, b, c]] {
            self.piece(triangle, half, most);
        }
    }

    fn run(mut self, guesses: [Option<On>; 2]) -> Option<Deep> {
        for On { triangle, share } in guesses.into_iter().flatten() {
            let of = self.one.triangles.get(triangle).copied();
            of.and_then(|of| self.try_place(triangle, &of, share));
        }
        self.node(0, f64::INFINITY);
        while let Some(Ahead { most, part, .. }) = self.parts.pop() {
            if most <= self.enough(part) {
                break;
            }
            match part {
                Part::Piece(triangle, shares) => self.halve(triangle, shares, most),
                Part::Node(at) => match self.one.tree.node(at) {
                    Some(Node::Split([near, far])) => {
                        self.node(near, most);
                        self.node(far, most);
                    }
                    Some(Node::Leaf(triangle)) => self.open_leaf(triangle, most),
                    None => {}
                },
            }
        }
        self.best
    }
}

/// The deepest place of `one` inside `other`, if any is deeper than `floor`. A corner that is inside at all is found, however shallow, and so is every part that crosses nothing. `crossing` says that the surfaces may cross, so that a triangle may be inside where no corner of it is. `guesses` are places of `one` that may be deep, which makes it sooner.
pub fn deepest(
    one: Body<'_>,
    other: impl Holds,
    crossing: bool,
    floor: f64,
    slack: Slack,
    guesses: [Option<On>; 2],
) -> Option<Deep> {
    let holds = other.holds()?;
    let search = Search {
        one,
        other,
        holds,
        slack,
        crossing,
        parts: BinaryHeap::new(),
        turn: 0,
        deep: floor,
        best: None,
    };
    search.run(guesses)
}
