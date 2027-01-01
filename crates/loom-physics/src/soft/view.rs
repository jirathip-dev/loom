use super::ahead::{Ahead, goes};
use super::sheet::{Broad, LAID};
use super::strip::Strip;
use super::tile::{self, Sheet};
use super::{Bead, Bound, Row, Soft};
use crate::meet::{STEPS, Spot, nearest_on, rods_apart};
use crate::ray::cast;
use crate::rod::Rod;
use crate::shape::Placed;
use crate::world::{index, number};
use glam::Vec3;
use std::cell::OnceCell;

pub const NEAR: f32 = 0.02;
const FACING: f32 = 0.2;
const ENDS: f32 = 0.999;
const SQUARE: f32 = 0.5;
const DEEP: f32 = 2.0;
const BESIDE: f32 = 1.0;

/// A way that a ball or a line may go in a step: its middle, and how much further its end goes and its start less.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Going {
    pub by: Vec3,
    pub swing: Vec3,
}

impl Going {
    /// How far a place of a line goes, from -1 at its start to 1 at its end.
    pub fn at(&self, along: f32) -> Vec3 {
        self.by + self.swing * along
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub at: Vec3,
    /// From its middle to its end, if it is a line and no ball.
    pub half: Vec3,
    /// The ways it may go, which are the same twice if there is one.
    pub goes: [Going; 2],
    /// How thick it is at its start, and how much thicker at its end.
    pub radius: f32,
    pub more: f32,
    /// The only way it is met from; nothing if that is any.
    pub out: Vec3,
    /// Whether either end asks for the ground.
    pub asks: [bool; 2],
    /// Whether either end is an end of the whole thing, round which another may go.
    pub tips: [bool; 2],
}

impl Ball {
    pub fn faces(&self, way: Vec3) -> bool {
        self.out == Vec3::ZERO || self.out.dot(way) > FACING
    }

    pub fn rod(&self) -> Rod {
        Rod {
            from: self.at - self.half,
            to: self.at + self.half,
            radius: self.radius,
            more: self.more,
        }
    }

    pub fn placed(&self) -> Placed {
        Placed::Round(self.rod())
    }

    pub fn skin(&self) -> Placed {
        let at = self.at + self.out * self.radius;
        Placed::Round(Rod::even(at - self.half, at + self.half, 0.0))
    }

    /// Half the box that holds it.
    pub fn room(&self) -> Vec3 {
        self.half.abs() + self.rod().thickest()
    }

    /// What of it asks for the ground: all of a ball, and the ends of a line that are its own to ask for.
    pub fn feet(&self) -> impl Iterator<Item = Self> {
        let thick = [self.radius, self.radius + self.more];
        let ends = [-1.0, 1.0].into_iter().zip(thick).zip(self.asks);
        let ends = ends.filter(|(_, asks)| *asks);
        ends.map(|((end, radius), _)| Self {
            at: self.at + self.half * end,
            half: Vec3::ZERO,
            radius,
            more: 0.0,
            goes: self.goes.map(|going| Going {
                by: going.at(end),
                swing: Vec3::ZERO,
            }),
            ..*self
        })
    }

    /// The round ends of it with how thick they are, or all of it if it is no line.
    pub fn knobs(&self) -> impl Iterator<Item = (Vec3, f32)> {
        let ends = [(-1.0, self.radius), (1.0, self.radius + self.more)];
        let ends = ends.into_iter().take(if self.is_line() { 2 } else { 1 });
        ends.map(|(end, thick)| (self.at + self.half * end, thick))
    }

    pub fn ways(&self) -> impl Iterator<Item = Going> {
        let [own, posed] = self.goes;
        [own, posed]
            .into_iter()
            .take(if own == posed { 1 } else { 2 })
    }

    /// The furthest its middle may go.
    pub fn far(&self) -> f32 {
        let far = self.ways().map(|going| going.by.length());
        far.fold(0.0, f32::max)
    }

    /// Those of its two ends where the whole thing ends.
    pub fn ends(&self) -> impl Iterator<Item = (u32, Vec3)> {
        let ends = [(0, -1.0), (1, 1.0)].into_iter().zip(self.tips);
        let ends = ends.filter(|(_, tip)| *tip);
        ends.map(|((number, end), _)| (number, self.at + self.half * end))
    }

    /// The furthest its end may go more than its middle.
    pub fn swings(&self) -> f32 {
        let swings = self.ways().map(|going| going.swing.length());
        swings.fold(0.0, f32::max)
    }

