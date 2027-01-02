use super::facet::{self, Seen, blend, entered, front, leaves};
use super::one::Side;
use super::path::Path;
use super::swept::{Look, swept};
use super::tree::{Room, Tree, both};
use crate::Thing;
use crate::soft::{Bound, Cover, SoftId};
use crate::turn::Turn;
use glam::{DVec3, Quat, Vec3};
use std::cell::Cell;

const EVEN: f32 = 0.999;
const TOUCH: f32 = 1e-6;
const FLUSH: f32 = 1e-5;
const CLOSE: f32 = 2e-3;
const ABOUT: f32 = 0.25;
/// How far something that lies may have got from its place in a tick.
pub const NEARBY: f32 = 1e-3;

#[derive(Clone, Debug, Default, PartialEq)]
struct Laid {
    corners: Vec<Vec3>,
    outs: Vec<Vec3>,
}

/// The outside of a soft piece all through a tick, in which each corner goes straight on.
#[derive(Clone, Debug)]
pub struct Shell {
    pub on: SoftId,
    cover: Cover,
    was: Laid,
    now: Laid,
    /// Whether any of it goes anywhere in the tick.
    pub moves: bool,
    tree: Tree,
}

/// The place of a shell that is nearest to a point.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    face: [u32; 3],
    shares: [f32; 3],
    /// How far the point is off its outside: less than nothing if it is in it.
    pub off: f32,
    /// The way from its outside to the point, if that is not in it.
    pub way: Vec3,
    /// The way out of it there, even where two triangles meet that are not in one plane.
    pub out: Vec3,
}

fn corner(all: &[Vec3], at: u32) -> Vec3 {
    let at = usize::try_from(at).ok();
    at.and_then(|at| all.get(at)).copied().unwrap_or_default()
}

fn three(all: &[Vec3], face: [u32; 3]) -> [Vec3; 3] {
    face.map(|at| corner(all, at))
}

impl Laid {
    fn new(cover: &Cover, nodes: &[Vec3]) -> Self {
        let corners = cover.corners.iter().map(|on| on.blend(nodes));
        let corners: Vec<Vec3> = corners.collect();
        let mut outs = vec![Vec3::ZERO; corners.len()];
        for face in &cover.faces {
            let [a, b, c] = three(&corners, *face);
            let own = (b - a).cross(c - a);
            for at in face {
                let sum = usize::try_from(*at).ok().and_then(|at| outs.get_mut(at));
                if let Some(sum) = sum {
                    *sum += own;
                }
            }
        }
        for out in &mut outs {
            *out = out.normalize_or_zero();
        }
        Self { corners, outs }
    }
}

impl Shell {
    pub fn new(on: SoftId, cover: Cover, nodes: &[Vec3]) -> Self {
        let now = Laid::new(&cover, nodes);
        let mut shell = Self {
            on,
            cover,
            was: now.clone(),
            now,
            moves: false,
            tree: Tree::default(),
        };
        shell.tree = Tree::new(&shell.rooms());
        shell
    }

    /// Lets it go in the next tick from where the places of its soft piece were to where they are now. None is where it came to in the last.
    pub fn go(&mut self, was: Option<&[Vec3]>, now: &[Vec3]) {
        let last = std::mem::replace(&mut self.now, Laid::new(&self.cover, now));
        self.was = match was {
            Some(nodes) => Laid::new(&self.cover, nodes),
            None => last,
        };
        self.moves = self.was != self.now;
        self.tree.refit(&self.rooms());
    }

    fn rooms(&self) -> Vec<Room> {
        let thick = DVec3::splat(self.thick().into());
        let each = self.cover.faces.iter().map(|face| {
            let ends = [&self.was, &self.now].map(|laid| three(&laid.corners, *face));
            let [was, now] = ends.map(|own| own.map(Vec3::as_dvec3));
            let room = |[a, b, c]: [DVec3; 3]| [a.min(b).min(c) - thick, a.max(b).max(c) + thick];
            both(room(was), room(now))
        });
        each.collect()
    }

    fn thick(&self) -> f32 {
        self.cover.thick.unwrap_or(0.0)
    }

