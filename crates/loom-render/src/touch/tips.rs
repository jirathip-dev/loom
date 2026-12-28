use super::near::On;
use super::triangle::{Share, over};
use crate::coat::LEAST_GROWTH;
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

const WHOLE: [Share; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];

type Key = (usize, usize, u64, u64);
type Stand = (usize, usize, u64);
type Face = [usize; 3];
type Upright = (Point, Point, Side);

/// A corner of the tips: the place of the skin it stands on, as shares of three vertices, and how much of a full fibre it is over it.
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    pub of: Face,
    pub share: Share,
    pub grown: f64,
}

/// The skin under a triangle of the tips: a triangle, and the place on it under each corner.
#[derive(Clone, Copy, Debug)]
pub struct Under {
    home: usize,
    shares: [Share; 3],
}

/// The surface that the tips make over a skin, whose first corners are over the vertices.
#[derive(Clone, Debug, Default)]
pub struct Tips {
    pub corners: Vec<Tip>,
    pub faces: Vec<Face>,
    /// Nothing where its triangles are those of the skin.
    pub under: Vec<Under>,
}

#[derive(Clone, Copy, Debug)]
struct Point {
    tip: Tip,
    key: Key,
    part: f64,
    share: Share,
}

#[derive(Clone, Copy, Debug)]
struct Side {
    face: usize,
    turn: usize,
    back: bool,
    ends: [usize; 2],
    places: [usize; 2],
    shares: [Share; 2],
    grown: [f64; 2],
}

#[derive(Clone, Copy, Debug)]
struct Stop {
    part: f64,
    same: Option<f64>,
}

struct Growing {
    tips: Tips,
    known: BTreeMap<Key, usize>,
    edges: BTreeMap<(Key, Key), Vec<Upright>>,
}

impl Under {
    /// The place of the skin under one of the tips.
    pub fn at(&self, share: Share) -> On {
        let corners = self.shares.map(|[u, v]| DVec3::new(u, v, 0.0));
        let at = over(&corners, share);
        On {
            triangle: self.home,
            share: [at.x, at.y],
        }
    }
}

fn grows(raw: f64) -> bool {
    raw >= f64::from(LEAST_GROWTH)
}

fn between(from: Share, to: Share, part: f64) -> Share {
    DVec2::from(from).lerp(to.into(), part).to_array()
}

fn mixed(raw: [f64; 3], [second, third]: Share) -> f64 {
    DVec3::from(raw).dot(DVec3::new(1.0 - second - third, second, third))
}

impl Side {
    fn raw(&self, part: f64) -> f64 {
        let [low, high] = self.grown;
        low + (high - low) * part
    }

    fn cut(&self) -> Option<f64> {
        let [low, high] = self.grown;
        let part = (f64::from(LEAST_GROWTH) - low) / (high - low);
        (grows(low) != grows(high)).then_some(part)
    }

    fn crosses(&self, other: &Self) -> Option<Stop> {
        let [low, high] = [0.0, 1.0].map(|part| self.raw(part) - other.raw(part));
        let part = low / (low - high);
        let same = self.raw(part);
        (low * high < 0.0 && grows(same)).then_some(Stop {
            part,
            same: Some(same),
        })
    }

    fn point(&self, part: f64, grown: f64) -> Point {
        let ([low, high], [from, to]) = (self.ends, self.places);
        let (of, place, along) = if part <= 0.0 {
            ([low; 3], [from; 2], 0.0)
        } else if part >= 1.0 {
            ([high; 3], [to; 2], 0.0)
        } else {
            ([low, high, high], [from, to], part)
        };
        let share = [along, 0.0];
        let [from, to] = self.shares;
        Point {
            tip: Tip { of, share, grown },
            key: (place[0], place[1], along.to_bits(), grown.to_bits()),
            part,
            share: between(from, to, part),
        }
    }

    fn around(&self, stop: &Stop) -> [Point; 2] {
        let cut = self.cut();
        let [low, high] = self.grown.map(grows);
        let least = f64::from(LEAST_GROWTH);
        let tall = |up: bool, raw: f64| if up { raw.max(least) } else { 0.0 };
        let grown = match cut {
            Some(cut) if cut.total_cmp(&stop.part).is_eq() => [tall(low, least), tall(high, least)],
            Some(cut) => {
                let up = if stop.part < cut { low } else { high };
                [tall(up, stop.same.unwrap_or(self.raw(stop.part))); 2]
            }
            None => [tall(low, stop.same.unwrap_or(self.raw(stop.part))); 2],
        };
        grown.map(|grown| self.point(stop.part, grown))
    }

    fn points(&self, stops: &[Stop]) -> Vec<Point> {
        let [low, high] = self.grown.map(|raw| if grows(raw) { raw } else { 0.0 });
        let mut points = vec![self.point(0.0, low)];
        points.extend(stops.iter().flat_map(|stop| self.around(stop)));
        points.push(self.point(1.0, high));
        points
    }
}