    /// Where along it the place is that is nearest to `at`, from -1 at its start to 1 at its end.
    pub fn along(&self, at: Vec3) -> f32 {
        let rod = self.rod();
        if !rod.is_even() {
            return rod.under(at) * 2.0 - 1.0;
        }
        let along = (at - self.at).dot(self.half);
        let along = along / self.half.length_squared().max(f32::MIN_POSITIVE);
        along.clamp(-1.0, 1.0)
    }

    /// What of an even line is between two places along it.
    pub fn part(&self, [from, to]: [f32; 2]) -> Self {
        let (middle, half) = (f32::midpoint(from, to), (to - from) * 0.5);
        Self {
            at: self.at + self.half * middle,
            half: self.half * half,
            goes: self.goes.map(|going| Going {
                by: going.at(middle),
                swing: going.swing * half,
            }),
            ..*self
        }
    }

    fn thick(&self, at: Vec3) -> f32 {
        let rod = self.rod();
        rod.thick(rod.under(at))
    }

    pub fn is_line(&self) -> bool {
        self.half != Vec3::ZERO
    }

    /// How far its middle line is from that of another, less what either is thicker there than its `radius`.
    pub fn apart(&self, other: &Self) -> f32 {
        if !self.is_line() && !other.is_line() {
            return other.at.distance(self.at);
        }
        rods_apart(&self.rod(), &other.rod())
    }

    fn beside(&self, at: Vec3, way: Vec3) -> bool {
        let along = (at - self.at).dot(self.half) / self.half.length_squared();
        let [start, end] = self.tips;
        let past = (start && along < -ENDS) || (end && along > ENDS);
        self.is_line() && !past && way.dot(self.half).abs() < SQUARE * self.half.length()
    }

    /// Where two that crossed each other since the last step meet on the `side` that the other was on then. What is no thicker than a hair is soon past the middle of what it meets; round the end of a line it may go.
    pub fn crossed(&self, other: &Self, spot: Spot, side: Vec3) -> Spot {
        let [here, there] = spot.ends();
        let (own, next) = (self.thick(here), other.thick(there));
        let here = here - spot.normal * own;
        let there = there + spot.normal * next;
        let beside = self.beside(here, spot.normal) && other.beside(there, spot.normal);
        if spot.normal.dot(side) >= 0.0 || !beside {
            return spot;
        }
        let gap = -spot.gap - 2.0 * (own + next);
        let at = spot.at + spot.normal * (next - own);
        Spot::here(at, -spot.normal, gap)
    }

    /// Where a line that has sunk in behind this place of a skin is pushed out again.
    pub fn sunk(&self, line: &Self) -> Option<Spot> {
        let skin = self.at + self.out * self.radius;
        let ends = (line.at - line.half, line.at + line.half);
        let there = nearest_on(ends.0, ends.1, self.at);
        let off = there - skin;
        let deep = off.dot(self.out);
        let aside = off.distance(self.out * deep);
        let under = deep < 0.0 && deep > -DEEP * self.radius && aside < BESIDE * self.radius;
        let gap = deep - line.thick(self.at);
        (self.out != Vec3::ZERO && under)
            .then(|| Spot::here(skin + self.out * (gap * 0.5), self.out, gap))
    }

    fn held(&self, solid: &Placed, side: Vec3) -> Vec<Spot> {
        let at = self.at + self.out * self.radius;
        if self.half == Vec3::ZERO {
            return Self::held_at(at, solid, side).into_iter().collect();
        }
        let ends = [at - self.half, at, at + self.half].into_iter();
        ends.filter_map(|at| Self::held_at(at, solid, side))
            .collect()
    }

    fn held_at(at: Vec3, solid: &Placed, side: Vec3) -> Option<Spot> {
        let gap = at.dot(side) - solid.level(side);
        let from = at + side * (NEAR - gap);
        let (far, _) = cast(solid, from, -side)?;
        (far < NEAR - gap).then(|| Spot::here(at - side * (gap * 0.5), side, gap))
    }

