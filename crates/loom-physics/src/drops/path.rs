use glam::{DVec3, Vec3};

const LEVEL: f32 = 1e-6;

/// The way of a drop through one part of a step, at a speed that changes evenly. After a share of the time it has gone `(first + bend * share) * share`.
#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub from: DVec3,
    pub first: Vec3,
    pub bend: Vec3,
}

/// The way of a ball that falls, from one share of the tick to another, which it reaches after the share `until` of that way. What comes then is not known.
#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub path: Path,
    pub radius: f32,
    pub whens: [f32; 2],
    pub until: f32,
}

impl Path {
    pub const fn straight(from: DVec3, by: Vec3) -> Self {
        Self {
            from,
            first: by,
            bend: Vec3::ZERO,
        }
    }

    /// The one that has gone `middle` after half of its time and `end` after all of it.
    pub fn through(from: DVec3, middle: Vec3, end: Vec3) -> Self {
        Self {
            from,
            first: middle * 4.0 - end,
            bend: (end - middle * 2.0) * 2.0,
        }
    }

    pub fn by(&self, share: f32) -> Vec3 {
        (self.first + self.bend * share) * share
    }

    pub fn at(&self, share: f32) -> DVec3 {
        self.from + self.by(share).as_dvec3()
    }

    /// The part of it between two shares.
    pub fn part(&self, from: f32, to: f32) -> Self {
        let long = to - from;
        Self {
            from: self.at(from),
            first: self.speed(from) * long,
            bend: self.bend * (long * long),
        }
    }

    /// How fast it goes then, in metres a whole share.
    pub fn speed(&self, share: f32) -> Vec3 {
        self.first + self.bend * (2.0 * share)
    }

    /// The lowest and the highest corner of a box it does not leave.
    pub fn bounds(&self) -> [DVec3; 2] {
        let [middle, end] = [self.first * 0.5, self.by(1.0)].map(Vec3::as_dvec3);
        let low = DVec3::ZERO.min(middle).min(end);
        let high = DVec3::ZERO.max(middle).max(end);
        [self.from + low, self.from + high]
    }

    /// Whether it then goes against `out`, or is about to.
    pub fn comes(&self, share: f32, out: Vec3) -> bool {
        let speed = self.speed(share);
        let into = speed.dot(out);
        if into.abs() <= speed.length() * LEVEL {
            self.bend.dot(out) < self.bend.length() * -LEVEL
        } else {
            into.is_sign_negative()
        }
    }

    /// How much later it comes to a plane that is then `gap` away against `out`. If it is there and leaves, that is when it is back.
    pub fn reaches(&self, share: f32, out: Vec3, gap: f32) -> Option<f32> {
        let speed = self.speed(share).dot(out);
        let bend = self.bend.dot(out);
        let gap = gap.max(0.0);
        let square = speed * speed - 4.0 * bend * gap;
        if square < 0.0 {
            None
        } else if speed < 0.0 {
            Some(2.0 * gap / (square.sqrt() - speed))
        } else {
            (bend < 0.0).then(|| (speed + square.sqrt()) / (-2.0 * bend))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DVec3, Path, Vec3};

    #[test]
    fn a_part_of_a_way_goes_where_all_of_it_does() {
        let (first, bend) = (Vec3::new(3.0, 1.0, 0.0), Vec3::new(0.0, -2.0, 4.0));
        let whole = Path {
            from: DVec3::X,
            first,
            bend,
        };
        let part = whole.part(0.25, 0.75);
        for share in [0.0, 0.5, 1.0] {
            assert_eq!(part.at(share), whole.at(0.25 + share * 0.5));
        }
    }

    #[test]
    fn a_way_goes_through_the_places_it_is_told() {
        let (middle, end) = (Vec3::new(1.0, 3.0, 0.0), Vec3::new(2.0, 4.0, -8.0));
        let path = Path::through(DVec3::Z, middle, end);
        let told = [0.0, 0.5, 1.0].map(|share| path.at(share).as_vec3() - Vec3::Z);
        assert_eq!(told, [Vec3::ZERO, middle, end]);
    }

    #[test]
    fn a_way_that_turns_back_goes_as_far_as_it_bends_and_comes_back() {
        let bow = |first: f32, bend: f32| Path {
            from: DVec3::ZERO,
            first: Vec3::X * first,
            bend: Vec3::X * bend,
        };
        assert_eq!(bow(4.0, -4.0).bounds(), [DVec3::ZERO, DVec3::X * 2.0]);
        for (first, bend, gap, right) in [
            (-2.0, 1.0, 1.0, Some(1.0)),
            (-1.0, 1.0, 1.0, None),
            (0.0, -1.0, 0.0, Some(0.0)),
            (0.0, -4.0, 4.0, Some(1.0)),
            (1.0, -1.0, 0.0, Some(1.0)),
            (1.0, 0.0, 1.0, None),
        ] {
            let told = bow(first, bend).reaches(0.0, Vec3::X, gap);
            assert_eq!(told, right, "{first} {bend} {gap}");
        }
    }
}
