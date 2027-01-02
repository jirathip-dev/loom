use super::pace::of_late;
use super::{Motion, Motions, Soft, Step};
use crate::joint::{Hold, Joint, Load};
use crate::turn::Turn;
use glam::{Mat3, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const DAMPING: f32 = 2.0;
const MOST: f32 = 20.0;
const LOOSENS: f32 = 2.5;
const LOOSE: f32 = 2.9;

struct Posed {
    arms: [Vec3; 2],
    apart: Vec3,
    lines: [Vec3; 2],
    turned: Quat,
}

struct Stop {
    way: Vec3,
    gap: f32,
}

fn posed(joint: &Joint, a: &Motion, b: &Motion) -> Posed {
    let arms = [a.turn.turns(joint.at[0]), b.turn.turns(joint.at[1])];
    let frames = [a.turn * joint.frames[0], b.turn * joint.frames[1]];
    Posed {
        arms,
        apart: b.at + arms[1] - a.at - arms[0],
        lines: frames.map(|frame| frame.turns(Vec3::X)),
        turned: frames[1] * frames[0].inverse(),
    }
}

fn twist(posed: &Posed) -> f32 {
    let turned = posed.turned;
    let turned = if turned.w < 0.0 { -turned } else { turned };
    2.0 * Vec2::new(turned.w, turned.xyz().dot(posed.lines[0])).to_angle()
}

fn within(angle: f32, [low, high]: [f32; 2], ways: [Vec3; 2]) -> [Option<Stop>; 2] {
    let [up, down] = ways;
    [(up, angle - low), (down, high - angle)].map(|(way, gap)| Some(Stop { way, gap }))
}

fn leaning(posed: &Posed) -> (Vec3, f32) {
    let [line, other] = posed.lines;
    let across = line.cross(other);
    let leant = Vec2::new(line.dot(other), across.length()).to_angle();
    (across.normalize_or_zero(), leant)
}

fn loosened(twist: f32, leant: f32) -> Option<(f32, f32)> {
    if twist >= PI || leant >= LOOSE {
        return None;
    }
    let widens = (PI - twist) / (LOOSE - LOOSENS);
    let past = leant - LOOSENS;
    Some(if past > 0.0 {
        (twist + widens * past, widens)
    } else {
        (twist, 0.0)
    })
}

fn followed(angle: f32, last: Option<f32>, [low, high]: [f32; 2]) -> f32 {
    let beside = |other: f32| {
        let off = angle - other;
        other + off - TAU * (off / TAU).round()
    };
    let near = |angle: &f32| (low - FRAC_PI_2..=high + FRAC_PI_2).contains(angle);
    let middle = f32::midpoint(low, high);
    last.map(beside)
        .filter(near)
        .unwrap_or_else(|| beside(middle))
}

fn give(motion: &Motion, arm: Vec3) -> Mat3 {
    let moved = |way: Vec3| way * motion.lightness + (motion.ease * arm.cross(way)).cross(arm);
    Mat3::from_cols(moved(Vec3::X), moved(Vec3::Y), moved(Vec3::Z))
}

fn inverse(give: Mat3) -> Mat3 {
    if give.determinant() > 0.0 {
        give.inverse()
    } else {
        Mat3::ZERO
    }
}

fn over(give: f32) -> f32 {
    if give > 0.0 { 1.0 / give } else { 0.0 }
}

fn turn(a: &mut Motion, b: &mut Motion, by: Vec3) {
    a.spin -= a.ease * by;
    b.spin += b.ease * by;
}

fn pull(a: &mut Motion, b: &mut Motion, arms: &[Vec3; 2], by: Vec3) {
    a.push(-by, arms[0]);
    b.push(by, arms[1]);
}

impl Joint {
    fn stops(&mut self, posed: &Posed) -> [Option<Stop>; 3] {
        let last = self.angle.take();
        let [line, other] = posed.lines;
        match self.hold {
            Hold::Rope { length } => {
                let way = -posed.apart.normalize_or_zero();
                let gap = length - posed.apart.length();
                [Some(Stop { way, gap }), None, None]
            }
            Hold::Ball {
                swing, twist: most, ..
            } => {
                let (about, leant) = leaning(posed);
                let lean = Stop {
                    way: -about,
                    gap: swing - leant,
                };
                let lean = (swing < PI).then_some(lean);
                let Some((most, widens)) = loosened(most, leant) else {
                    return [lean, None, None];
                };
                let limits = [-most, most];
                let angle = followed(twist(posed), last, limits);
                self.angle = Some(angle);
                let way = (line + other) / (1.0 + line.dot(other));
                let wider = about * widens;
                let [low, high] = within(angle, limits, [wider + way, wider - way]);
                [lean, low, high]
            }
            Hold::Hinge {
                limits: Some(limits),
                ..
            } => {
                let angle = followed(twist(posed), last, limits);
                self.angle = Some(angle);
                let [low, high] = within(angle, limits, [line, -line]);
                [low, high, None]
            }
            Hold::Hinge { limits: None, .. } | Hold::Weld => [None, None, None],
        }
    }

    fn held(&self, motions: &Motions) -> bool {
        let [a, b] = self.pair().map(|at| motions.get(at).lightness);
        a > 0.0 || b > 0.0
    }

    pub(super) fn fit(&mut self, step: &Step) {
        if self.pace.change(step) {
            let [pulled, turned, driven, stopped] =
                self.bore.map(|bore| bore.unwrap_or(Vec3::ZERO) * step.h);
            self.load = Load {
                pulled,
                turned,
                driven,
                stopped: stopped.to_array(),
            };
        }
    }

    pub(super) fn remember(&mut self, step: &Step) {
        let load = self.load.each();
        for (bore, impulse) in self.bore.iter_mut().zip(load) {
            *bore = Some(of_late(*bore, impulse, step));
        }
    }

    pub(super) fn warm(&mut self, motions: &mut Motions) {
        if !self.held(motions) {
            return;
        }
        motions.pair(self.pair(), |a, b| {
            let posed = posed(self, a, b);
            if matches!(self.hold, Hold::Hinge { .. }) {
                let line = posed.lines[0];
                self.load.turned -= line * line.dot(self.load.turned);
                self.load.driven = line * line.dot(self.load.driven);
            }
            pull(a, b, &posed.arms, self.load.pulled);
            turn(a, b, self.load.turned + self.load.driven);
            for (stop, pushed) in self.stops(&posed).iter().zip(&mut self.load.stopped) {
                let Some(stop) = stop else {
                    *pushed = 0.0;
                    continue;
                };
                let by = stop.way * *pushed;
                if matches!(self.hold, Hold::Rope { .. }) {
                    pull(a, b, &posed.arms, by);
                } else {
                    turn(a, b, by);
                }
            }
        });
    }

    pub(super) fn solve(&mut self, motions: &mut Motions, h: f32, biased: bool) {
        if !self.held(motions) {
            return;
        }
        let firm = if biased {
            Soft::new(self.pace.hertz(), DAMPING, h)
        } else {
            Soft::HARD
        };
        motions.pair(self.pair(), |a, b| {
            let posed = posed(self, a, b);
            self.drive(a, b, &posed, h);
            self.stop(a, b, &posed, h, firm);
            self.line_up(a, b, &posed, firm);
            if !matches!(self.hold, Hold::Rope { .. }) {
                let speed = b.speed_at(posed.arms[1]) - a.speed_at(posed.arms[0]);
                let bias = (posed.apart * firm.rate).clamp_length_max(MOST);
                let mass = inverse(give(a, posed.arms[0]) + give(b, posed.arms[1]));
                let by = mass * (speed + bias) * -firm.mass - self.load.pulled * firm.impulse;
                self.load.pulled += by;
                pull(a, b, &posed.arms, by);
            }
        });
    }

    fn drive(&mut self, a: &mut Motion, b: &mut Motion, posed: &Posed, h: f32) {
        let spin = b.spin - a.spin;
        let line = posed.lines[0];
        let (by, most) = match self.hold {
            Hold::Ball { stiffness, .. } => (inverse(a.ease + b.ease) * -spin, stiffness),
            Hold::Hinge { speed, torque, .. } => {
                let mass = over(line.dot((a.ease + b.ease) * line));
                (line * (mass * (speed - spin.dot(line))), torque)
            }
            Hold::Rope { .. } | Hold::Weld => return,
        };
        let to = (self.load.driven + by).clamp_length_max(most * h);
        let by = to - self.load.driven;
        self.load.driven = to;
        turn(a, b, by);
    }

    fn stop(&mut self, a: &mut Motion, b: &mut Motion, posed: &Posed, h: f32, firm: Soft) {
        let rope = matches!(self.hold, Hold::Rope { .. });
        for (stop, pushed) in self.stops(posed).iter().zip(&mut self.load.stopped) {
            let Some(Stop { way, gap }) = *stop else {
                continue;
            };
            let (speed, mass) = if rope {
                let speed = b.speed_at(posed.arms[1]) - a.speed_at(posed.arms[0]);
                let give = a.give(posed.arms[0], way) + b.give(posed.arms[1], way);
                (speed.dot(way), over(give))
            } else {
                let give = way.dot((a.ease + b.ease) * way);
                ((b.spin - a.spin).dot(way), over(give))
            };
            let (bias, soft) = if gap > 0.0 {
                (gap / h, Soft::HARD)
            } else {
                ((firm.rate * gap).max(-MOST), firm)
            };
            let by = -mass * soft.mass * (speed + bias) - soft.impulse * *pushed;
            let to = (*pushed + by).max(0.0);
            let by = way * (to - *pushed);
            *pushed = to;
            if rope {
                pull(a, b, &posed.arms, by);
            } else {
                turn(a, b, by);
            }
        }
    }

    fn line_up(&mut self, a: &mut Motion, b: &mut Motion, posed: &Posed, firm: Soft) {
        let line = posed.lines[0];
        let (off, ways) = match self.hold {
            Hold::Hinge { .. } => {
                let (one, other) = line.any_orthonormal_pair();
                (line.cross(posed.lines[1]), [one, other, Vec3::ZERO])
            }
            Hold::Weld => {
                let turned = posed.turned;
                let turned = if turned.w < 0.0 { -turned } else { turned };
                (turned.to_scaled_axis(), [Vec3::X, Vec3::Y, Vec3::Z])
            }
            Hold::Rope { .. } | Hold::Ball { .. } => return,
        };
        for way in ways {
            let mass = over(way.dot((a.ease + b.ease) * way));
            let speed = (b.spin - a.spin).dot(way) + off.dot(way) * firm.rate;
            let by = -mass * firm.mass * speed - firm.impulse * self.load.turned.dot(way);
            self.load.turned += way * by;
            turn(a, b, way * by);
        }
    }
}
