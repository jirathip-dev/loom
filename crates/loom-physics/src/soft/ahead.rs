use super::web::{Sheer, Web};
use super::{Bound, Soft, paced};
use crate::shape::FURTHEST;
use crate::world::index;
use glam::{Mat3, Vec3};

const AIR: f32 = 0.72;
const RUBS: f32 = 0.02;
const LEAST: f32 = 0.25;
const FAR: u32 = u32::MAX;

/// What bears on how far a cloth goes in a step, besides the speed it has.
#[derive(Clone, Debug, Default)]
pub struct Ahead {
    pub dt: f32,
    /// In how many parts the step is gone.
    pub parts: u8,
    pub gravity: Vec3,
    /// Which places are sewn on, and where what they are sewn to takes them.
    pub sewn: Vec<(Bound, Vec3)>,
}

/// How the air bears on one place of a cloth: what of the cloth it catches there and how light that is, how fast it goes, and the drag of the whole.
#[derive(Clone, Copy, Debug)]
pub struct Gust {
    pub sail: Sheer,
    pub light: f32,
    pub wind: Vec3,
    pub drag: f32,
}

impl Gust {
    /// The speed that a place has after `h` seconds in it.
    pub fn on(&self, speed: Vec3, h: f32) -> Vec3 {
        let past = self.wind - speed;
        let rate = AIR * past.length().max(LEAST);
        let slows = |rate: f32| rate / (1.0 + rate);
        let speed = match self.sail {
            Sheer::Whole(sail) => {
                let out = sail.normalize_or_zero();
                let straight = out * past.dot(out);
                let rate = rate * sail.length() * self.light * h;
                speed + straight * slows(rate) + (past - straight) * slows(rate * RUBS)
            }
            Sheer::Torn { lies, broad } => {
                let along = Mat3::from_diagonal(Vec3::splat(broad)) - lies;
                let slows = (lies + along * RUBS) * (rate * self.light * h);
                speed + (Mat3::IDENTITY + slows).inverse() * (slows * past)
            }
        };
        speed + (self.wind - speed) * slows(self.drag * h)
    }
}

fn blown(soft: &Soft, web: &Web, ahead: &Ahead) -> Vec<Vec3> {
    let h = ahead.dt / f32::from(ahead.parts.max(1));
    let winds = soft.wind().unwrap_or(&[]).iter().copied();
    let winds = winds.chain(std::iter::repeat(Vec3::ZERO));
    let masses = soft.masses().iter().zip(&web.held);
    let falls = (ahead.gravity + soft.borne) * h;
    let each = soft.speeds.iter().zip(web.sails(&soft.at)).zip(winds);
    let goes = each.zip(masses).zip(soft.posed_speeds()).map(
        |((((speed, sail), wind), (mass, held)), posed)| {
            if *held {
                return Vec3::ZERO;
            }
            let gust = Gust {
                sail,
                wind,
                light: 1.0 / mass,
                drag: soft.drag,
            };
            let (mut speed, mut goes) = (*speed, Vec3::ZERO);
            for _ in 0..ahead.parts.max(1) {
                speed = paced(gust.on(speed, h) + falls, posed);
                goes += speed * h;
            }
            goes
        },
    );
    goes.collect()
}