    /// The box it does not leave in the tick.
    pub fn room(&self) -> Room {
        self.tree.room()
    }

    fn face(&self, face: [u32; 3], from: DVec3, when: f32) -> [Vec3; 3] {
        if when >= 1.0 {
            return three(&self.now.corners, face).map(|now| (now.as_dvec3() - from).as_vec3());
        }
        face.map(|at| {
            let [was, now] = [&self.was, &self.now].map(|laid| corner(&laid.corners, at));
            (was.as_dvec3().lerp(now.as_dvec3(), when.into()) - from).as_vec3()
        })
    }

    fn at(&self, place: &Place, when: f32) -> (DVec3, Vec3) {
        let corners = self.face(place.face, DVec3::ZERO, when);
        let from = corners[0].as_dvec3();
        let on = blend(self.face(place.face, from, when), place.shares);
        let [was, now] = [&self.was, &self.now].map(|laid| three(&laid.outs, place.face));
        let even = blend(was, place.shares).lerp(blend(now, place.shares), when);
        let front = front(corners);
        let even = even.normalize_or_zero();
        let out = if even.dot(front) > 0.0 { even } else { front };
        (from + on.as_dvec3(), out)
    }

    /// Its outside there, as `at` sees it.
    pub fn side(&self, at: DVec3, place: &Place) -> Side {
        Side {
            on: Some(Thing::Soft(self.on)),
            at: at - (place.way * place.off).as_dvec3(),
            off: place.off,
            out: place.out,
        }
    }

    /// Which side of a sheet that place is seen from: 1 for its front, -1 for its back, and between those round its edge.
    pub fn front(&self, place: &Place, when: f32) -> Option<f32> {
        self.cover.thick?;
        Some(self.at(place, when).1.dot(place.out))
    }

    /// Numbers of which one changes if any of its corners is elsewhere at the end of the tick.
    pub fn mark(&self) -> impl Iterator<Item = u32> {
        let id = [self.on.slot, self.on.born];
        let each = self.now.corners.iter().flat_map(Vec3::to_array);
        id.into_iter().chain(each.map(f32::to_bits))
    }

    /// How far the place goes in the tick.
    pub fn speed(&self, place: &Place) -> Vec3 {
        let ends = [&self.was, &self.now].map(|laid| three(&laid.corners, place.face));
        blend(ends[1], place.shares) - blend(ends[0], place.shares)
    }

    /// How fast the place goes that something at `at` lies on at the end of the tick, with the way `out` of it, if the places of its soft piece go as `speeds` has them.
    pub fn goes(&self, at: DVec3, out: Vec3, speeds: &[Vec3]) -> Option<Vec3> {
        let place = self.lies(at, out, 1.0)?;
        let each = place.face.map(|at| {
            let on = usize::try_from(at).ok();
            let on = on.and_then(|at| self.cover.corners.get(at));
            on.map_or(Vec3::ZERO, |on| on.blend(speeds))
        });
        Some(blend(each, place.shares))
    }

    /// The place of it that something at `at` lies on after a share of the tick, with the way `out` of it.
    pub fn lies(&self, at: DVec3, out: Vec3, when: f32) -> Option<Place> {
        self.nearest(at, at + out.as_dvec3(), when, NEARBY)
    }

    /// Hands over the places of the soft piece that hold up its outside near `at` at the end of the tick, and how much each does.
    pub fn bears(&self, at: DVec3, reach: f32, mut takes: impl FnMut(&Bound, f32)) {
        if let Some(place) = self.nearest(at, at, 1.0, reach) {
            self.hangs(&place, &mut takes);
        }
    }

    /// The same for a place that is known.
    pub fn hangs(&self, place: &Place, mut takes: impl FnMut(&Bound, f32)) {
        for (corner, share) in place.face.into_iter().zip(place.shares) {
            let corner = usize::try_from(corner).ok();
            if let Some(on) = corner.and_then(|own| self.cover.corners.get(own)) {
                takes(on, share);
            }
        }
    }