    pub fn on(&self, solid: &Placed, side: Option<Vec3>, meet: Meet) -> Vec<Spot> {
        let mut spots = meet(&self.placed());
        if spots.is_empty() {
            return spots;
        }
        let mut skin = Vec::new();
        let side = side.or_else(|| {
            skin = meet(&self.skin());
            let clear = skin.iter().find(|spot| spot.gap > 0.0);
            clear.map(|spot| spot.normal)
        });
        let on_it = |spot: &Spot| side.is_none_or(|side| spot.normal.dot(side) > 0.0);
        spots.retain(|spot| on_it(spot) && self.faces(-spot.normal));
        if !spots.is_empty() {
            return spots;
        }
        if skin.is_empty() {
            skin = meet(&self.skin());
        }
        if !skin.iter().any(on_it)
            && let Some(side) = side
        {
            let held = self.held(solid, side);
            if !held.is_empty() {
                return held;
            }
        }
        skin
    }
}

pub type Meet<'a> = &'a dyn Fn(&Placed) -> Vec<Spot>;

pub struct View<'a> {
    soft: &'a Soft,
    dt: f32,
    broads: OnceCell<Vec<Broad>>,
    pub balls: Vec<Ball>,
    /// What it is met by besides, if it is a cloth.
    pub sheet: Option<Sheet<'a>>,
    pub stir: f32,
    pub bounds: [Vec3; 2],
}

impl<'a> View<'a> {
    pub fn of(soft: &'a Soft, ahead: &Ahead) -> Self {
        let dt = ahead.dt;
        let ball = |bead: &Bead| {
            let out = soft.out(bead);
            Ball {
                at: soft.at(&bead.on) - out * bead.radius,
                half: Vec3::ZERO,
                goes: [Going {
                    by: bead.on.blend(&soft.speeds) * dt,
                    swing: Vec3::ZERO,
                }; 2],
                radius: bead.radius,
                more: 0.0,
                out,
                asks: [true, false],
                tips: [false; 2],
            }
        };
        let rails = soft.row().into_iter().flat_map(|row| lines(soft, row, dt));
        let mut balls: Vec<Ball> = soft.beads.iter().map(ball).chain(rails).collect();
        let sheet = soft.web().map(|web| {
            let goes = goes(soft, web, ahead);
            balls = tile::balls(soft, web, &goes);
            let mut sheet = Sheet::new(web, (&soft.rest, &soft.at), &goes);
            sheet.lips = soft.lips();
            sheet.kin = soft.kin();
            sheet
        });
        let whole = soft.velocity() * dt;
        let stir = balls.iter().flat_map(Ball::ways);
        let stir = stir.map(|going| going.by.distance(whole) + going.swing.length());
        let stir = stir.fold(0.0, f32::max);
        let beside = soft.row().map_or(0.0, |row| row.beside);
        let start = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        let bounds = balls.iter().fold(start, |[low, high], ball| {
            let far = ball.ways().map(|going| going.by.abs());
            let far = far.fold(Vec3::ZERO, Vec3::max);
            let round = ball.room() + NEAR + stir + beside + far * STEPS;
            [low.min(ball.at - round), high.max(ball.at + round)]
        });
        Self {
            soft,
            dt,
            broads: OnceCell::new(),
            balls,
            sheet,
            stir,
            bounds,
        }
    }

    /// Its middle by weight.
    pub fn middle(&self) -> Vec3 {
        self.soft.centre()
    }

    /// The sheets it is made of if it is broad, found once something is near.
    pub fn broads(&self) -> &[Broad] {
        self.broads.get_or_init(|| {
            let row = self.soft.row().into_iter();
            let each = row.flat_map(|row| broads(self.soft, row, self.dt));
            each.collect()
        })
    }

    pub fn bends(&self) -> bool {
        self.soft.row().is_some()
    }

    /// The strip that it is to another bendy thing, going the first or the second of the ways it may go.
    pub fn strip(&self, way: usize) -> Strip {
        let own = self.soft.row();
        own.map_or_else(Strip::default, |row| {
            let goes = |on: &Bound, held: bool| {
                let [own, posed] = self.soft.ways((on, held), self.dt);
                if way > 0 { posed } else { own }
            };
            Strip::of(self.soft, row, &goes)
        })
    }

    /// Each of its lines with its number, and its edges if it is broad and those are none of them.
    pub fn outline(&self) -> impl Iterator<Item = (u32, Ball)> {
        let brinks = self.broads().iter().flat_map(Broad::brinks);
        let own = (0_u32..).zip(self.balls.iter().copied());
        own.chain(brinks.map(|(bead, _, ball)| (bead, ball)))
    }

    /// Whether any of it is within `reach` of `at`.
    pub fn reaches(&self, at: Vec3, reach: f32) -> bool {
        let off = |ball: &Ball| ball.rod().off(at);
        let sheets = self.broads().iter().map(|broad| broad.off(at));
        let mut each = self.balls.iter().map(off).chain(sheets);
        each.any(|off| off <= reach)
    }

