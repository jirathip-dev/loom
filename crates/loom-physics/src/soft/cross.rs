use super::layer;
use super::met::{Met, SPOTS};
use super::tile::{Sheet, Tile, round};
use super::view::{Ball, View};
use crate::meet::{STEPS, Spot};
use crate::world::index;
use glam::Vec3;

const LAYER: f32 = 0.005;
const PARALLEL: f32 = 1e-3;
const INWARD: f32 = 0.5;

struct Pass {
    along: [f32; 2],
    way: Vec3,
    off: f32,
}

fn after(line: &Ball, steps: f32) -> (Vec3, Vec3) {
    let [going, _] = line.goes;
    (line.at + going.by * steps, line.half + going.swing * steps)
}

impl Pass {
    fn of([one, other]: [&Ball; 2], steps: f32) -> Option<Self> {
        let ((from, own), (to, next)) = (after(one, steps), after(other, steps));
        let (across, off) = (own.cross(next), to - from);
        let long = across.length();
        if long <= PARALLEL * own.length() * next.length() {
            return None;
        }
        let way = across / long;
        let part = |by: Vec3| off.cross(by).dot(way) / long;
        Some(Self {
            along: [part(next), part(own)],
            way,
            off: off.dot(way),
        })
    }

    fn facing(self, way: Vec3) -> Self {
        if self.way.dot(way) >= 0.0 {
            return self;
        }
        Self {
            way: -self.way,
            off: -self.off,
            ..self
        }
    }

    fn within(&self) -> bool {
        self.along.iter().all(|along| along.abs() <= 1.0)
    }

    fn by(&self, [one, other]: [&Ball; 2]) -> Vec3 {
        let [own, next] = self.along.map(|along| along.clamp(-1.0, 1.0));
        other.goes[0].at(next) - one.goes[0].at(own)
    }
}

struct Lines<'a, 'b> {
    view: &'b View<'a>,
    sheet: &'b Sheet<'a>,
}

impl Lines<'_, '_> {
    fn first(&self) -> usize {
        self.sheet.web.held.len()
    }

    fn was_one(&self, bead: u32, other: &Self, beside: u32) -> bool {
        let ends = |lines: &Self, bead: u32| {
            let tie = index(bead).checked_sub(lines.first());
            let tie = tie.and_then(|tie| lines.sheet.web.ties.get(tie));
            tie.map_or([u32::MAX; 2], |tie| tie.ends)
        };
        let [own, those] = [ends(self, bead), ends(other, beside)];
        self.sheet.was_one(&own, other.sheet, &those)
    }

    fn bare(&self, bead: u32, out: Vec3) -> bool {
        let tie = index(bead).checked_sub(self.first());
        let Some(tie) = tie.and_then(|tie| self.sheet.web.ties.get(tie)) else {
            return false;
        };
        let [from, to] = tie.ends;
        let beside = self.sheet.round(from).iter();
        let beside = beside.filter_map(|tile| self.sheet.tiles.get(index(*tile)));
        let mut beside = beside.filter(|tile| tile.nodes.contains(&to));
        beside.all(|tile| tile.beyond(tie.ends).dot(out) > -INWARD)
    }
}

impl Tile {
    fn beyond(&self, ends: [u32; 2]) -> Vec3 {
        let (mut side, mut over) = ([Vec3::ZERO; 2], Vec3::ZERO);
        for (node, at) in self.nodes.iter().zip(self.corners) {
            match ends.iter().position(|end| end == node) {
                Some(0) => side[0] = at,
                Some(_) => side[1] = at,
                None => over = at,
            }
        }
        let along = (side[1] - side[0]).normalize_or_zero();
        (side[0] - over)
            .reject_from_normalized(along)
            .normalize_or_zero()
    }
}

fn meets(lines: [&Ball; 2], radius: f32, known: Option<Vec3>) -> Option<(Spot, Vec3)> {
    let now = Pass::of(lines, 0.0)?;
    let side = known.unwrap_or_else(|| {
        let apart = if now.off == 0.0 {
            -now.by(lines).dot(now.way)
        } else {
            now.off
        };
        now.way * apart.signum()
    });
    let now = now.facing(side);
    let closes = -now.by(lines).dot(now.way);
    let gap = now.off - radius;
    let steps = if gap > 0.0 && closes > 0.0 {
        (gap / closes).min(STEPS)
    } else {
        0.0
    };
    let then = Pass::of(lines, steps)?.facing(now.way);
    let by = then.by(lines);
    let gone = [0, 1].map(|end| {
        let along = then.along.get(end).copied().unwrap_or(0.0);
        lines
            .get(end)
            .map_or(Vec3::ZERO, |line| line.goes[0].at(along) * steps)
    });
    let (from, own) = after(lines[0], steps);
    let on = from + own * then.along[0];
    let spot = Spot {
        apart: then.off,
        until: gone,
        ..Spot::here(
            on + then.way * (then.off * 0.5),
            then.way,
            then.off - (gone[1] - gone[0]).dot(then.way) - radius,
        )
    };
    let margin = LAYER + (-by.dot(then.way)).max(0.0) * STEPS;
    (then.within() && spot.gap <= margin).then_some((spot, by))
}

fn on_ties(
    one: (&View, &Sheet),
    other: (&View, &Sheet),
    known: &dyn Fn(u32, u32) -> Option<Vec3>,
) -> Vec<Met> {
    let [first, second] = [one, other].map(|(view, sheet)| Lines { view, sheet });
    let radius = first.sheet.web.radius + second.sheet.web.radius;
    let each = (0_u32..).zip(&first.view.balls).skip(first.first());
    let mut met = Vec::new();
    for (beside, from) in each {
        let [low, high] = round(from);
        let bounds = [low - LAYER, high + LAYER];
        let near = second.sheet.balls_near(&second.view.balls, bounds);
        for (bead, to) in near.filter(|(bead, _)| index(*bead) >= second.first()) {
            if first.was_one(beside, &second, bead) {
                continue;
            }
            let spot = meets([from, to], radius, known(bead, beside));
            let spot = spot.filter(|(spot, _)| {
                first.bare(beside, spot.normal) && second.bare(bead, -spot.normal)
            });
            met.extend(spot.map(|(spot, by)| Met {
                bead,
                over: beside * SPOTS,
                beside,
                spot,
                by,
            }));
        }
    }
    met
}

/// Where two cloths meet, with their faces or where their ties cross, the first of them being the one that pushes along the way of each spot: two narrow ones, or two brims, may cross with no place of either over a triangle of the other. `known` is the side a pair kept to in the last step.
pub fn on_cloth(
    one: (&View, &Sheet),
    other: (&View, &Sheet),
    known: &dyn Fn(u32, u32) -> Option<Vec3>,
) -> Vec<Met> {
    let mut met = layer::on_cloth(one, other);
    met.extend(on_ties(one, other, known));
    met
}
