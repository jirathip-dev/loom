use crate::meet::{Spot, fewest};
use crate::rod::Rod;
use crate::shape::{Face, Hull, Placed};
use glam::{Vec2, Vec3};

/// How far to each side the ground is asked for, to tell how it slopes.
pub const STEP: f32 = 0.05;
const SLOW: f32 = 0.02;
const STRIDE: f32 = 0.1;
const FURTHEST: f32 = 10.0;
const HALVINGS: u8 = 10;
const LIFT: f32 = 0.01;
const SLIDES: usize = 6;
/// Ground whose way out goes up by less is a wall.
pub const STEEP: f32 = 0.7;
const OWN: f32 = 1e-3;
const ALIKE: f32 = 0.98;
const PROBE: f32 = 0.2;
const ROUND: [Vec2; 8] = [
    Vec2::new(1.0, 0.0),
    Vec2::new(0.707, 0.707),
    Vec2::new(0.0, 1.0),
    Vec2::new(-0.707, 0.707),
    Vec2::new(-1.0, 0.0),
    Vec2::new(-0.707, -0.707),
    Vec2::new(0.0, -1.0),
    Vec2::new(0.707, -0.707),
];

pub type Height<'a> = &'a dyn Fn(Vec2) -> f32;

pub fn upward(height: Height, at: Vec3) -> Option<Vec3> {
    let here = Vec2::new(at.x, at.z);
    let slope = |way: Vec2| height(here + way * STEP) - height(here - way * STEP);
    let normal = Vec3::new(-slope(Vec2::X), 2.0 * STEP, -slope(Vec2::Y));
    normal.is_finite().then(|| normal.normalize())
}

fn spot(height: Height, middle: Vec3, at: Vec3, margin: f32) -> Option<Spot> {
    let over = at.y - height(Vec2::new(at.x, at.z));
    if !over.is_finite() || over > margin * 4.0 {
        return None;
    }
    let inward = Path {
        from: middle,
        to: at,
    };
    let deep = (over < -STEP).then(|| rise(height, &inward)).flatten();
    let (up, gap) = match deep {
        Some(hit) => (hit.up, (at - hit.at).dot(hit.up)),
        None => upward(height, at).map(|up| (up, over * up.y))?,
    };
    (gap <= margin).then(|| Spot::here(at - up * (gap * 0.5), -up, gap))
}

fn ball(height: Height, centre: Vec3, radius: f32, margin: f32) -> Vec<Spot> {
    let low = height(Vec2::new(centre.x, centre.z));
    let mut spots = Vec::new();
    if centre.y - low <= (radius + margin) * 4.0
        && let Some(up) = upward(height, centre)
    {
        spots.extend(spot(height, centre, centre - up * radius, margin));
    }
    let beside = |way: &Vec2| centre + Vec3::new(way.x, 0.0, way.y) * radius;
    spots.extend(
        ROUND
            .iter()
            .filter_map(|way| spot(height, centre, beside(way), 0.0)),
    );
    spots
}

/// The ground as a piece meets it in one step: how high it is, how near counts, and how far the step takes a point of the piece.
pub struct Over<'a> {
    pub height: Height<'a>,
    pub margin: f32,
    pub moves: &'a dyn Fn(Vec3) -> Vec3,
}

struct Path {
    from: Vec3,
    to: Vec3,
}

impl Path {
    fn along(&self, hit: &Hit, low: Vec3) -> Option<Self> {
        let over = |from: Vec3| (from + low - hit.at).dot(hit.up);
        let (start, end) = (over(self.from), over(self.to));
        if end >= start || end >= 0.0 {
            return None;
        }
        let touch = self
            .from
            .lerp(self.to, (start / (start - end)).clamp(0.0, 1.0));
        let path = Self {
            from: touch + hit.up * (LIFT - over(touch)),
            to: self.to + hit.up * (LIFT - end),
        };
        (path.from.distance(path.to) > SLOW).then_some(path)
    }
}

struct Hit {
    at: Vec3,
    up: Vec3,
}

impl Hit {
    fn spot(&self, lowest: Vec3) -> Spot {
        let gap = (lowest - self.at).dot(self.up).max(0.0);
        Spot::here(lowest, -self.up, gap)
    }
}

fn entry(height: Height, path: &Path) -> Option<Vec3> {
    let at = |share: f32| path.from.lerp(path.to, share);
    let under = |share: f32| {
        let at = at(share);
        at.y < height(Vec2::new(at.x, at.z))
    };
    let count = (path.from.distance(path.to) / STRIDE).ceil().max(1.0);
    let shares = (0..=u8::MAX).map(|i| f32::from(i) / count);
    let first = shares
        .take_while(|share| *share < 1.0 + 0.5 / count)
        .find(|share| under(*share))?;
    if first <= 0.0 {
        return None;
    }
    let (mut clear, mut deep) = (first - 1.0 / count, first);
    for _ in 0..HALVINGS {
        let middle = f32::midpoint(clear, deep);
        if under(middle) {
            deep = middle;
        } else {
            clear = middle;
        }
    }
    Some(at(clear))
}