    /// The sheet that one of its lines or edges lies in, if it is broad there.
    pub fn broad(&self, bead: u32) -> Option<&Broad> {
        let first = self.broads().first()?.bead;
        if let Some(laid) = bead.checked_sub(first) {
            return self.broads().get(index(laid / LAID));
        }
        let after = self.broads().partition_point(|broad| broad.own <= bead);
        self.broads().get(after.checked_sub(1)?)
    }

    /// Those of its balls that are near a solid where both are now, and the lines laid for it across what is broad.
    pub fn near(&self, solid: &Placed) -> impl Iterator<Item = Ball> {
        let [low, high] = solid.bounds();
        let near = move |ball: &&Ball| {
            let round = ball.room() + NEAR;
            ball.at.cmpge(low - round).all() && ball.at.cmple(high + round).all()
        };
        let fixed = self.balls.iter().filter(near).copied();
        let broads = self
            .broads()
            .iter()
            .filter(move |broad| broad.near([low, high], NEAR));
        let laid = broads.flat_map(|broad| broad.lines(solid, &|_| Vec3::ZERO));
        fixed.chain(laid.map(|(.., ball)| ball))
    }

    /// Whether one of `points`, each as thick as it is told, is no more than a hair from a triangle of it, if it is a cloth.
    pub fn covers(&self, mut points: impl Iterator<Item = (Vec3, f32)>) -> bool {
        let sheet = self.sheet.as_ref();
        sheet.is_some_and(|sheet| points.any(|(at, thick)| sheet.lies_by(at, thick + NEAR)))
    }

    /// Whether the two are no more than a hair apart.
    pub fn touches(&self, other: &Self) -> bool {
        let on = |one: &Self, other: &Self| {
            other.balls.iter().any(|ball| {
                let apart = |own: Ball| own.apart(ball) - own.radius - ball.radius;
                one.near(&ball.placed()).any(|own| apart(own) <= NEAR)
            })
        };
        on(self, other)
            || (!other.broads().is_empty() && on(other, self))
            || self.covers(other.balls.iter().flat_map(Ball::knobs))
            || other.covers(self.balls.iter().flat_map(Ball::knobs))
    }
}

fn line(soft: &Soft, [from, to]: [&Bound; 2], thick: [f32; 2], (cut, dt): (usize, f32)) -> Ball {
    let row = soft.row();
    let last = row.is_none_or(|row| cut + 2 >= row.cuts.len());
    let held = [cut, cut + 1].map(|cut| {
        let holds = |place: usize| soft.holds(place);
        row.is_some_and(|row| row.keeps(cut, &holds))
    });
    let [start, end] = [(from, held[0]), (to, held[1])].map(|end| soft.ways(end, dt));
    let going = |(first, last): (Vec3, Vec3)| Going {
        by: (first + last) * 0.5,
        swing: (last - first) * 0.5,
    };
    let [from, to] = [from, to].map(|end| soft.at(end));
    Ball {
        at: (from + to) * 0.5,
        half: (to - from) * 0.5,
        goes: [going((start[0], end[0])), going((start[1], end[1]))],
        radius: thick[0],
        more: thick[1] - thick[0],
        out: Vec3::ZERO,
        asks: [!held[0], last && !held[1]],
        tips: [cut == 0, last],
    }
}

fn lines(soft: &Soft, row: &Row, dt: f32) -> impl Iterator<Item = Ball> {
    (0_u32..).map_while(move |at| {
        let cut = index(at / row.rails.max(1));
        let ends = row.rail(at)?;
        Some(Ball {
            ..line(
                soft,
                ends.map(|end| &end.core),
                ends.map(|end| end.radius),
                (cut, dt),
            )
        })
    })
}

fn broads(soft: &Soft, row: &Row, dt: f32) -> impl Iterator<Item = Broad> {
    let pairs = row.edges.iter().zip(row.edges.iter().skip(1));
    pairs
        .enumerate()
        .filter_map(move |(cut, ([one, other], [beside, across]))| {
            let ends = row.rail(number(cut) * row.rails)?;
            let thick = ends.map(|end| end.radius);
            let edge = |ends: [&Bound; 2]| line(soft, ends, thick, (cut, dt));
            Some(Broad {
                bead: row.laid(cut),
                own: number(cut) * row.rails,
                edges: [edge([one, beside]), edge([other, across])],
                lines: row.asides.clone(),
            })
        })
}

/// The box in which a soft piece that lies still is met.
pub fn bounds(soft: &Soft) -> [Vec3; 2] {
    View::of(soft, &Ahead::default()).bounds
}
