use crate::meet::{Reach, STEPS, Spot, Way, reach, struck, touches};
use crate::shape::Placed;
use glam::{Mat3, Vec3};

const TURNS: u8 = 8;
const TURNED: f32 = 1e-4;

/// What a fast piece is to what it strikes, and how far the step takes it.
#[derive(Clone, Copy)]
pub struct Mover {
    pub at: Vec3,
    pub by: Vec3,
    pub lightness: f32,
    pub ease: Mat3,
}

struct Knock {
    turn: Vec3,
    on: f32,
}

/// A shape of a fast piece and one of another near it, and how far the step takes each.
pub struct Near<'a> {
    pub pair: [usize; 2],
    pub parts: [usize; 2],
    pub shapes: [&'a Placed; 2],
    pub by: [Vec3; 2],
    pub way: Way,
    /// Whether the fast piece is the second.
    pub second: bool,
    /// The share of a knock that the fast piece takes.
    pub gives: f32,
    pub spots: Vec<Spot>,
}

impl Near<'_> {
    fn other(&self) -> Vec3 {
        if self.second { self.by[0] } else { self.by[1] }
    }

    fn from(&self, path: &Path) -> Way {
        let other = self.other();
        let (own, off) = (path.gone, other * path.share);
        let way = self.going(path.by);
        let [one, last] = way.swing;
        let [shape, struck] = self.shapes;
        Way {
            gone: if self.second { [off, own] } else { [own, off] },
            left: STEPS - path.share,
            swing: if self.second {
                [one, last + path.swings(struck)]
            } else {
                [one + path.swings(shape), last]
            },
            second: if path.knocks.is_empty() {
                way.second
            } else {
                self.second
            },
            ..way
        }
    }

    fn going(&self, own: Vec3) -> Way {
        let by = own - self.other();
        Way {
            by: if self.second { by } else { -by },
            ..self.way
        }
    }

    fn bites(&self, own: Vec3) -> bool {
        self.going(own).bites(&self.spots)
    }
}

struct Path {
    mover: Mover,
    knocks: Vec<Knock>,
    gone: Vec3,
    share: f32,
    by: Vec3,
    sides: Vec<Vec3>,
}

impl Path {
    fn go(&mut self, share: f32) {
        self.gone += self.by * (share - self.share);
        self.share = share;
    }

    fn mean(&self) -> Vec3 {
        (self.gone + self.by * (STEPS - self.share)) / STEPS
    }

    fn lands(&self, spot: &Spot) -> Option<f32> {
        let closing = self.by.dot(spot.normal);
        if closing <= 0.0 {
            return None;
        }
        let left = (spot.gap - self.gone.dot(spot.normal)).max(0.0);
        Some(self.share + left / closing).filter(|share| *share <= STEPS)
    }

    fn swings(&self, shape: &Placed) -> f32 {
        let far = |knock: &Knock| shape.swing(self.mover.at, knock.turn) + knock.on;
        self.knocks.iter().map(far).sum()
    }

    fn knock(&mut self, at: Vec3, side: Vec3, closing: f32) {
        let Mover {
            lightness, ease, ..
        } = self.mover;
        let arm = (at - self.mover.at).cross(side);
        let turned = arm.dot(ease * arm);
        let give = lightness + turned;
        if give > 0.0 {
            self.knocks.push(Knock {
                turn: ease * arm * (closing / give),
                on: closing * turned / give,
            });
        }
    }

    fn turn(&mut self, at: Vec3, side: Vec3, other: Vec3, gives: f32) -> bool {
        let closing = (self.by - other).dot(side) * gives;
        if closing <= 0.0 {
            return false;
        }
        let mut by = self.by - side * closing;
        for old in &self.sides {
            if by.dot(*old) > TURNED {
                let along = side.cross(*old).normalize_or_zero();
                by = along * by.dot(along);
            }
        }
        if gives >= 1.0 {
            self.sides.push(side);
        }
        self.by = by;
        let turned = closing > TURNED;
        if turned {
            self.knock(at, side, closing);
        }
        turned
    }

    fn strike(&mut self, near: &Near, spots: &[Spot]) -> bool {
        let mut turned = false;
        for spot in spots {
            let [one, last] = spot.ends();
            let (at, side) = if near.second {
                (last, -spot.normal)
            } else {
                (one, spot.normal)
            };
            turned |= self.turn(at, side, near.other(), near.gives);
        }
        turned
    }
}

#[derive(Clone, Copy)]
enum Next {
    Ground(usize),
    Piece(usize, Reach),
}

fn ahead(path: &Path, ground: &[Option<Spot>], open: &[Option<Near>]) -> Vec<(f32, Next)> {
    let lands = ground.iter().enumerate().filter_map(|(at, spot)| {
        let share = path.lands(spot.as_ref()?)?;
        Some((share, Next::Ground(at)))
    });
    let meets = open.iter().enumerate().filter_map(|(at, near)| {
        let near = near.as_ref()?;
        let [one, other] = near.shapes;
        let reach = reach(one, other, &near.from(path))?;
        let share = path.share + (STEPS - path.share) * reach.share;
        Some((share, Next::Piece(at, reach)))
    });
    let mut next: Vec<_> = lands.chain(meets).collect();
    next.sort_by(|a, b| a.0.total_cmp(&b.0));
    next
}

/// Follows a fast piece through the step, turning it aside at what it meets, and gives what it is near with the spots it comes to.
pub fn follow<'a>(near: Vec<Near<'a>>, ground: &[Spot], mover: Mover) -> Vec<Near<'a>> {
    let by = mover.by;
    let mut path = Path {
        mover,
        knocks: Vec::new(),
        gone: Vec3::ZERO,
        share: 0.0,
        by,
        sides: Vec::new(),
    };
    let (mut met, open): (Vec<_>, Vec<_>) = near.into_iter().partition(|near| touches(&near.spots));
    for near in &met {
        path.strike(near, &near.spots);
    }
    let mut open: Vec<Option<Near>> = open.into_iter().map(Some).collect();
    let mut ground: Vec<Option<Spot>> = ground.iter().copied().map(Some).collect();
    for _ in 0..TURNS {
        let mut turned = false;
        for (share, next) in ahead(&path, &ground, &open) {
            path.go(share);
            turned = match next {
                Next::Ground(at) => {
                    let spot = ground.get_mut(at).and_then(Option::take);
                    spot.is_some_and(|spot| path.turn(spot.ends()[0], spot.normal, Vec3::ZERO, 1.0))
                }
                Next::Piece(at, reach) => {
                    let Some(mut near) = open.get_mut(at).and_then(Option::take) else {
                        continue;
                    };
                    let [one, other] = near.shapes;
                    near.spots = struck(one, other, &near.from(&path), &reach);
                    let turned = path.strike(&near, &near.spots);
                    met.push(near);
                    turned
                }
            };
            if turned {
                break;
            }
        }
        if !turned {
            let mean = path.mean();
            for near in open.iter_mut().filter(|near| {
                near.as_ref()
                    .is_some_and(|near| near.bites(by) || near.bites(mean))
            }) {
                *near = None;
            }
            break;
        }
    }
    met.extend(open.into_iter().flatten());
    met
}