fn drawn(soft: &Soft, web: &Web, by: &[bool], goes: &mut [Vec3]) {
    let mut beside = vec![Vec::new(); goes.len()];
    for tie in &web.ties {
        let [one, other] = tie.ends;
        for (own, next) in [(one, other), (other, one)] {
            if let Some(own) = beside.get_mut(index(own)) {
                own.push((next, tie.long));
            }
        }
    }
    let first = (0_u32..).zip(by).filter(|(_, by)| **by);
    let mut row: Vec<u32> = first.map(|(node, _)| node).collect();
    let mut turn = vec![FAR; goes.len()];
    for node in &row {
        if let Some(own) = turn.get_mut(index(*node)) {
            *own = 0;
        }
    }
    let place = |goes: &[Vec3], node: u32| {
        let at = soft.at.get(index(node)).copied().unwrap_or_default();
        (at, goes.get(index(node)).copied().unwrap_or_default())
    };
    let mut next = 0;
    while let Some(node) = row.get(next).copied() {
        next += 1;
        let own = turn.get(index(node)).copied().unwrap_or(FAR);
        let near = beside.get(index(node)).into_iter().flatten();
        let mut off = Vec3::ZERO;
        let (at, by) = place(goes, node);
        for (other, long) in near {
            let Some(known) = turn.get_mut(index(*other)) else {
                continue;
            };
            if *known == FAR {
                *known = own + 1;
                row.push(*other);
            } else if *known < own {
                let (there, gone) = place(goes, *other);
                let long = long.max(at.distance(there));
                let way = at + by + off - there - gone;
                off += way.clamp_length_max(long) - way;
            }
        }
        if let Some(goes) = goes.get_mut(index(node)) {
            *goes += off;
        }
    }
}

fn sewn(sewn: &[(Bound, Vec3)], at: &[Vec3], (by, goes): (&mut [bool], &mut [Vec3])) {
    for (on, to) in sewn {
        let whole: f32 = on.shares.iter().map(|share| share * share).sum();
        let off = (*to - on.blend(at) - on.blend(goes)) / whole.max(f32::MIN_POSITIVE);
        let each = on.nodes.iter().zip(on.shares);
        for (node, share) in each.filter(|(_, share)| *share > 0.0) {
            let node = index(*node);
            if let Some((by, goes)) = by
                .get_mut(node)
                .zip(goes.get_mut(node))
                .filter(|_| off.is_finite())
            {
                *goes += off * share;
                *by = true;
            }
        }
    }
}

/// How far each place of a cloth goes in the next step if nothing is in its way: as fast as it is, as the air and its weight take it, and as its pose, its pins and its seams do. One that lies still may be through a thin wall in one step, so its speed alone does not tell what it meets.
pub fn goes(soft: &Soft, web: &Web, ahead: &Ahead) -> Vec<Vec3> {
    if soft.asleep() || ahead.dt <= 0.0 {
        return vec![Vec3::ZERO; soft.at.len()];
    }
    let mut goes = blown(soft, web, ahead);
    let mut by = web.held.clone();
    if let Some(led) = &soft.led {
        let posed = led.to.iter().zip(&soft.at).zip(&web.held);
        for (own, ((to, at), held)) in goes.iter_mut().zip(posed) {
            if *held {
                *own = *to - *at;
            }
        }
    }
    sewn(&ahead.sewn, &soft.at, (&mut by, &mut goes));
    if by.contains(&true) {
        drawn(soft, web, &by, &mut goes);
    }
    if let Some(led) = soft.led.as_ref().filter(|led| led.gives < FURTHEST) {
        for (own, (to, at)) in goes.iter_mut().zip(led.to.iter().zip(&soft.at)) {
            let posed = *to - *at;
            *own = posed + (*own - posed).clamp_length_max(led.gives);
        }
    }
    goes
}

#[cfg(test)]
mod tests {
    use super::Gust;
    use crate::soft::web::Sheer;
    use glam::{Mat3, Vec3};

    #[test]
    fn a_flat_piece_catches_as_much_whether_or_not_a_way_out_is_known() {
        let broad = 0.01;
        for out in [Vec3::Y, Vec3::new(0.6, 0.0, -0.8)] {
            let lies = Mat3::from_cols(out * out.x, out * out.y, out * out.z) * broad;
            for wind in [Vec3::Y * 0.1, Vec3::new(3.0, -2.0, 1.0), out * 200.0] {
                let sails = [Sheer::Whole(out * broad), Sheer::Torn { lies, broad }];
                let [whole, torn] = sails.map(|sail| {
                    let (light, drag) = (600.0, 0.5);
                    let gust = Gust {
                        sail,
                        light,
                        wind,
                        drag,
                    };
                    gust.on(Vec3::X, 0.004)
                });
                let off = whole.distance(torn);
                assert!(off < 1e-5 * wind.length().max(1.0), "{whole} and {torn}");
            }
        }
    }
}
