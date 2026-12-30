#[cfg(kani)]
mod proofs;

use glam::Vec2;

use super::{Around, Body, Footing, Gait, Solid};

const RING: [Vec2; 8] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(0.707, 0.707),
    Vec2::new(0.0, 1.0),
    Vec2::new(-0.707, 0.707),
    Vec2::new(-1.0, 0.0),
    Vec2::new(-0.707, -0.707),
    Vec2::new(0.0, -1.0),
    Vec2::new(0.707, -0.707),
];
const FOOT: f32 = 0.45;
pub(super) const SKIN: f32 = 1e-3;
const PASSES: usize = 4;
const HALVINGS: usize = 12;
const LEANS: [f32; 3] = [0.0, 0.1, 0.4];
const BANK: f32 = 0.1;
const CREEP: f32 = 0.1;

fn ring(at: Vec2, radius: f32) -> impl Iterator<Item = Vec2> {
    RING.iter().map(move |way| at + *way * radius)
}

impl Around<'_> {
    fn sound(&self) -> impl Iterator<Item = &Solid> {
        self.solids.iter().filter(|solid| solid.sound())
    }

    fn level(&self, at: Vec2, feet: f32) -> f32 {
        let height = (self.ground)(at);
        if height.is_finite() { height } else { feet }
    }

    pub(super) fn floor(&self, at: Vec2, feet: f32, most: f32, gait: &Gait) -> f32 {
        self.top(at, most.min(feet + gait.step), gait)
            .max(self.under(at, feet, most, gait))
    }

    fn under(&self, at: Vec2, feet: f32, most: f32, gait: &Gait) -> f32 {
        ring(at, gait.radius * FOOT)
            .map(self.ground)
            .filter(|height| height.is_finite() && *height <= most)
            .fold(self.level(at, feet), f32::max)
    }

    fn top(&self, at: Vec2, most: f32, gait: &Gait) -> f32 {
        self.sound()
            .filter(|solid| solid.high <= most && solid.gap(at).0 < gait.radius - SKIN)
            .fold(f32::NEG_INFINITY, |top, solid| top.max(solid.high))
    }

    pub(super) fn ceiling(&self, at: Vec2, feet: f32, gait: &Gait) -> f32 {
        self.sound()
            .filter(|solid| solid.overhead(feet, gait) && solid.gap(at).0 < gait.radius)
            .fold(f32::INFINITY, |low, solid| low.min(solid.low))
    }

    fn support(&self, at: Vec2, feet: f32, gait: &Gait) -> f32 {
        let top = self.top(at, feet + SKIN, gait);
        self.level(at, feet).max(top).min(feet)
    }

    fn even(&self, at: Vec2, stood: f32, gait: &Gait) -> Option<f32> {
        let height = (self.ground)(at);
        let most = height.min(stood) + gait.step + SKIN;
        let mut round = ring(at, gait.radius).map(self.ground);
        (height.is_finite() && round.all(|edge| edge <= most)).then_some(height)
    }

    fn ledge(&self, at: Vec2, [under, stood]: [f32; 2], gait: &Gait) -> Option<f32> {
        ring(at, gait.radius * 0.5)
            .chain(ring(at, gait.radius))
            .filter_map(|place| self.even(place, stood, gait))
            .filter(|height| *height > under && (*height - stood).abs() <= gait.step + SKIN)
            .min_by(|a, b| (a - stood).abs().total_cmp(&(b - stood).abs()))
    }
}

impl Solid {
    fn overhead(&self, feet: f32, gait: &Gait) -> bool {
        self.low > feet + gait.step.min(gait.height * 0.5)
    }
}

pub(super) struct Stride<'a> {
    around: &'a Around<'a>,
    gait: &'a Gait,
    from: Vec2,
    feet: f32,
    reach: f32,
    crest: f32,
    stood: f32,
    stuck: bool,
    wedged: bool,
}

impl<'a> Stride<'a> {
    pub(super) fn new(body: &Body, around: &'a Around<'a>, gait: &'a Gait) -> Self {
        let (from, feet) = (Vec2::new(body.at.x, body.at.z), body.at.y);
        let reach = match body.footing {
            Footing::Ground => around.support(from, feet, gait) + gait.step,
            Footing::Water => feet + gait.step,
            Footing::Air => feet + gait.step * 0.5,
        };
        let mut stride = Self {
            around,
            gait,
            from,
            feet,
            reach,
            crest: reach,
            stood: feet,
            stuck: false,
            wedged: false,
        };
        stride.stuck = stride.walled(from);
        if body.footing == Footing::Ground {
            stride.stood = body.stood;
            stride.wedged = stride.stuck && (around.ground)(from) <= feet + SKIN;
            stride.hold();
        }
        stride
    }

