use super::drape;
use super::sheet::{Broad, Corner};
use super::view::{Ball, Going, NEAR, View};
use super::{Grip, Soft};
use crate::ground::{Height, Over, on_ground};
use crate::meet::{STEPS, Spot, Way, on_way};
use crate::shape::Placed;
use crate::world::index;
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

/// More than the spots that one bead may have with one other.
pub const SPOTS: u32 = 64;
const ALIKE: f32 = 0.98;
const SAME: f32 = 0.005;

/// A place where a soft piece is met: with which of its beads, with which of the other's if that is soft too, and how fast the two go against each other.
pub struct Met {
    pub bead: u32,
    pub over: u32,
    pub beside: u32,
    pub spot: Spot,
    pub by: Vec3,
}

impl Met {
    /// The same, seen from the other of the two.
    pub fn turned(self) -> Self {
        Self {
            bead: self.beside,
            over: self.bead * SPOTS + self.over % SPOTS,
            beside: self.bead,
            spot: self.spot.turned(),
            by: -self.by,
        }
    }
}

fn merged(each: Vec<Vec<Spot>>, by: &dyn Fn(usize, &Spot) -> Vec3) -> Vec<(Spot, Vec3)> {
    let ways = each.len();
    let comes = |way: usize, spot: &Spot| {
        let on = by(way, spot).dot(spot.normal).min(0.0);
        spot.gap + on * STEPS < NEAR
    };
    let mut merged: Vec<(Spot, Vec3)> = Vec::new();
    for (way, spots) in each.into_iter().enumerate() {
        for spot in spots {
            let mut others = (0..ways).filter(|other| *other != way);
            if !comes(way, &spot) && others.any(|other| comes(other, &spot)) {
                continue;
            }
            let by = by(way, &spot);
            let same = |(old, _): &&mut (Spot, Vec3)| {
                let apart = old.ends()[1].distance_squared(spot.ends()[1]);
                old.normal.dot(spot.normal) > ALIKE && apart < SAME * SAME
            };
            let old = merged.iter_mut().find(same).filter(|_| way > 0);
            if let Some((_, old)) = old {
                if by.dot(spot.normal) < old.dot(spot.normal) {
                    *old = by;
                }
            } else {
                merged.push((spot, by));
            }
        }
    }
    merged
}

pub fn each_met([bead, beside]: [u32; 2], spots: Vec<(Spot, Vec3)>) -> impl Iterator<Item = Met> {
    let each = (beside * SPOTS..).zip(spots);
    each.map(move |(over, (spot, by))| Met {
        bead,
        over,
        beside,
        spot,
        by,
    })
}

fn way(by: [Vec3; 2], swing: [f32; 2]) -> Way {
    Way {
        gone: [Vec3::ZERO; 2],
        by: by[1] - by[0],
        left: STEPS,
        swing,
        second: true,
    }
}

pub type Side<'a> = &'a dyn Fn(u32) -> Option<Vec3>;
pub type Moves<'a> = &'a dyn Fn(Vec3) -> Vec3;

fn against(ball: &Ball, going: &Going, moves: Moves, at: Vec3) -> Vec3 {
    if ball.is_line() {
        going.at(ball.along(at)) - moves(at)
    } else {
        going.by - moves(ball.at)
    }
}

/// Where a ball or a line of a soft piece meets a hard one, `stir` being how much faster than it any of the whole may go.
pub fn ball_on(
    (ball, stir): (&Ball, f32),
    (solid, moves): (&Placed, Moves),
    side: Option<Vec3>,
) -> Vec<(Spot, Vec3)> {
    let own = moves(ball.at);
    let margin = |going: &Going| NEAR + (going.by - own).length().max(stir);
    let most = ball.ways().map(|going| margin(&going)).fold(0.0, f32::max);
    let wide = ball.room() + most * STEPS;
    let [low, high] = solid.bounds();
    if ball.at.cmplt(low - wide).any() || ball.at.cmpgt(high + wide).any() {
        return Vec::new();
    }
    let turns = moves(ball.at + ball.half) - own;
    let ways: Vec<Going> = ball.ways().collect();
    let found = ways.iter().map(|going| {
        let by = [own, going.by];
        let way = way(by, [0.0, (going.swing - turns).length()]);
        let look = |placed: &Placed| on_way(solid, placed, margin(going), by, way);
        ball.on(solid, side, &look)
    });
    let by = |way: usize, spot: &Spot| {
        let going = ways.get(way).copied().unwrap_or_default();
        against(ball, &going, moves, spot.ends()[1])
    };
    merged(found.collect(), &by)
}

