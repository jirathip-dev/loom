use super::met::{Met, Moves, SPOTS, Side, Sides, ball_on, each_met, faced};
use super::tile::{Near, Sheet, Tile, mixed, round};
use super::view::{Ball, NEAR, View};
use crate::meet::{STEPS, Spot};
use crate::shape::Placed;
use crate::world::{index, number};
use glam::Vec3;
use std::collections::BTreeMap;

const BRINK: f32 = 0.9;
const WITHIN: f32 = 0.02;
const RIM: f32 = 0.001;
const OUTWARD: f32 = 0.2;
const INSIDE: f32 = 0.0005;
const SPREAD: f32 = 0.7;
const SOON: f32 = 0.05;
const ASIDE: f32 = 0.1;
const CUT: f32 = -0.999;

fn wider([low, high]: [Vec3; 2], by: f32) -> [Vec3; 2] {
    [low - by, high + by]
}

fn brink(ball: &Ball, at: Vec3) -> bool {
    ball.is_line() && ball.along(at).abs() > BRINK
}

fn parts(ball: &Ball, solid: &Placed) -> [Ball; 2] {
    let long = ball.half.length();
    let way = ball.half / long.max(f32::MIN_POSITIVE);
    let [low, high] = [-solid.level(-way), solid.level(way)].map(|on| on - ball.at.dot(way));
    let middle = f32::midpoint(low, high) / long;
    let narrow = ball.is_line() && high - low < long;
    if !narrow || middle.abs() < ASIDE || middle.abs() > BRINK {
        return [*ball, ball.part([0.0; 2])];
    }
    let end = middle.signum();
    let next = 2.0 * middle - end;
    [[end, next], [next, -end]].map(|ends| ball.part(ends))
}

fn within(solid: &Placed, at: Vec3) -> bool {
    match solid {
        Placed::Round(rod) => rod.off(at) <= INSIDE,
        Placed::Hull(hull) => hull.faces.iter().all(|face| {
            let corner = face.corners.first().copied().unwrap_or(at);
            (at - corner).dot(face.normal) <= INSIDE
        }),
    }
}

fn soon(Met { spot, by, .. }: &Met) -> (Vec3, f32) {
    let closes = (-by.dot(spot.normal)).max(f32::MIN_POSITIVE);
    (spot.ends()[1], spot.gap.max(0.0) / closes)
}

fn covered(view: &View, met: &Met, held: &[(Vec3, f32)]) -> bool {
    let ball = view.balls.get(index(met.bead));
    let far = ball.map_or(0.0, |ball| ball.half.length() * (1.0 - BRINK) * 2.0);
    let (at, then) = soon(met);
    let on = |(on, first): &(Vec3, f32)| on.distance(at) < far && *first <= then + SOON;
    held.iter().any(on)
}

struct Point {
    at: Vec3,
    thick: f32,
    by: Vec3,
}

impl Point {
    fn on(&self, (tile, radius): (&Tile, f32), out: Vec3) -> Option<(Near, Spot)> {
        let far = self.thick + radius;
        let first = tile.under((self.at, self.by, far), out)?;
        let near = if first.on(RIM) {
            first
        } else {
            tile.under((self.at, self.by, 0.0), out)?
        };
        let gap = near.gap - far;
        let margin = NEAR + (-near.by.dot(out)).max(0.0) * STEPS;
        let spot = Spot::here(self.at + out * (self.thick + gap * 0.5), out, gap);
        (near.on(RIM) && gap <= margin).then_some((near, spot))
    }
}

fn tip(point: &Point, solid: &Placed, on: (&Tile, f32)) -> Option<Spot> {
    let side = on.0.side(point.at);
    let Placed::Hull(hull) = solid else {
        return Some(point.on(on, side)?.1);
    };
    if on.0.off(hull.centre, side) > 0.0 {
        return Some(point.on(on, side)?.1);
    }
    let (near, spot) = point.on(on, -side)?;
    within(solid, point.at - side * near.gap).then_some(spot)
}