    fn place(&self, face: [u32; 3], seen: &Seen, when: f32) -> Place {
        let mut place = Place {
            face,
            shares: seen.shares,
            off: seen.far,
            way: seen.way,
            out: Vec3::ZERO,
        };
        let (_, out) = self.at(&place, when);
        let flat = seen.before.abs() >= seen.far * EVEN || seen.far <= FLUSH;
        let behind = seen.before.is_sign_negative();
        if let Some(thick) = self.cover.thick {
            place.off -= thick;
            let side = if behind { -out } else { out };
            place.out = if flat { side } else { seen.way };
        } else if behind {
            (place.off, place.way, place.out) = (-seen.far, -seen.way, out);
        } else {
            place.out = if flat { out } else { seen.way };
        }
        place
    }

    fn found(&self, at: DVec3, when: f32, most: f32) -> Option<([u32; 3], Seen)> {
        self.about(at, when, [most, f32::INFINITY])
    }

    fn about(&self, at: DVec3, when: f32, [most, sure]: [f32; 2]) -> Option<([u32; 3], Seen)> {
        let guess = self.tree.guess(at);
        let guess = guess.and_then(|own| self.cover.faces.get(own)).copied();
        let first = guess.and_then(|face| {
            let corners = self.face(face, at, when);
            let place = facet::near(corners);
            Some((face, corners, place)).filter(|own| own.2.1.length() <= most)
        });
        let far = first.map_or(most, |own| own.2.1.length() + TOUCH);
        let most = Cell::new(far.min(most));
        let spare = |most: f32| (most - sure).max(0.0);
        let near = |[low, high]: Room| {
            let off = (at - at.clamp(low, high)).as_vec3();
            let most = most.get() - ABOUT * spare(most.get());
            off.length_squared() <= most * most
        };
        let first = first.filter(|_| spare(most.get()) != 0.0);
        let mut best = first.map(|(face, corners, place)| (face, facet::seen(corners, place)));
        for face in self.tree.seek(near) {
            let Some(face) = self.cover.faces.get(face) else {
                continue;
            };
            let corners = self.face(*face, at, when);
            let place = facet::near(corners);
            if place.1.length_squared() > most.get() * most.get() {
                continue;
            }
            let seen = facet::seen(corners, place);
            let nearer = best.is_none_or(|(_, last)| {
                let alike = (seen.far - last.far).abs() <= TOUCH;
                let squarer = seen.before.abs().total_cmp(&last.before.abs()).is_gt();
                if alike {
                    squarer
                } else {
                    seen.far.total_cmp(&last.far).is_lt()
                }
            });
            if nearer {
                most.set(seen.far + TOUCH);
                best = Some((*face, seen));
            }
        }
        best
    }

    /// Whether `at` may be in it in the tick. Nothing is in a sheet.
    pub fn may_hold(&self, at: DVec3) -> bool {
        let [low, high] = self.room();
        self.cover.thick.is_none() && at.cmpge(low).all() && at.cmple(high).all()
    }

    /// The place of it nearest to `at` after a share of the tick, if its outside is no further off than `reach` or `at` is in it. Of a sheet it is on the side that `eye` is on.
    pub fn nearest(&self, at: DVec3, eye: DVec3, when: f32, reach: f32) -> Option<Place> {
        let most = (reach + self.thick()).max(CLOSE);
        let near = self.found(at, when, most);
        let deep = || self.found(at, when, f32::INFINITY);
        let (face, mut seen) = near.or_else(|| self.may_hold(at).then(deep)?)?;
        if self.cover.thick.is_some() {
            let front = front(self.face(face, at, when));
            let eyed = seen.before + (eye - at).as_vec3().dot(front);
            if eyed.is_sign_negative() != seen.before.is_sign_negative() {
                (seen.way, seen.before, seen.far) = (-seen.way, -seen.before, -seen.far);
            }
        }
        let place = self.place(face, &seen, when);
        (place.off <= reach).then_some(place)
    }

    fn holds(&self, at: DVec3, when: f32) -> bool {
        let faces = self.cover.faces.iter();
        let out: i32 = faces.map(|face| leaves(self.face(*face, at, when))).sum();
        out != 0
    }