fn on_broad(view: &View, broad: &Broad, (solid, moves): (&Placed, Moves), side: Side) -> Vec<Met> {
    let known = broad.beads().chain(broad.fixed()).find_map(side);
    let fixed = broad.fixed().zip(&broad.lines);
    let fixed = fixed.filter_map(|(bead, aside)| {
        let ball = view.balls.get(index(bead))?;
        Some((bead, *aside, *ball))
    });
    let narrow = broad.wider(solid);
    let (mut met, mut aslant) = (Vec::new(), Vec::new());
    for (bead, aside, ball) in fixed.chain(broad.lines(solid, moves)) {
        let side = side(bead).or(known);
        let spots = ball_on((&ball, view.stir), (solid, moves), side);
        let (off, on): (Vec<Met>, Vec<Met>) = each_met([bead, 0], spots)
            .partition(|met| narrow && broad.covers(aside, -met.spot.normal));
        let within = aside > 0.0 && aside < 1.0;
        let sound = |met: &Met| !within || known.is_none_or(|way| way.dot(met.spot.normal) > 0.0);
        met.extend(on.into_iter().filter(sound));
        aslant.extend(off);
    }
    let corners = broad.corners(solid, moves, known).into_iter();
    met.extend(corners.map(|Corner { number, spot, by }| Met {
        bead: broad.corner(),
        over: number,
        beside: 0,
        spot,
        by,
    }));
    if met.is_empty() { aslant } else { met }
}

pub fn on_solid(view: &View, solid: &Placed, moves: Moves, side: Side) -> Vec<Met> {
    if let Some(sheet) = &view.sheet {
        let mut met = drape::on_solid((view, sheet), (solid, moves), side);
        for met in &mut met {
            let round = solid.round(met.spot.ends()[0], met.spot.normal);
            met.spot.rolls = [round, Vec3::ZERO];
        }
        return met;
    }
    let rolls = |mut met: Met| {
        let round = solid.round(met.spot.ends()[0], met.spot.normal);
        met.spot.rolls = [round, Vec3::ZERO];
        met
    };
    let mut met = Vec::new();
    if view.broads().is_empty() {
        for (bead, ball) in (0_u32..).zip(&view.balls) {
            let spots = ball_on((ball, view.stir), (solid, moves), side(bead));
            met.extend(each_met([bead, 0], spots).map(rolls));
        }
    }
    for broad in view.broads() {
        let far = |ball: &Ball| (ball.far() + moves(ball.at).length()).max(view.stir);
        let far = broad.edges.iter().map(far).fold(0.0, f32::max);
        if broad.near(solid.bounds(), (NEAR + far) * STEPS) {
            let own = on_broad(view, broad, (solid, moves), side);
            met.extend(own.into_iter().map(rolls));
        }
    }
    met
}

fn foot_on(ball: &Ball, height: Height) -> Vec<(Spot, Vec3)> {
    let ways: Vec<Vec3> = ball.ways().map(|going| going.by).collect();
    let found = ways.iter().map(|by| {
        let over = Over {
            height,
            margin: NEAR + by.length(),
            moves: &|_| *by,
        };
        let mut spots = on_ground(&ball.placed(), &over);
        let near = !spots.is_empty();
        spots.retain(|spot| ball.faces(spot.normal));
        if near && spots.is_empty() {
            spots = on_ground(&ball.skin(), &over);
        }
        let turned = spots.into_iter().map(|spot| {
            let [own, ground] = spot.ends();
            Spot::here((own + ground) * 0.5, -spot.normal, spot.gap)
        });
        turned.collect()
    });
    let by = |way: usize, _: &Spot| ways.get(way).copied().unwrap_or(Vec3::ZERO);
    merged(found.collect(), &by)
}

pub fn on_height(view: &View, height: Height) -> Vec<Met> {
    let mut met = Vec::new();
    for (bead, ball) in view.outline() {
        for (foot, ball) in (0_u32..).zip(ball.feet()) {
            met.extend(each_met([bead, foot], foot_on(&ball, height)));
        }
    }
    met
}

type Line = (u32, Ball);

fn on_sheets(one: &View, other: &View) -> Vec<[Line; 2]> {
    let sheets = other.broads();
    let far = sheets.iter().map(Broad::far).fold(0.0, f32::max);
    let on = |line: Line| {
        let (_, ball) = line;
        let bounds = ball.placed().bounds();
        let far = (NEAR + ball.far() + ball.swings() + far) * STEPS;
        let near = sheets.iter().filter(|broad| broad.near(bounds, far));
        let near: Vec<&Broad> = near.collect();
        let each = near.iter();
        let each = each.filter_map(|broad| Some((broad.comes(&ball)?, *broad)));
        let first = each.min_by(|([gap, share], _), ([other, later], _)| {
            gap.total_cmp(other).then(share.total_cmp(later))
        });
        let under = |(_, at): (u32, Vec3)| {
            let each = near.iter().map(|broad| (broad.off(at), *broad));
            each.min_by(|(a, _), (b, _)| a.total_cmp(b))
        };
        let tips: Vec<&Broad> = ball
            .ends()
            .filter_map(under)
            .map(|(_, broad)| broad)
            .collect();
        let each = first.map(|(_, broad)| broad).into_iter().chain(tips);
        let lines = each.filter_map(|broad| Some([line, beside_it(other, broad, &ball)?]));
        lines.collect::<Vec<_>>()
    };
    one.outline().flat_map(on).collect()
}