/// Where a cloth is met by a part of a hard piece: at its places and lines as anything is, and between them by what is pointed or small.
pub fn on_solid(
    (view, sheet): (&View, &Sheet),
    (solid, moves): (&Placed, Moves),
    side: Side,
) -> Vec<Met> {
    let bounds = solid.bounds();
    let points = solid.points();
    let goes = points.iter().map(|(at, _)| moves(*at).length());
    let far = goes.fold(0.0, f32::max);
    let bounds = wider(bounds, (NEAR + far) * STEPS + view.stir);
    let (mut met, mut last) = (Vec::new(), Vec::new());
    for (bead, ball) in sheet.balls_near(&view.balls, bounds) {
        let spots_of = |ball: &Ball| ball_on((ball, 0.0), (solid, moves), side(bead));
        let [part, rest] = parts(ball, solid);
        let cut = |(spot, _): &(Spot, Vec3)| rest.along(spot.ends()[1]) > CUT;
        let mut spots = spots_of(&part);
        if rest.is_line() {
            spots.extend(spots_of(&rest).into_iter().filter(cut));
        }
        let own = each_met([bead, 0], spots);
        let (off, on): (Vec<Met>, Vec<Met>) = own.partition(|met| brink(ball, met.spot.ends()[1]));
        met.extend(on);
        last.extend(off);
    }
    let lines = met.len();
    let radius = sheet.web.radius;
    for ((at, thick), number) in points.into_iter().zip(0_u32..) {
        let by = moves(at).abs() * STEPS;
        let round = [at - by, at + by];
        for tile in sheet.tiles_near(wider(round, thick + radius + NEAR)) {
            let point = Point {
                at,
                thick,
                by: moves(at),
            };
            let spot = tip(&point, solid, (tile, radius));
            let own = spot.map(|spot| (spot, mixed(tile.goes, [1.0 / 3.0; 3]) - moves(at)));
            met.extend(each_met([tile.bead, number], own.into_iter().collect()));
        }
    }
    let held: Vec<(Vec3, f32)> = met.iter().skip(lines).map(soon).collect();
    met.extend(last.into_iter().filter(|met| !covered(view, met, &held)));
    met
}

#[derive(Default)]
struct Skin {
    near: Vec<(f32, u32)>,
}

