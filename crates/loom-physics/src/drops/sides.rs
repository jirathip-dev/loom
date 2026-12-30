use super::around::View;
use super::floor::{is_wall, lands, over};
use super::one::Side;
use super::path::Path;
use super::shell::{Place, Shell};
use crate::soft::Bound;
use glam::{DVec3, Vec2, Vec3};

const RING: [Vec2; 8] = [
    Vec2::X,
    Vec2::NEG_X,
    Vec2::Y,
    Vec2::NEG_Y,
    Vec2::new(0.707, 0.707),
    Vec2::new(-0.707, 0.707),
    Vec2::new(0.707, -0.707),
    Vec2::new(-0.707, -0.707),
];

const FLUSH: f32 = 1e-4;

/// The place of something soft that a side is of.
pub struct Hung<'a> {
    shell: &'a Shell,
    place: Place,
    dt: f32,
}

impl Hung<'_> {
    /// How fast it goes, in metres a second.
    pub fn speed(&self) -> Vec3 {
        self.shell.speed(&self.place) / self.dt
    }

    /// Hands over the places of the soft piece that hold it up, and how much each does.
    pub fn bears(&self, takes: impl FnMut(&Bound, f32)) {
        self.shell.hangs(&self.place, takes);
    }
}

impl View<'_> {
    /// Hands over the nearest place of each thing whose outside is no further than `reach` from `at`, with what it hangs on if that is soft, and of the ground under it. Of a sheet it is on the side that `at` is on.
    pub fn sides(&self, at: DVec3, reach: f32, mut takes: impl FnMut(Side, Option<Hung>)) {
        let round = DVec3::splat(f64::from(reach));
        for solid in self.solids(at - round, at + round) {
            let side = solid.side(at);
            if side.off <= reach {
                takes(side, None);
            }
        }
        for shell in self.shells(at - round, at + round) {
            if let Some(place) = shell.beside(at, self.when, reach) {
                let dt = self.around.dt;
                takes(shell.side(at, &place), Some(Hung { shell, place, dt }));
            }
        }
        let ground = self.ground(at, reach, None);
        if let Some(side) = ground.filter(|side| side.off <= reach && !is_wall(side.out)) {
            takes(side, None);
        }
    }

    /// Where the straight way on from a place leaves the hard things that the place is in.
    pub fn leaves(&self, from: DVec3, way: Vec3) -> DVec3 {
        let holds = self.solids(from, from);
        let holds = holds.filter(|own| own.side(from).off < -FLUSH);
        let ends = holds.filter_map(|own| own.end(from, way)).map(|own| own.at);
        let far = |at: &DVec3| at.distance_squared(from);
        let last = ends.max_by(|a, b| far(a).total_cmp(&far(b)));
        last.unwrap_or(from)
    }

    /// Whether nothing stands in the straight way from one place to the next of three, but for what the first lies on and the way leads off.
    pub fn leads(&self, [from, by, to]: [DVec3; 3]) -> bool {
        let way = (to - by).as_vec3();
        let left = |off: f32, out: Vec3| off.abs() <= FLUSH && way.dot(out) >= 0.0;
        let ground = over(self.around.height, from).is_none_or(|off| !left(off, Vec3::Y));
        let open = |from_to: [DVec3; 2]| {
            let path = Path::straight(from_to[0], (from_to[1] - from_to[0]).as_vec3());
            let [low, high] = path.bounds();
            let hard = self.solids(low, high).any(|own| {
                let side = own.side(from);
                !left(side.off, side.out) && own.meets(&path, 0.0).is_some()
            });
            let soft = || {
                self.shells(low, high).any(|own| {
                    let near = own.nearest(from, from, self.when, FLUSH);
                    let near = near.is_some_and(|near| left(near.off, near.out));
                    !near && own.meets(&path, 0.0, [self.when; 2]).is_some()
                })
            };
            !(hard || soft() || ground && lands(self.around.height, &path, 0.0).is_some())
        };
        open([from, by]) && open([by, to])
    }

    /// Whether no thing, and whether no ground, is nearer to `at` than `reach`. The ground is asked at places round it.
    pub fn is_clear(&self, at: DVec3, reach: f32) -> [bool; 2] {
        let round = DVec3::splat(f64::from(reach));
        let hard = self.solids(at - round, at + round);
        let mut hard = hard.map(|own| own.side(at).off);
        let mut soft = self.shells(at - round, at + round);
        let things = hard.all(|off| off > reach)
            && soft.all(|own| own.beside(at, self.when, reach).is_none());
        let ring = RING.into_iter();
        let mut ring = ring.flat_map(|way| [0.5, 1.0].map(|far| way * far));
        let clear = |way: Vec2| {
            let off = Vec3::new(way.x, 0.0, way.y) * reach;
            over(self.around.height, at + off.as_dvec3()).is_none_or(|over| over > reach)
        };
        [things, clear(Vec2::ZERO) && ring.all(clear)]
    }
}