    fn hold(&mut self) {
        let high = self.feet + self.gait.step;
        let hangs = self.feet > self.reach;
        if !hangs && !self.stuck {
            self.stood = self.feet;
            return;
        }
        let under = self.reach - self.gait.step;
        let ledge = self.around.ledge(self.from, [under, self.stood], self.gait);
        let ledge = ledge.filter(|ledge| hangs || *ledge <= high);
        if let Some(ledge) = ledge {
            (self.reach, self.crest) = (high, ledge + self.gait.step);
            self.stood = ledge;
        }
    }

    pub(super) const fn stood(&self) -> f32 {
        self.stood
    }

    pub(super) fn floor(&self, to: Vec2, most: f32) -> f32 {
        let (feet, gait) = (self.feet, self.gait);
        if self.stuck && self.walled(to) {
            let under = self.around.under(to, feet, most.min(feet + SKIN), gait);
            self.around
                .top(to, most.min(feet + gait.step), gait)
                .max(under)
        } else {
            self.around.floor(to, feet, most, gait)
        }
    }

    pub(super) fn most(&self) -> f32 {
        self.crest.max(self.feet + self.gait.step)
    }

    fn steep(&self, at: Vec2) -> bool {
        let height = (self.around.ground)(at);
        !height.is_finite() || height > self.crest
    }

    fn walled(&self, at: Vec2) -> bool {
        let mut round = ring(at, self.gait.radius);
        !(self.around.ground)(at).is_finite() || round.any(|edge| self.steep(edge))
    }

    fn in_way(&self, solid: &Solid) -> bool {
        let head = self.feet + self.gait.height - 2.0 * SKIN;
        let under = || {
            let (gap, _) = solid.gap(self.from);
            solid.overhead(self.feet, self.gait) && gap < self.gait.radius - SKIN
        };
        solid.high > self.reach && solid.low < head && !under()
    }

    fn touched(&self, at: Vec2) -> impl Iterator<Item = Vec2> {
        self.around
            .sound()
            .filter(|solid| self.in_way(solid))
            .map(move |solid| solid.gap(at))
            .filter(move |(gap, _)| *gap < self.gait.radius)
            .map(|(_, out)| out)
    }

    fn pushed(&self, mut at: Vec2) -> Vec2 {
        for _ in 0..PASSES {
            for solid in self.around.sound().filter(|solid| self.in_way(solid)) {
                let (gap, out) = solid.gap(at);
                if gap < self.gait.radius {
                    at += out * (self.gait.radius - gap + SKIN);
                }
            }
        }
        at
    }

    fn lower(&self, to: Vec2) -> bool {
        let (here, there) = ((self.around.ground)(self.from), (self.around.ground)(to));
        if here.is_finite() {
            there.is_finite() && there <= here + SKIN
        } else {
            !there.is_finite() || there <= self.crest
        }
    }

    fn sinks(&self, to: Vec2) -> bool {
        let ground = self.around.ground;
        let eases = |way: &Vec2| {
            let out = *way * self.gait.radius;
            let (here, there) = (ground(self.from + out), ground(to + out));
            let lower = there.is_finite() && there <= here + SKIN;
            !here.is_finite() || !self.steep(to + out) || lower
        };
        let floor = self.floor(to, self.most());
        self.stuck && self.lower(to) && floor <= self.feet + SKIN && RING.iter().all(eases)
    }

    fn walls(&self, at: Vec2) -> [f32; 8] {
        RING.map(|way| {
            let height = (self.around.ground)(at + way * self.gait.radius);
            if height.is_finite() {
                (height - self.crest).max(0.0)
            } else {
                f32::INFINITY
            }
        })
    }

    fn drains(&self, to: Vec2) -> bool {
        let ground = self.around.ground;
        let (here, there) = (self.walls(self.from), self.walls(to));
        let meets = here.iter().zip(&there).any(|(a, b)| {
            (*a <= 0.0 && *b > self.gait.radius * 0.5) || (a.is_finite() && b.is_infinite())
        });
        let mean = |walls: [f32; 8]| {
            let known = walls.into_iter().filter(|wall| wall.is_finite());
            known.sum::<f32>() / 8.0
        };
        let deeper = (mean(there) - mean(here)).max(0.0);
        let falls = ground(self.from) - ground(to) - deeper;
        !meets && falls.is_finite() && falls > self.from.distance(to) * BANK
    }