    /// The same as `nearest` for what may be far from it, where the triangle that is nearest does not tell for sure whether `at` is in it. Of what is flat it is none if `at` is further off than `reach`, on whichever side.
    pub fn beside(&self, at: DVec3, when: f32, reach: f32) -> Option<Place> {
        let near = self.found(at, when, (reach + self.thick()).max(CLOSE));
        let deep = || {
            let inside = !self.cover.flat && self.may_hold(at) && self.holds(at, when);
            inside.then(|| self.found(at, when, f32::INFINITY))?
        };
        self.faced(at, when, near.or_else(deep)?, reach)
    }

    /// The same for a place that is no deeper in it than `reach`. What is further off than `sure` may have a place that is a little further than the nearest.
    pub fn close(&self, at: DVec3, when: f32, [reach, sure]: [f32; 2]) -> Option<Place> {
        let most = (reach + self.thick()).max(CLOSE);
        let near = self.about(at, when, [most, sure + self.thick()])?;
        self.faced(at, when, near, reach)
    }

    fn faced(
        &self,
        at: DVec3,
        when: f32,
        (face, seen): ([u32; 3], Seen),
        reach: f32,
    ) -> Option<Place> {
        let mut place = self.place(face, &seen, when);
        if self.cover.thick.is_none() && place.off < 0.0 && !self.holds(at, when) {
            (place.off, place.way) = (-place.off, -place.way);
            place.out = place.way;
        }
        (place.off <= reach).then_some(place)
    }

    /// Where a ball first touches it on its way, which it goes from one share of the tick to another, and after which share of that way. A ball whose middle is in it touches it at once. A point goes in only through its front.
    pub fn meets(&self, path: &Path, radius: f32, whens: [f32; 2]) -> Option<(f32, Place)> {
        let [from, to] = whens;
        let when = |share: f32| from + (to - from) * share;
        let size = radius + self.thick();
        if radius > 0.0
            && let Some(place) = self.nearest(path.from, path.from, from, 0.0)
        {
            return Some((0.0, place));
        }
        let [low, high] = path.bounds();
        let round = DVec3::splat(radius.into());
        let each = self.tree.within(low - round, high + round);
        let each = each.filter_map(|at| {
            let face = *self.cover.faces.get(at)?;
            let share = if size > 0.0 {
                self.touched(face, path, size, whens)
            } else {
                entered(self.face(face, path.from, from), path.by(1.0))
            };
            Some((share?, face))
        });
        let (share, face) = each.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let corners = self.face(face, path.at(share), when(share));
        let seen = facet::seen(corners, facet::near(corners));
        Some((share, self.place(face, &seen, when(share))))
    }

    fn touched(&self, face: [u32; 3], path: &Path, size: f32, [from, to]: [f32; 2]) -> Option<f32> {
        let ends = [0.0, 1.0].map(|when| self.face(face, path.from, when));
        let [was, now] = ends;
        let goes = [now[0] - was[0], now[1] - was[1], now[2] - was[2]];
        let goes = goes.map(|own| own * (to - from));
        let look = |share: f32| {
            let at = path.by(share);
            let when = from + (to - from) * share;
            let corners = self.face(face, path.from, when).map(|own| own - at);
            let seen = facet::seen(corners, facet::near(corners));
            let fast = goes.map(|own| own.dot(seen.way));
            Look {
                gap: seen.far - size,
                out: seen.way,
                speed: blend(goes, seen.shares),
                comes: [fast[0].max(fast[1]).max(fast[2]), 0.0],
            }
        };
        swept(path, [TOUCH, size], look)
    }

    /// Where something at `at`, whose nearest place this is, is after another share of the tick if it goes along, and how it has turned since.
    pub fn carries(&self, place: &Place, at: DVec3, [from, to]: [f32; 2]) -> (DVec3, Quat) {
        let [(was, before), (now, after)] = [from, to].map(|when| self.at(place, when));
        let turn = Quat::arc(before, after);
        (now + turn.turns((at - was).as_vec3()).as_dvec3(), turn)
    }
}
