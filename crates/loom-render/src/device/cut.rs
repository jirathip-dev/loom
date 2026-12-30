use super::effects::EffectsUniform;
use super::face::Ball;
use super::runs::Runs;
use super::uniform::SceneUniform;
use glam::{Vec3, Vec4, Vec4Swizzles};
use std::ops::Range;

const MARGIN: f32 = 0.01;

struct Line {
    along: Vec3,
    end: f32,
    above: f32,
}

pub(super) struct Opening {
    eye: Vec3,
    reach: f32,
    lines: Vec<Line>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Parted {
    pub(super) whole: Vec<Range<u32>>,
    pub(super) cut: Vec<Range<u32>>,
}

fn joined(runs: &mut Vec<Range<u32>>, index: u32) {
    match runs.last_mut() {
        Some(run) if run.end == index => run.end = index + 1,
        _ => runs.push(index..index + 1),
    }
}

impl Opening {
    pub(super) fn new(scene: &SceneUniform, effects: &EffectsUniform) -> Self {
        let [radius, soft, clearance, _] = effects.cut;
        let eye = Vec4::from_array(scene.eye).xyz();
        let count = usize::try_from(effects.counts[0]).unwrap_or(0);
        let points = effects.points.iter().take(count);
        let line = |point: &[f32; 4]| {
            let point = Vec4::from_array(*point).xyz();
            let reach = point.distance(eye);
            Line {
                along: (point - eye) / reach.max(1e-4),
                end: reach - clearance + MARGIN,
                above: if eye.y >= point.y {
                    point.y - MARGIN
                } else {
                    f32::NEG_INFINITY
                },
            }
        };
        Self {
            eye,
            reach: radius + soft + MARGIN,
            lines: points.map(line).collect(),
        }
    }

    fn touches(&self, ball: &Ball) -> bool {
        let away = ball.centre - self.eye;
        self.lines.iter().any(|line| {
            let ahead = away.dot(line.along);
            let aside = (away - line.along * ahead).length();
            aside < self.reach + ball.radius
                && ahead < line.end + ball.radius
                && ball.top > line.above
        })
    }

    pub(super) fn part(&self, balls: &[Ball], seen: &Runs) -> Option<Vec<Parted>> {
        let parts = seen.iter().map(|runs| self.parted(balls, runs));
        (!self.lines.is_empty()).then(|| parts.collect())
    }

    fn parted(&self, balls: &[Ball], seen: &[Range<u32>]) -> Parted {
        let mut parted = Parted::default();
        for index in seen.iter().cloned().flatten() {
            let ball = usize::try_from(index).ok().and_then(|at| balls.get(at));
            let into = if ball.is_none_or(|ball| self.touches(ball)) {
                &mut parted.cut
            } else {
                &mut parted.whole
            };
            joined(into, index);
        }
        parted
    }
}

#[cfg(test)]
mod tests {
    use super::{Ball, Line, Opening};
    use glam::Vec3;

    const POINT: Vec3 = Vec3::new(1.0, 1.0, -2.0);
    const EYE: Vec3 = Vec3::new(0.0, 8.0, 9.0);
    const RADIUS: f32 = 0.9;
    const CLEARANCE: f32 = 0.7;

    fn opening() -> Opening {
        let reach = POINT.distance(EYE);
        Opening {
            eye: EYE,
            reach: RADIUS,
            lines: vec![Line {
                along: (POINT - EYE) / reach,
                end: reach - CLEARANCE,
                above: POINT.y,
            }],
        }
    }

    fn opened(at: Vec3) -> bool {
        let share = ((at - EYE).dot(POINT - EYE) / EYE.distance_squared(POINT)).min(1.0);
        let nearest = EYE.lerp(POINT, share);
        let left = nearest.distance(POINT);
        at.distance(nearest) < RADIUS && left > CLEARANCE && at.y > POINT.y
    }

    #[test]
    fn a_ball_with_any_part_in_the_opening_is_cut() {
        let steps = || (-4_i16..=4).map(|step| f32::from(step) * 0.25);
        let mut found = 0;
        for share in [0.1, 0.5, 0.8, 0.95, 1.1] {
            let middle = EYE.lerp(POINT, share);
            for (x, y) in steps().flat_map(|x| steps().map(move |y| (x, y))) {
                let centre = middle + Vec3::new(x, y, 0.0) * 3.0;
                let within = steps().flat_map(|x| steps().map(move |y| Vec3::new(x, y, 0.0)));
                let within = within.filter(|part| part.length() <= 1.0);
                let opened = within.map(|part| centre + part).any(opened);
                let ball = Ball {
                    centre,
                    radius: 1.0,
                    top: centre.y + 1.0,
                };
                found += u32::from(opened);
                assert!(!opened || opening().touches(&ball), "{centre} at {share}");
            }
        }
        assert!(found > 20, "{found} balls reach the opening");
    }

    #[test]
    fn what_is_aside_below_or_past_the_point_is_left_whole() {
        let ball = |centre: Vec3| Ball {
            centre,
            radius: 0.5,
            top: centre.y + 0.5,
        };
        let line = EYE.lerp(POINT, 0.5);
        let below = Ball {
            top: POINT.y - 0.1,
            ..ball(line)
        };
        let whole = [
            ball(line + Vec3::X * 2.0),
            ball(POINT + (POINT - EYE) * 0.1),
            below,
        ];
        let balls = [&whole[..], &[ball(line)], &whole[..1], &[ball(line)]].concat();
        let parted = opening().parted(&balls, &[0..3, 3..6]);
        assert_eq!(parted.whole, [0..3, 4..5]);
        assert_eq!(parted.cut, [3..4, 5..6]);
    }
}
