mod hulls;
mod lines;
mod round;

pub use lines::nearest_on;

use crate::shape::Placed;
use glam::Vec3;

const BAND: f32 = 0.04;
const SAME: f32 = 0.01;
const DEEP: f32 = 4.0;

const LIP: f32 = 0.005;
const TOUCH: f32 = 0.0005;
/// How many steps ahead a meeting is looked for: the solver looks a part of a step past the end of this one.
pub const STEPS: f32 = 2.0;
const STILL: f32 = 0.0005;
const TURNED: f32 = 0.0002;
const TRIES: u8 = 16;

/// Where two shapes meet, the way from the first to the second, and how far apart they are now.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub at: Vec3,
    pub normal: Vec3,
    pub gap: f32,
    /// How far apart they are once there: the point is midway between the two.
    pub apart: f32,
    /// How far each has to go before it is there.
    pub until: [Vec3; 2],
    /// From the core of each round shape to its outside there, which does not turn as the shape rolls.
    pub rolls: [Vec3; 2],
}

impl Spot {
    pub const fn here(at: Vec3, normal: Vec3, gap: f32) -> Self {
        Self {
            at,
            normal,
            gap,
            apart: gap,
            until: [Vec3::ZERO; 2],
            rolls: [Vec3::ZERO; 2],
        }
    }

    /// The points of the two that meet, where they are now.
    pub fn ends(&self) -> [Vec3; 2] {
        let half = self.normal * (self.apart * 0.5);
        let [one, other] = self.until;
        [self.at - half - one, self.at + half - other]
    }

    fn turned(self) -> Self {
        let [one, other] = self.until;
        Self {
            normal: -self.normal,
            until: [other, one],
            ..self
        }
    }

    fn after(self, own: Vec3, off: Vec3) -> Self {
        let [one, other] = self.until;
        Self {
            at: self.at + own,
            gap: self.gap - off.dot(self.normal),
            until: [one + own, other + own + off],
            ..self
        }
    }

    fn bites(&self, by: Vec3, swing: f32) -> bool {
        self.gap > 0.0 && swing - by.dot(self.normal) > self.gap
    }
}

/// How two shapes go: how far each has gone, how far a step takes the second against the first, how many steps are left to look at, and how far a step's turning takes each.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub gone: [Vec3; 2],
    pub by: Vec3,
    pub left: f32,
    pub swing: [f32; 2],
    /// Whether it is the second that a knock turns.
    pub second: bool,
}

impl Way {
    fn off(&self) -> Vec3 {
        self.gone[1] - self.gone[0]
    }

    fn on(&self, share: f32) -> Vec3 {
        self.off() + self.by * (self.left * share)
    }

    fn swings(&self) -> f32 {
        self.swing[0] + self.swing[1]
    }

    pub fn bites(&self, spots: &[Spot]) -> bool {
        spots
            .iter()
            .any(|spot| spot.bites(self.by * STEPS, self.swings()))
    }
}

fn apart(a: &Placed, b: &Placed) -> Option<(f32, Vec3)> {
    if let (Placed::Hull(a), Placed::Hull(b)) = (a, b) {
        let lead = hulls::widest(a, b, f32::INFINITY)?;
        return Some((lead.gap, lead.normal));
    }
    let spots = every(a, b, f32::INFINITY, Vec3::ZERO);
    let least = spots.iter().min_by(|x, y| x.gap.total_cmp(&y.gap))?;
    Some((least.gap, least.normal))
}

/// Where on their way two shapes meet, or how near they come if only their turning may bring them together.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    pub share: f32,
    past: Option<f32>,
}

/// None if two shapes go past each other.
pub fn reach(a: &Placed, b: &Placed, way: &Way) -> Option<Reach> {
    let mut share = 0.0_f32;
    let mut least: Option<(f32, f32)> = None;
    for _ in 0..TRIES {
        let (gap, normal) = apart(a, &b.moved(way.on(share)))?;
        if gap <= TOUCH {
            return Some(Reach { share, past: None });
        }
        if least.is_none_or(|(narrow, _)| gap < narrow) {
            least = Some((gap, share));
        }
        let closing = -way.by.dot(normal) * way.left;
        if share >= 1.0 || closing <= 0.0 {
            break;
        }
        share = (share + gap / closing).min(1.0);
    }
    let near = least.filter(|(gap, _)| *gap <= way.swings());
    near.map(|(gap, share)| Reach {
        share,
        past: Some(gap),
    })
}

/// The spots of two shapes where they are once each has gone as far as the way says, seen from where they are now. What they go past holds back their turning only.
pub fn struck(a: &Placed, b: &Placed, way: &Way, reach: &Reach) -> Vec<Spot> {
    let off = way.off();
    let b = &b.moved(off);
    let mut spots = meet(a, b, BAND + way.swings(), way.by);
    tumbling(a, b, way, &mut spots, way.swings());
    let end = way.on(1.0);
    let seen = |spot: Spot| {
        let spot = spot.after(way.gone[0], off);
        let clear = reach.past.map(|gap| gap - end.dot(spot.normal));
        Spot {
            gap: clear.map_or(spot.gap, |clear| spot.gap.max(clear)),
            ..spot
        }
    };
    spots.into_iter().map(seen).collect()
}