/// The way out of ground so steep that it is a wall, by what is beside `at` and not under it.
pub fn outward(height: Height, at: Vec3, up: Vec3) -> Option<Vec3> {
    let out = Vec3::new(up.x, 0.0, up.z).try_normalize()?;
    let beside = |off: Vec3| {
        let middle = at + off * STEP;
        let path = Path {
            from: middle + out * PROBE,
            to: middle - out * PROBE,
        };
        entry(height, &path)
    };
    let side = Vec3::Y.cross(out);
    let level = beside(side)? - beside(-side)?;
    let rising = beside(Vec3::Y).map_or(Vec3::Y, |over| over - at);
    let normal = rising.cross(level).try_normalize()?;
    Some(if normal.dot(out) < 0.0 {
        -normal
    } else {
        normal
    })
}

fn rise(height: Height, path: &Path) -> Option<Hit> {
    let at = entry(height, path)?;
    let up = upward(height, at)?;
    let wall = (up.y < STEEP).then(|| outward(height, at, up)).flatten();
    let up = wall.unwrap_or(up);
    ((path.to - path.from).dot(up) < 0.0).then_some(Hit { at, up })
}

impl Over<'_> {
    fn path(&self, at: Vec3, on: Option<&Spot>) -> Option<Path> {
        let by = (self.moves)(at).clamp_length_max(FURTHEST);
        if by.length() < SLOW {
            return None;
        }
        let lifted = |to: Vec3, gap: f32, up: Vec3| to + up * (LIFT - gap).max(0.0);
        let path = on.map_or(
            Path {
                from: at,
                to: at + by,
            },
            |on| Path {
                from: lifted(at, on.gap, -on.normal),
                to: lifted(at + by, on.gap - by.dot(on.normal), -on.normal),
            },
        );
        (path.from.distance(path.to) > SLOW).then_some(path)
    }

    fn ahead(&self, at: Vec3, under: &[Spot], support: impl Fn(Vec3) -> Vec3) -> Vec<Spot> {
        let own = |spot: &&Spot| {
            let low = spot.at - spot.normal * (spot.gap * 0.5);
            low.distance(at + support(spot.normal)) < OWN
        };
        let on = under.iter().find(own);
        let mut spots = Vec::new();
        let mut path = self.path(at, on);
        while let Some(way) = path.filter(|_| spots.len() < SLIDES) {
            let lead = support((way.to - way.from).normalize_or_zero());
            let longer = Path {
                from: way.from,
                to: way.to + lead,
            };
            let Some(hit) = rise(self.height, &longer) else {
                break;
            };
            let low = support(-hit.up);
            spots.push(hit.spot(at + low));
            path = way.along(&hit, low);
        }
        spots
    }
}

fn below(placed: &Placed, over: &Over) -> Vec<Spot> {
    let (height, margin) = (over.height, over.margin);
    match placed {
        Placed::Round(rod) => balls(rod)
            .flat_map(|(at, radius)| ball(height, at, radius, margin))
            .collect(),
        Placed::Hull(hull) => {
            let near = |at: Vec3| spot(height, hull.centre, at, margin);
            if let Some(tube) = &hull.tube {
                let under = -upward(height, hull.centre).unwrap_or(Vec3::Y);
                let lowest = tube.rim(hull.centre, under);
                let rim = hull.corners.iter().filter(|_| !tube.lies_on(under));
                lowest
                    .into_iter()
                    .chain(rim.copied())
                    .filter_map(near)
                    .collect()
            } else {
                points(hull).filter_map(near).collect()
            }
        }
    }
}

fn ahead(placed: &Placed, over: &Over, under: &[Spot]) -> Vec<Spot> {
    match placed {
        Placed::Round(rod) => balls(rod)
            .flat_map(|(at, radius)| over.ahead(at, under, |way| way * radius))
            .collect(),
        Placed::Hull(hull) => {
            let down = -upward(over.height, hull.centre).unwrap_or(Vec3::Y);
            if let Some(tube) = hull.tube.as_ref().filter(|tube| tube.lies_on(down)) {
                let rim = |way: Vec3| {
                    let [one, other] = tube.rim(Vec3::ZERO, way);
                    (one + other) * 0.5
                };
                [tube.half, -tube.half]
                    .into_iter()
                    .flat_map(|half| over.ahead(hull.centre + tube.along * half, under, rim))
                    .collect()
            } else {
                points(hull)
                    .flat_map(|at| over.ahead(at, under, |_| Vec3::ZERO))
                    .collect()
            }
        }
    }
}

fn balls(rod: &Rod) -> impl Iterator<Item = (Vec3, f32)> {
    let along = if rod.is_ball() { 1 } else { 3 };
    let places = [rod.from, (rod.from + rod.to) * 0.5, rod.to];
    let thick = [0.0, 0.5, 1.0].map(|share| rod.thick(share));
    places.into_iter().zip(thick).take(along)
}

fn points(hull: &Hull) -> impl Iterator<Item = Vec3> + '_ {
    let middles = hull.faces.iter().map(Face::middle);
    hull.corners.iter().copied().chain(middles)
}

/// Where a shape stands on the ground, and where the ground stands in its way.
pub fn on_ground(placed: &Placed, over: &Over) -> Vec<Spot> {
    let mut spots = fewest(below(placed, over));
    let mut ahead = ahead(placed, over, &spots);
    ahead.retain(|new| {
        let same = |old: &Spot| {
            let apart = old.at + old.normal * (old.gap * 0.5) - new.at;
            let off = apart.dot(new.normal) - new.gap;
            old.normal.dot(new.normal) > ALIKE && off.abs() < STEP
        };
        !spots.iter().any(same)
    });
    spots.extend(ahead);
    spots
}
