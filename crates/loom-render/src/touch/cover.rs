use super::noise;
use glam::DVec3;

const SAME: f64 = 1e-9;

/// A ball that has no place of an outside in it.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub at: DVec3,
    pub size: f64,
}

/// Balls over a place, and every place on their own outside that may be the nearest one to it.
#[derive(Debug)]
pub struct Cover {
    from: DVec3,
    towards: DVec3,
    most: f64,
    balls: Vec<Ball>,
    ends: Vec<DVec3>,
}

struct Ring {
    middle: DVec3,
    way: DVec3,
    size: f64,
}

impl Ball {
    fn clear(&self, p: DVec3) -> bool {
        self.at.distance(p) >= self.size * (1.0 - SAME) - noise(p)
    }

    fn meets(&self, other: &Self) -> Option<Ring> {
        let apart = self.at.distance(other.at);
        let way = (other.at - self.at).try_normalize()?;
        let far = f64::midpoint(
            apart,
            (self.size - other.size) * (self.size + other.size) / apart,
        );
        let squared = (self.size - far) * (self.size + far);
        (squared > 0.0).then(|| Ring {
            middle: self.at + way * far,
            way,
            size: squared.sqrt(),
        })
    }
}

impl Ring {
    fn nearest(&self, from: DVec3, towards: DVec3) -> DVec3 {
        let flat = |way: DVec3| {
            let flat = way.reject_from_normalized(self.way);
            (flat.length() > SAME * way.length().max(self.size)).then(|| flat.normalize())
        };
        let way = flat(from - self.middle).or_else(|| flat(towards));
        self.middle + way.unwrap_or_else(|| self.way.any_orthonormal_vector()) * self.size
    }

    fn meets(&self, ball: &Ball) -> Option<[DVec3; 2]> {
        let off = ball.at - self.middle;
        let flat = off.reject_from_normalized(self.way);
        let least = self.size * self.size + off.length_squared() - ball.size * ball.size;
        let along = least / (2.0 * self.size * flat.length());
        let beside = (along.abs() <= 1.0).then(|| (1.0 - along * along).sqrt())?;
        let along = flat.normalize_or_zero() * along;
        let beside = self.way.cross(flat).normalize_or_zero() * beside;
        Some([along + beside, along - beside].map(|way| self.middle + way * self.size))
    }
}

impl Cover {
    /// None yet over `from`. Of ways out that are as short it takes the one along `towards`.
    pub fn new(from: DVec3, towards: DVec3) -> Self {
        Self {
            from,
            towards,
            most: f64::INFINITY,
            balls: Vec::new(),
            ends: Vec::new(),
        }
    }

    /// Leaves out what is further than `most`, where a way out is known.
    pub fn within(&mut self, most: f64) {
        self.most = self.most.min(most);
    }

    pub fn add(&mut self, ball: Ball) {
        self.ends.retain(|end| ball.clear(*end));
        let way = (self.from - ball.at).normalize_or(self.towards);
        let mut found = vec![ball.at + way * ball.size];
        for (i, one) in self.balls.iter().enumerate() {
            let Some(ring) = one.meets(&ball) else {
                continue;
            };
            let nearest = ring.nearest(self.from, self.towards);
            if nearest.distance(self.from) > self.most {
                continue;
            }
            found.push(nearest);
            let before = self.balls.iter().take(i);
            found.extend(before.filter_map(|other| ring.meets(other)).flatten());
        }
        self.balls.push(ball);
        let clear = |end: &DVec3| self.balls.iter().all(|ball| ball.clear(*end));
        self.ends.extend(found.into_iter().filter(clear));
    }

    /// The place nearest to `from` that no ball has in it.
    pub fn nearest(&self) -> Option<DVec3> {
        let far = |end: &DVec3| end.distance_squared(self.from);
        let ends = self.ends.iter().copied();
        ends.min_by(|one, other| far(one).total_cmp(&far(other)))
    }
}