fn stops(pair: &Pair) -> Vec<Stop> {
    let cuts = pair.iter().flatten().filter_map(Side::cut);
    let cuts = cuts.map(|part| Stop { part, same: None });
    let mut stops: Vec<Stop> = cuts.collect();
    if let [Some(one), Some(other)] = pair {
        stops.extend(one.crosses(other));
    }
    stops.sort_by(|one, other| one.part.total_cmp(&other.part));
    stops.dedup_by(|next, last| next.part.total_cmp(&last.part).is_eq());
    stops
}

fn flipped<T>([one, other]: [T; 2], back: bool) -> [T; 2] {
    if back { [other, one] } else { [one, other] }
}

type Pair = [Option<Side>; 2];

fn seams(faces: &[Face], places: &[usize], growth: &[f32]) -> Vec<Pair> {
    let mut edges: BTreeMap<[usize; 2], [Vec<Side>; 2]> = BTreeMap::new();
    let place = |corner: usize| places.get(corner).copied().unwrap_or_default();
    let grown = |corner: usize| f64::from(growth.get(corner).copied().unwrap_or_default());
    for (face, [a, b, c]) in faces.iter().copied().enumerate() {
        let [o, u, v] = WHOLE;
        let own = [([a, b], [o, u]), ([b, c], [u, v]), ([c, a], [v, o])];
        for (turn, (ends, shares)) in own.into_iter().enumerate() {
            let [from, to] = ends.map(place);
            let back = from >= to;
            let ends = flipped(ends, back);
            let places = flipped([from, to], back);
            let [up, down] = edges.entry(places).or_default();
            let sides = if back { down } else { up };
            sides.push(Side {
                face,
                turn,
                back,
                ends,
                places,
                shares: flipped(shares, back),
                grown: ends.map(grown),
            });
        }
    }
    let pairs = edges.into_values().flat_map(|[up, down]| {
        let count = up.len().max(down.len());
        (0..count).map(move |i| [&up, &down].map(|sides| sides.get(i).copied()))
    });
    pairs.collect()
}

fn outlined(outlines: &mut [[Vec<Point>; 3]], side: &Side, stops: &[Stop]) {
    let mut points = side.points(stops);
    if side.back {
        points.reverse();
    }
    points.pop();
    let own = outlines.get_mut(side.face);
    if let Some(own) = own.and_then(|own| own.get_mut(side.turn)) {
        *own = points;
    }
}

fn joined(edges: &[Vec<Point>; 3]) -> Vec<Point> {
    let mut outline = edges.concat();
    outline.dedup_by_key(|point| point.key);
    let ends = outline.first().zip(outline.last());
    if outline.len() > 1 && ends.is_some_and(|(one, last)| one.key == last.key) {
        outline.pop();
    }
    outline
}

impl Growing {
    fn corner(&mut self, point: &Point) -> usize {
        let corners = &mut self.tips.corners;
        *self.known.entry(point.key).or_insert_with(|| {
            corners.push(point.tip);
            corners.len() - 1
        })
    }

    fn face(&mut self, home: usize, corners: [(&Point, Share); 3]) {
        let [a, b, c] = corners.map(|(point, _)| point.key);
        if a == b || b == c || c == a {
            return;
        }
        let face = corners.map(|(point, _)| self.corner(point));
        self.tips.faces.push(face);
        let shares = corners.map(|(_, share)| share);
        self.tips.under.push(Under { home, shares });
    }

    fn strip(&mut self, sides: [&Side; 2], [one, other]: [[Point; 2]; 2]) {
        let tall = |of: &[Point; 2]| of.iter().map(|point| point.tip.grown).sum::<f64>();
        let [own, there] = sides;
        let home = if tall(&one) < tall(&other) {
            there
        } else {
            own
        };
        let [from, to] = home.shares;
        let on = |point| {
            let Point { part, .. } = point;
            (point, between(from, to, part))
        };
        let [[a, b], [c, d]] = [one, other];
        for corners in [[b, a, c], [b, c, d]] {
            let [a, b, c] = corners.map(on);
            self.face(home.face, [(&a.0, a.1), (&b.0, b.1), (&c.0, c.1)]);
        }
        for (from, to) in [(a, c), (d, b)] {
            self.upright(from, to, home);
        }
    }

    fn upright(&mut self, from: Point, to: Point, home: &Side) {
        if from.key == to.key {
            return;
        }
        let back = self.edges.get_mut(&(to.key, from.key));
        if back.and_then(Vec::pop).is_none() {
            let own = self.edges.entry((from.key, to.key)).or_default();
            own.push((from, to, *home));
        }
    }