fn beside_it(view: &View, broad: &Broad, ball: &Ball) -> Option<Line> {
    let own = broad.fixed().filter_map(|bead| {
        let line = view.balls.get(index(bead))?;
        Some((bead, *line))
    });
    own.min_by(|(_, a), (_, b)| ball.apart(a).total_cmp(&ball.apart(b)))
}

fn looks(one: &View, other: &View) -> Vec<[Line; 2]> {
    if !other.broads().is_empty() {
        return on_sheets(one, other);
    }
    let line = |view: &View, bead: u32| Some((bead, *view.balls.get(index(bead))?));
    let pairs = nearest(one, other).into_iter();
    let pairs = pairs.filter_map(|(own, bead)| Some([line(one, own)?, line(other, bead)?]));
    pairs.collect()
}

fn nearest(one: &View, other: &View) -> Vec<(u32, u32)> {
    let mut row: Vec<(u32, &Ball)> = (0_u32..).zip(&other.balls).collect();
    row.sort_by(|a, b| a.1.at.x.total_cmp(&b.1.at.x).then(a.0.cmp(&b.0)));
    let long = |ball: &Ball| ball.room().x;
    let widest = other.balls.iter().map(long).fold(0.0, f32::max);
    let quickest = other.balls.iter().map(Ball::far).fold(0.0, f32::max);
    let mut pairs = Vec::new();
    for (bead, ball) in (0_u32..).zip(&one.balls) {
        let reach = long(ball) + widest + (NEAR + ball.far() + quickest) * STEPS;
        let start = row.partition_point(|(_, other)| other.at.x < ball.at.x - reach);
        let mut best: Option<(f32, u32)> = None;
        for (over, other) in row.iter().skip(start) {
            if other.at.x > ball.at.x + reach {
                break;
            }
            let far = ball.apart(other) - other.radius;
            if far < reach && best.is_none_or(|(least, _)| far < least) {
                best = Some((far, *over));
            }
        }
        pairs.extend(best.map(|(_, over)| (bead, over)));
    }
    pairs
}

pub type Sides<'a> = &'a dyn Fn([u32; 2], [u32; 2]) -> Option<Vec3>;

/// The side that one of two lines was on of the other, or that those next to them were: where one lies across another may move on from link to link.
pub fn beside(
    [bead, next]: [u32; 2],
    [over, after]: [u32; 2],
    known: &dyn Fn(u32, u32) -> Option<Vec3>,
) -> Option<Vec3> {
    if next == 0 || after == 0 {
        return None;
    }
    let near = |at: u32, by: u32| [Some(at), at.checked_sub(by), at.checked_add(by)];
    let mut each = near(bead, next)
        .into_iter()
        .flatten()
        .flat_map(|bead| near(over, after).map(|over| Some((bead, over?))));
    each.find_map(|pair| pair.and_then(|(bead, over)| known(bead, over)))
}

struct Pair {
    beads: [u32; 2],
    balls: [Ball; 2],
    looked: [bool; 2],
}

impl Pair {
    fn spots(&self, side: Option<Vec3>) -> Vec<(Spot, Vec3)> {
        let [from, to] = &self.balls;
        let faces = |spot: &Spot| from.faces(spot.normal) && to.faces(-spot.normal);
        let seen = |spot: Spot| side.map_or(spot, |side| from.crossed(to, spot, side));
        let ways = from.ways();
        let ways = ways.flat_map(|own| to.ways().map(move |next| (own, next)));
        let ways: Vec<(Going, Going)> = ways.collect();
        let found = ways.iter().map(|(own, next)| {
            let by = [own.by, next.by];
            let way = way(by, [own.swing.length(), next.swing.length()]);
            let margin = NEAR + way.by.length() + way.swing[0] + way.swing[1];
            let spots = on_way(&from.placed(), &to.placed(), margin, by, way);
            let near = !spots.is_empty();
            let mut spots: Vec<Spot> = spots.into_iter().filter(faces).map(seen).collect();
            if near && spots.is_empty() {
                spots.extend(self.sunk());
            }
            spots
        });
        let by = |way: usize, spot: &Spot| {
            let [here, there] = spot.ends();
            ways.get(way).map_or(Vec3::ZERO, |(own, next)| {
                next.at(to.along(there)) - own.at(from.along(here))
            })
        };
        merged(found.collect(), &by)
    }