    fn slip(&self, by: Vec2) -> Option<Vec2> {
        let end = |way: &Vec2| self.from + *way * by.length();
        let level = |to: Vec2| self.floor(to, self.most()) <= self.feet + SKIN;
        let open = |to: Vec2| self.drains(to) && level(to) && self.apart(to);
        let ways = || {
            let ahead = |way: &&Vec2| self.wedged && way.dot(by) > 0.0;
            RING.iter().filter(ahead).filter(|way| open(end(way)))
        };
        let height = |way: &Vec2| {
            let walls = self.walls(end(way)).map(|wall| wall.min(self.gait.radius));
            (self.around.ground)(end(way)) + walls.iter().sum::<f32>()
        };
        let least = ways().map(height).fold(f32::INFINITY, f32::min);
        ways()
            .filter(|way| height(way) <= least + SKIN)
            .max_by(|a, b| a.dot(by).total_cmp(&b.dot(by)))
            .map(end)
    }

    fn roomy(&self, to: Vec2) -> bool {
        let floor = self.floor(to, self.most());
        let low = self.around.ceiling(to, self.feet, self.gait);
        floor <= self.feet || floor + self.gait.height <= low + SKIN || self.recedes(to)
    }

    fn recedes(&self, to: Vec2) -> bool {
        let ground = self.around.ground;
        let eases = |out: Vec2| ground(to + out) <= ground(self.from + out).max(self.feet);
        let foot = |way: &Vec2| eases(*way * (self.gait.radius * FOOT));
        let high = self.feet + SKIN..=self.feet + self.gait.step;
        let mut tops = self.around.sound().filter(|s| high.contains(&s.high));
        eases(Vec2::ZERO) && RING.iter().all(foot) && tops.all(|solid| self.leaves(solid, to))
    }

    fn leaves(&self, solid: &Solid, to: Vec2) -> bool {
        let least = solid.gap(self.from).0.min(self.gait.radius - SKIN);
        solid.gap(to).0 >= least
    }

    fn apart(&self, to: Vec2) -> bool {
        let mut near = self.around.sound().filter(|solid| self.in_way(solid));
        near.all(|solid| self.leaves(solid, to))
    }

    fn free(&self, to: Vec2) -> Option<Vec2> {
        let open = |to: &Vec2| {
            (!self.walled(*to) || self.sinks(*to)) && self.apart(*to) && self.roomy(*to)
        };
        [self.pushed(to), to].into_iter().find(open)
    }

    fn crossing(&self, at: Vec2, mut steep: Vec2, mut open: Vec2) -> Vec2 {
        for _ in 0..HALVINGS {
            let mid = (steep + open).normalize_or(steep);
            if self.steep(at + mid * self.gait.radius) {
                steep = mid;
            } else {
                open = mid;
            }
        }
        open
    }

    fn end(&self, at: Vec2, start: Vec2, ways: impl Iterator<Item = Vec2>) -> Option<Vec2> {
        let mut last = start;
        for way in ways {
            if !self.steep(at + way * self.gait.radius) {
                return Some(self.crossing(at, last, way));
            }
            last = way;
        }
        None
    }

    fn edges(&self, at: Vec2) -> impl Iterator<Item = Vec2> {
        let ring = || RING.iter().copied().cycle();
        let pairs = ring().zip(ring().skip(1)).take(RING.len()).enumerate();
        pairs.filter_map(move |(i, (open, steep))| {
            let is = |way: Vec2| self.steep(at + way * self.gait.radius);
            if is(open) || !is(steep) {
                return None;
            }
            let near = self.crossing(at, steep, open);
            let far = self.end(at, steep, ring().skip(i + 2).take(RING.len()))?;
            Some((-near - far).normalize_or_zero())
        })
    }

    fn along(&self, by: Vec2, out: Vec2) -> Option<Vec2> {
        let slide = by - out * by.dot(out).min(0.0);
        LEANS.iter().find_map(|lean| {
            let leant = slide + out * (*lean * slide.length());
            self.free(self.from + leant.clamp_length_max(by.length()))
        })
    }

    pub(super) fn end_of(&self, by: Vec2) -> Vec2 {
        let goal = self.from + by;
        if let Some(to) = self.free(goal) {
            return to;
        }
        let outs = self.edges(self.pushed(goal)).chain(self.touched(goal));
        let slides = outs.filter_map(|out| self.along(by, out));
        let axes = [Vec2::new(by.x, 0.0), Vec2::new(0.0, by.y)];
        let straight = axes
            .into_iter()
            .filter_map(|part| self.free(self.from + part));
        let start = (0.0, self.from);
        let (gain, to) = slides.chain(straight).fold(start, |best, to| {
            let gain = (to - self.from).dot(by);
            if gain > best.0 { (gain, to) } else { best }
        });
        if gain < by.length_squared() * CREEP {
            self.slip(by).unwrap_or(to)
        } else {
            to
        }
    }
}