fn tumbling(a: &Placed, b: &Placed, way: &Way, spots: &mut Vec<Spot>, swings: f32) {
    let hard = |spot: &&Spot| swings - way.by.dot(spot.normal) > BAND;
    let Some(normal) = spots.first().filter(hard).map(|spot| spot.normal) else {
        return;
    };
    let (own, other, out) = if way.second {
        (b, a, -normal)
    } else {
        (a, b, normal)
    };
    let (points, thick) = own.points();
    if points.len() < 2 {
        return;
    }
    let side = -other.level(-out);
    for at in points {
        let low = at + out * thick;
        let gap = side - low.dot(out);
        let spot = Spot::here(low + out * (gap * 0.5), normal, gap);
        if !spots.iter().any(|old| old.at.distance(spot.at) < SAME) {
            spots.push(spot);
        }
    }
}

/// The spots of two shapes before they go their way.
pub fn start(a: &Placed, b: &Placed, margin: f32, way: &Way) -> Vec<Spot> {
    let mut spots = meet(a, b, margin, way.by);
    if touches(&spots) {
        tumbling(a, b, way, &mut spots, way.swings());
    }
    spots
}

/// The spots of two shapes that go straight on: those they have now, or those they come to.
pub fn on_way(a: &Placed, b: &Placed, margin: f32, by: [Vec3; 2], way: Way) -> Vec<Spot> {
    let spots = start(a, b, margin, &way);
    if touches(&spots) || !way.bites(&spots) {
        return spots;
    }
    let Some(reach) = reach(a, b, &way) else {
        return Vec::new();
    };
    let gone = by.map(|by| by * (reach.share * way.left));
    let left = way.left * (1.0 - reach.share);
    struck(a, b, &Way { gone, left, ..way }, &reach)
}

pub fn touches(spots: &[Spot]) -> bool {
    spots.iter().any(|spot| spot.gap <= 0.0)
}

/// The spots no further apart than `margin` of two shapes where they are, the second going `by` against the first.
pub fn meet(a: &Placed, b: &Placed, margin: f32, by: Vec3) -> Vec<Spot> {
    fewest(every(a, b, margin, by))
}

fn every(a: &Placed, b: &Placed, margin: f32, by: Vec3) -> Vec<Spot> {
    match (a, b) {
        (
            &Placed::Round { from, to, radius },
            &Placed::Round {
                from: start,
                to: end,
                radius: other,
            },
        ) => round::both((from, to, radius), (start, end, other), margin),
        (&Placed::Round { from, to, radius }, Placed::Hull(hull)) => {
            round::on_hull((from, to, radius), hull, margin, by)
        }
        (Placed::Hull(hull), &Placed::Round { from, to, radius }) => {
            let spots = round::on_hull((from, to, radius), hull, margin, -by);
            spots.into_iter().map(Spot::turned).collect()
        }
        (Placed::Hull(a), Placed::Hull(b)) => hulls::meet(a, b, margin, by),
    }
}

pub fn fewest(mut spots: Vec<Spot>) -> Vec<Spot> {
    let least = spots.iter().map(|spot| spot.gap).fold(f32::MAX, f32::min);
    spots.retain(|spot| spot.gap <= least + BAND);
    let mut apart: Vec<Spot> = Vec::with_capacity(spots.len());
    spots.sort_by(|a, b| a.gap.total_cmp(&b.gap));
    for spot in spots {
        let same = |kept: &Spot| {
            kept.at.distance_squared(spot.at) < SAME * SAME && kept.normal.dot(spot.normal) > 0.9
        };
        if !apart.iter().any(same) {
            apart.push(spot);
        }
    }
    let spots = apart;
    if spots.len() <= 4 {
        return spots;
    }
    let most = |score: &dyn Fn(&Spot) -> f32| {
        let mut best: Option<(f32, Spot)> = None;
        for spot in &spots {
            let score = score(spot);
            if best.is_none_or(|(most, _)| score > most) {
                best = Some((score, *spot));
            }
        }
        best
    };
    let Some((_, first)) = most(&|spot| -spot.gap) else {
        return spots;
    };
    let Some((_, second)) = most(&|spot| spot.at.distance(first.at) - DEEP * spot.gap) else {
        return spots;
    };
    let side = (second.at - first.at)
        .cross(first.normal)
        .normalize_or_zero();
    let aside = |spot: &Spot| (spot.at - first.at).dot(side);
    let mut kept = vec![first, second];
    let third = most(&|spot| aside(spot) - DEEP * spot.gap).filter(|(_, spot)| aside(spot) > SAME);
    let fourth =
        most(&|spot| -aside(spot) - DEEP * spot.gap).filter(|(_, spot)| aside(spot) < -SAME);
    kept.extend([third, fourth].into_iter().flatten().map(|(_, spot)| spot));
    kept
}