    fn sunk(&self) -> Option<Spot> {
        let [from, to] = &self.balls;
        if from.is_line() && self.looked[0] {
            to.sunk(from).map(Spot::turned)
        } else if to.is_line() && self.looked[1] {
            from.sunk(to)
        } else {
            None
        }
    }
}

/// Where a ball or a line of one soft piece meets one of another.
pub fn faced([from, to]: [&Ball; 2], side: Option<Vec3>) -> Vec<(Spot, Vec3)> {
    let pair = Pair {
        beads: [0; 2],
        balls: [*from, *to],
        looked: [true; 2],
    };
    pair.spots(side)
}

fn laid([one, other]: [&View; 2], pair: &Pair) -> Vec<Pair> {
    let [bead, beside] = pair.beads;
    let [from, to] = pair.balls;
    let on = |view: &View, own: u32, ball: &Ball, looked: bool| {
        let broad = view.broad(own).filter(|_| looked);
        broad.map_or(Vec::new(), |broad| broad.for_ball(ball))
    };
    let over = on(other, bead, &from, pair.looked[0]).into_iter();
    let over = over.map(|(bead, to)| ([bead, beside], [from, to]));
    let under = on(one, beside, &to, pair.looked[1]).into_iter();
    let under = under.map(|(beside, from)| ([bead, beside], [from, to]));
    let each = over.chain(under).map(|(beads, balls)| Pair {
        beads,
        balls,
        looked: [true; 2],
    });
    each.collect()
}

fn covered([one, other]: [&View; 2], pair: &Pair, normal: Vec3) -> bool {
    let [bead, beside] = pair.beads;
    let [from, to] = &pair.balls;
    let on = |view: &View, own: u32, ball: &Ball, way: Vec3| {
        view.broad(own).is_some_and(|broad| {
            let aside = broad.aside(own);
            let covers = aside.is_some_and(|aside| broad.covers(aside, way));
            covers && broad.wider(&ball.placed())
        })
    };
    on(other, bead, from, -normal) || on(one, beside, to, normal)
}

pub fn on_soft(one: &View, other: &View, side: Sides) -> Vec<Met> {
    let mut pairs: BTreeMap<[u32; 2], Pair> = BTreeMap::new();
    let over = looks(one, other).into_iter();
    let over = over.map(|pair| (pair, [true, false]));
    let under = looks(other, one).into_iter();
    let under = under.map(|[to, from]| ([from, to], [false, true]));
    for ([(beside, from), (bead, to)], [own, on]) in over.chain(under) {
        let beads = [bead, beside];
        let pair = pairs.entry(beads).or_insert(Pair {
            beads,
            balls: [from, to],
            looked: [false; 2],
        });
        pair.looked = [pair.looked[0] || own, pair.looked[1] || on];
    }
    let meets = |pair: &Pair| {
        let [bead, beside] = pair.beads;
        let [from, to] = &pair.balls;
        let side = side([bead, to.next], [beside, from.next]);
        each_met(pair.beads, pair.spots(side))
    };
    let mut met = Vec::new();
    let mut seen = BTreeSet::new();
    for pair in pairs.into_values() {
        let before = met.len();
        let laid = laid([one, other], &pair).into_iter();
        met.extend(
            laid.filter(|pair| seen.insert(pair.beads))
                .flat_map(|pair| meets(&pair)),
        );
        let alone = met.len() == before;
        let own = meets(&pair);
        met.extend(own.filter(|met| alone || !covered([one, other], &pair, met.spot.normal)));
    }
    met
}

/// What of a soft piece is pushed at a place of its bead, `out` being the way out there: nothing beside where it is held if what meets it is `firm` and does not give way, as it may stand in that very thing, nor if it is a bendy one cut so roughly that a post would stand there.
pub fn grip(soft: &Soft, bead: u32, (at, out): (Vec3, Vec3), firm: bool) -> Option<Grip> {
    let (on, held) = soft.grasp(bead, at, out)?;
    let post = soft.rough && soft.row().is_some();
    (!held || !(firm || post)).then_some(on)
}

pub fn on_firm(soft: &Soft, met: &Met, firm: bool) -> Option<[Grip; 2]> {
    let place = (met.spot.ends()[1], -met.spot.normal);
    Some([Grip::default(), grip(soft, met.bead, place, firm)?])
}

pub fn arrives(Met { spot, by, .. }: &Met) -> bool {
    spot.gap + by.dot(spot.normal).min(0.0) < NEAR
}