    fn close(&mut self) {
        let mut stands: BTreeMap<Stand, Vec<Upright>> = BTreeMap::new();
        for upright in std::mem::take(&mut self.edges).into_values().flatten() {
            let (from, ..) = &upright;
            let (low, high, along, _) = from.key;
            stands.entry((low, high, along)).or_default().push(upright);
        }
        for mut stand in stands.into_values() {
            let ends = |(from, to, _): &Upright| {
                if from.tip.grown <= to.tip.grown {
                    (*from, *to)
                } else {
                    (*to, *from)
                }
            };
            let low = |of: &Upright| ends(of).0.tip.grown;
            stand.sort_by(|one, other| low(one).total_cmp(&low(other)));
            let mut run: Option<(Point, f64)> = None;
            for upright in &stand {
                let (foot, head) = ends(upright);
                let before = run.filter(|(_, top)| foot.tip.grown <= *top);
                let (foot, top) = before.unwrap_or((foot, head.tip.grown));
                run = Some((foot, top.max(head.tip.grown)));
                let (from, to, home) = upright;
                let [low, high] = home.shares;
                let on = between(low, high, from.part);
                self.face(home.face, [(to, on), (from, on), (&foot, on)]);
            }
        }
    }

    fn fan(&mut self, home: usize, points: &[Point], middle: impl Fn(Share) -> Tip) {
        let ring = || points.iter().zip(points.iter().cycle().skip(1));
        if let [a, b, c] = points {
            return self.face(home, [a, b, c].map(|point| (point, point.share)));
        }
        if points.len() < 3 {
            return;
        }
        let count: f64 = points.iter().map(|_| 1.0).sum();
        let sum: DVec2 = points.iter().map(|point| DVec2::from(point.share)).sum();
        let share = (sum / count).to_array();
        let tip = middle(share);
        let middle = Point {
            tip,
            key: (usize::MAX, self.tips.corners.len(), 0, 0),
            part: 0.0,
            share,
        };
        for (from, to) in ring() {
            self.face(home, [&middle, from, to].map(|point| (point, point.share)));
        }
    }

    fn split(&mut self, home: usize, of: Face, raw: [f64; 3], outline: &[Point]) {
        let up = |point: &Point| point.tip.grown > 0.0;
        let turn = outline.iter().zip(outline.iter().cycle().skip(1));
        let first = turn
            .into_iter()
            .position(|(one, next)| !up(one) && up(next));
        let mut points = outline.to_vec();
        points.rotate_left(first.map_or(0, |at| (at + 1) % outline.len()));
        let (tall, bare): (Vec<Point>, Vec<Point>) = points.iter().copied().partition(up);
        let least = f64::from(LEAST_GROWTH);
        let tip = |share: Share, grown: f64| Tip { of, share, grown };
        self.fan(home, &tall, |share| {
            tip(share, mixed(raw, share).max(least))
        });
        self.fan(home, &bare, |share| tip(share, 0.0));
        let ends = |of: &[Point]| of.first().copied().zip(of.last().copied());
        if let Some(((a, b), (c, d))) = ends(&tall).zip(ends(&bare)) {
            for corners in [[a, b, c], [a, c, d]] {
                self.face(home, corners.each_ref().map(|point| (point, point.share)));
            }
        }
    }
}

fn whole(places: &[usize], growth: &[f32]) -> Growing {
    let over = |vertex: usize| {
        let raw = f64::from(growth.get(vertex).copied().unwrap_or_default());
        Tip {
            of: [vertex; 3],
            share: [0.0; 2],
            grown: if grows(raw) { raw } else { 0.0 },
        }
    };
    let corners: Vec<Tip> = (0..places.len()).map(over).collect();
    let known = corners.iter().zip(places).enumerate().rev();
    let known = known.map(|(at, (tip, place))| ((*place, *place, 0, tip.grown.to_bits()), at));
    Growing {
        known: known.collect(),
        tips: Tips {
            corners,
            ..Tips::default()
        },
        edges: BTreeMap::new(),
    }
}

/// The tips over `faces`, where `places` tells which vertices are in one place and `growth` how tall the fibres are at each. A place has the height that is mixed from its triangle's corners, or none if that is too short to grow, as for `Coat::roots`. Where the heights step, along a seam or over a triangle, an upright wall closes them. It goes no lower than the lowest of the heights that meet there.
pub fn tips(faces: &[Face], places: &[usize], growth: &[f32]) -> Tips {
    let mut growing = whole(places, growth);
    let mut outlines = vec![[const { Vec::new() }; 3]; faces.len()];
    for pair in seams(faces, places, growth) {
        let stops = stops(&pair);
        for side in pair.iter().flatten() {
            outlined(&mut outlines, side, &stops);
        }
        if let [Some(one), Some(other)] = &pair {
            let [own, there] = [one, other].map(|side| side.points(&stops));
            let (own, there) = (own.as_chunks().0, there.as_chunks().0);
            for (own, there) in own.iter().zip(there) {
                growing.strip([one, other], [*own, *there]);
            }
        }
    }
    growing.close();
    let of = |corner: usize| f64::from(growth.get(corner).copied().unwrap_or_default());
    let mut plain = growing.tips.faces.is_empty();
    for (home, (face, outline)) in faces.iter().zip(&outlines).enumerate() {
        let outline = joined(outline);
        if outline.len() > 3 {
            plain = false;
            growing.split(home, *face, face.map(of), &outline);
        } else {
            growing.tips.faces.push(*face);
            growing.tips.under.push(Under {
                home,
                shares: WHOLE,
            });
        }
    }
    if plain {
        growing.tips.under.clear();
    }
    growing.tips
}