impl Skin {
    fn find(&self, (at, by): (Vec3, Vec3), balls: &[Ball]) -> Option<(u32, Spot, Vec3)> {
        let first = self.near.iter();
        let (least, bead) = *first.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
        let nearest = balls.get(index(bead))?;
        let wide = nearest.radius * SPREAD;
        let wide = wide * wide;
        let (mut all, mut on, mut out, mut goes) = (0.0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
        for (far, bead) in &self.near {
            let share = (1.0 - (far - least) / wide).max(0.0);
            let share = share * share;
            let Some(ball) = balls.get(index(*bead)).filter(|_| share > 0.0) else {
                continue;
            };
            if ball.out.dot(nearest.out) > 0.0 {
                all += share;
                on += (outside(ball) - at) * share;
                out += ball.out * share;
                goes += ball.goes[0].by * share;
            }
        }
        let out = out.try_normalize()?;
        let gap = -on.dot(out) / all;
        let by = by - goes / all;
        let deep = gap < -nearest.radius;
        (!deep).then(|| (bead, Spot::here(at - out * (gap * 0.5), out, gap), by))
    }
}

fn outside(ball: &Ball) -> Vec3 {
    ball.at + ball.out * ball.radius
}

fn poked((beside, from): (u32, &Ball), middle: Vec3, (tile, radius): (&Tile, f32)) -> Option<Met> {
    let at = outside(from);
    let way = from.out.dot(tile.way);
    let out = if way.abs() < OUTWARD {
        let side = tile.side(at);
        (tile.off(middle, side) > 0.0).then_some(side)?
    } else {
        tile.way * way.signum()
    };
    let near = tile.under((at, from.goes[0].by, radius), out)?;
    let gap = near.gap - radius;
    let margin = NEAR + (-near.by.dot(out)).max(0.0) * STEPS;
    (near.on(WITHIN) && gap <= margin && gap > -from.radius).then(|| Met {
        bead: tile.bead,
        over: beside * SPOTS,
        beside,
        spot: Spot::here(at + out * (gap * 0.5), out, gap),
        by: near.by,
    })
}

fn on_stuffed((view, sheet): (&View, &Sheet), other: &View) -> Vec<Met> {
    let radius = sheet.web.radius;
    let count = sheet.web.held.len();
    let mut skins: BTreeMap<u32, Skin> = BTreeMap::new();
    let mut best: BTreeMap<[u32; 2], Met> = BTreeMap::new();
    let middle = other.middle();
    let held = |tile: &Tile| tile.nodes.iter().all(|node| sheet.web.holds(*node));
    for (beside, from) in (0_u32..).zip(&other.balls) {
        let goes = from.goes[0].by;
        let at = outside(from);
        let far = goes.abs() * STEPS + from.radius + NEAR + radius;
        let bounds = [at - far, at + far];
        for (bead, to) in sheet.balls_near(&view.balls, bounds) {
            if index(bead) < count {
                let near = &mut skins.entry(bead).or_default().near;
                near.push((to.at.distance_squared(at), beside));
            }
        }
        for tile in sheet.tiles_near(bounds) {
            let met = poked((beside, from), middle, (tile, radius));
            let key = [tile.bead, if held(tile) { beside + 1 } else { 0 }];
            let nearer = |met: &Met| {
                let known = best.get(&key);
                known.is_none_or(|known| met.spot.gap < known.spot.gap)
            };
            if let Some(met) = met.filter(nearer) {
                best.insert(key, met);
            }
        }
    }
    let places = skins.into_iter().filter_map(|(bead, skin)| {
        let ball = view.balls.get(index(bead))?;
        let by = ball.goes[0].by;
        let (beside, spot, by) = skin.find((ball.at, by), &other.balls)?;
        let gap = spot.gap - radius;
        let margin = NEAR + (-by.dot(spot.normal)).max(0.0) * STEPS;
        (gap <= margin).then(|| Met {
            bead,
            over: beside * SPOTS,
            beside,
            spot: Spot::here(
                ball.at - spot.normal * (radius + gap * 0.5),
                spot.normal,
                gap,
            ),
            by,
        })
    });
    places.chain(best.into_values()).collect()
}

/// Where a cloth is met by another soft piece that is none: each part of it by what is nearest.
pub fn on_soft((view, sheet): (&View, &Sheet), other: &View, side: Sides) -> Vec<Met> {
    if other
        .balls
        .first()
        .is_some_and(|ball| ball.out != Vec3::ZERO)
    {
        return on_stuffed((view, sheet), other);
    }
    let mut best: BTreeMap<(bool, u32), (f32, Vec<Met>)> = BTreeMap::new();
    let mut add = |(bead, to): (u32, &Ball), (beside, from): (u32, &Ball)| {
        let known = side([bead, 1], [beside, 1]);
        let met = each_met([bead, beside], faced([from, to], known));
        let (off, on): (Vec<Met>, Vec<Met>) = met.partition(|met| brink(to, met.spot.ends()[1]));
        for (key, met) in [((false, bead), on), ((true, bead), off)] {
            let gaps = met.iter().map(|met| met.spot.gap);
            let least = gaps.fold(f32::MAX, f32::min);
            let known = best.get(&key);
            if !met.is_empty() && known.is_none_or(|(gap, _)| *gap > least) {
                best.insert(key, (least, met));
            }
        }
    };
    let radius = sheet.web.radius;
    let mut met = Vec::new();
    for (beside, from) in other.outline() {
        let bounds = wider(round(&from), NEAR * STEPS + radius);
        for (bead, to) in sheet.balls_near(&view.balls, bounds) {
            add((bead, to), (beside, &from));
        }
        met.extend(pricked(sheet, (beside, &from)));
    }
    let count = number(sheet.web.held.len());
    for broad in other.broads() {
        let far = (NEAR + broad.far()) * STEPS + radius;
        let near = sheet.balls_near(&view.balls, wider(broad.bounds(), far));
        for (bead, to) in near.filter(|(bead, _)| *bead < count) {
            for (beside, from) in broad.for_ball(to) {
                add((bead, to), (beside, &from));
            }
        }
    }
    let held: Vec<(Vec3, f32)> = met.iter().map(soon).collect();
    for ((last, _), (_, own)) in best {
        let own = own.into_iter();
        met.extend(own.filter(|met| !last || !covered(view, met, &held)));
    }
    met
}

fn pricked(sheet: &Sheet, (beside, from): (u32, &Ball)) -> Vec<Met> {
    let radius = sheet.web.radius;
    let mut met = Vec::new();
    for ((at, thick), number) in from.knobs().zip(0_u32..) {
        let end = if number == 0 { -1.0 } else { 1.0 };
        let far = from.ways().map(|going| going.at(end).abs());
        let far = far.fold(Vec3::ZERO, Vec3::max) * STEPS + thick + radius + NEAR;
        for tile in sheet.tiles_near([at - far, at + far]) {
            let ways = from.ways().filter_map(|going| {
                let by = going.at(end);
                let point = Point { at, thick, by };
                let (near, spot) = point.on((tile, radius), tile.side(at))?;
                Some((near.by, spot))
            });
            let soonest = |(by, spot): &(Vec3, Spot)| spot.gap + by.dot(spot.normal) * STEPS;
            let first = ways.min_by(|a, b| soonest(a).total_cmp(&soonest(b)));
            met.extend(first.map(|(by, spot)| Met {
                bead: tile.bead,
                over: beside * SPOTS + number,
                beside,
                spot,
                by,
            }));
        }
    }
    met
}
