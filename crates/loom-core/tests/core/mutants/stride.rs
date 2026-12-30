use crate::cases::Cases;
use glam::{DVec2, DVec3, Vec2, Vec3};
use loom_core::{Around, Body, Footing, Gait, Solid, Wish};
use std::cell::Cell;

const SKIN: f64 = 0.001_000_000_047_497_451_3;
const FOOT: f64 = 0.449_999_988_079_071_04;
const DIAGONAL: f64 = 0.707_000_017_166_137_7;
const ROUNDING: f64 = 3e-6;

const GAIT: Gait = Gait {
    radius: 0.25,
    step: 0.25,
    gravity: 16.0,
    grip: 1e6,
    air_grip: 1e6,
    swim: 1.0,
    wade: 0.5,
    height: 1.5,
    jump: 7.4,
};

struct Land {
    base: f32,
    tilt: Vec2,
    patches: Vec<Patch>,
}

#[derive(Clone, Copy, Debug)]
struct Patch {
    centre: DVec2,
    past: Option<DVec2>,
    radius: f64,
    height: f32,
}

impl Land {
    fn at(&self, at: DVec2, near: impl Fn(f64)) -> f32 {
        let mut height = self.base;
        for patch in &self.patches {
            let off = at - patch.centre;
            let inside = patch
                .past
                .map_or(patch.radius - off.length(), |way| off.dot(way));
            if inside != 0.0 {
                near(inside);
            }
            if inside > 0.0 {
                height = patch.height;
            }
        }
        height + self.tilt.dot(at.as_vec2())
    }
}

struct Place<'a> {
    land: &'a Land,
    solids: &'a [Solid],
    water: Option<f32>,
}

struct Plain<'a> {
    place: &'a Place<'a>,
    radius: f64,
    height: f64,
    step: f64,
    from: DVec2,
    feet: f64,
    reach: f64,
    crest: f64,
    stuck: bool,
    closest: Cell<f64>,
}

fn ring() -> [DVec2; 8] {
    let first = [DVec2::X, DVec2::splat(DIAGONAL)];
    std::array::from_fn(|n| (0..n / 2).fold(first[n % 2], |way, _| way.perp()))
}

impl Plain<'_> {
    fn note(&self, gap: f64) {
        self.closest.set(self.closest.get().min(gap.abs()));
    }

    fn over(&self, a: f64, b: f64) -> bool {
        let held = a.is_infinite() || (a * 4096.0).fract() == 0.0;
        let apart = (a - b).abs();
        if apart > 0.0 || !held {
            self.note(apart);
        }
        a > b
    }

    fn ground(&self, at: DVec2) -> Option<f64> {
        let height = self.place.land.at(at, |gap| self.note(gap));
        height.is_finite().then_some(height.into())
    }

    fn gap(&self, solid: &Solid, at: DVec2) -> (f64, DVec2) {
        let along = solid.along.as_dvec2();
        let aside = DVec2::new(-along.y, along.x);
        let off = at - solid.centre.as_dvec2();
        let own = [off.dot(along), off.dot(aside)];
        let half = solid.half.as_dvec2().to_array();
        let past = [own[0].abs() - half[0], own[1].abs() - half[1]];
        let sign = own.map(|own| 1.0_f64.copysign(own));
        if along.x * along.y != 0.0 {
            for own in own {
                self.note(own);
            }
        }
        let round = f64::from(solid.round);
        let turned = |x: f64, y: f64| along * (x * sign[0]) + aside * (y * sign[1]);
        let outside = past.map(|past| self.over(past, 0.0));
        if outside == [true; 2] {
            let far = past[0].hypot(past[1]);
            (far - round, turned(past[0] / far, past[1] / far))
        } else if self.over(past[0], past[1]) {
            (past[0] - round, turned(1.0, 0.0))
        } else {
            (past[1] - round, turned(0.0, 1.0))
        }
    }

    fn near(&self, solid: &Solid, at: DVec2, far: f64) -> bool {
        self.over(far, self.gap(solid, at).0)
    }

    fn overhead(&self, solid: &Solid) -> bool {
        let most = self.step.min(self.height / 2.0);
        self.over(solid.low.into(), self.feet + most)
    }

    fn top(&self, at: DVec2, most: f64) -> f64 {
        let mut top = f64::NEG_INFINITY;
        for solid in self.place.solids {
            let high = f64::from(solid.high);
            if !self.over(high, most) && self.near(solid, at, self.radius - SKIN) {
                top = top.max(high);
            }
        }
        top
    }

    fn floor(&self, at: DVec2, most: f64) -> f64 {
        let leaves_a_wall = self.stuck && self.walled(at);
        let slope = if leaves_a_wall {
            most.min(self.feet + SKIN)
        } else {
            most
        };
        let mut floor = self.ground(at).unwrap_or(self.feet);
        for way in ring() {
            if let Some(height) = self.ground(at + way * self.radius * FOOT)
                && !self.over(height, slope)
            {
                floor = floor.max(height);
            }
        }
        floor.max(self.top(at, most.min(self.feet + self.step)))
    }

    fn ceiling(&self, at: DVec2) -> f64 {
        let mut low = f64::INFINITY;
        for solid in self.place.solids {
            if self.overhead(solid) && self.near(solid, at, self.radius) {
                low = low.min(solid.low.into());
            }
        }
        low
    }

    fn steep(&self, at: DVec2) -> bool {
        self.ground(at)
            .is_none_or(|height| self.over(height, self.crest))
    }

    fn walled(&self, at: DVec2) -> bool {
        let steep = ring().map(|way| self.steep(at + way * self.radius));
        self.ground(at).is_none() || steep.contains(&true)
    }

    fn blocks(&self, solid: &Solid) -> bool {
        let head = self.feet + self.height - 2.0 * SKIN;
        let under = self.overhead(solid) && self.near(solid, self.from, self.radius - SKIN);
        self.over(solid.high.into(), self.reach) && self.over(head, solid.low.into()) && !under
    }

    fn ledge(&self, stood: f64) -> Option<f64> {
        let under = self.reach - self.step;
        let mut best: Option<f64> = None;
        for share in [0.5, 1.0] {
            for way in ring() {
                let at = self.from + way * self.radius * share;
                let Some(height) = self.ground(at) else {
                    continue;
                };
                let most = height.min(stood) + self.step + SKIN;
                let level = ring().iter().all(|way| {
                    let edge = self.ground(at + *way * self.radius);
                    edge.is_some_and(|edge| !self.over(edge, most))
                });
                let far = (height - stood).abs();
                let fits = self.over(height, under) && !self.over(far, self.step + SKIN);
                if level && fits && best.is_none_or(|best| self.over((best - stood).abs(), far)) {
                    best = Some(height);
                }
            }
        }
        best
    }

    fn hold(&mut self, footing: Footing, stood: f64) -> f64 {
        self.reach = match footing {
            Footing::Ground => {
                let level = self.ground(self.from).unwrap_or(self.feet);
                let top = self.top(self.from, self.feet + SKIN);
                level.max(top).min(self.feet) + self.step
            }
            Footing::Water => self.feet + self.step,
            Footing::Air => self.feet + self.step / 2.0,
        };
        self.crest = self.reach;
        self.stuck = self.walled(self.from);
        if footing != Footing::Ground {
            return self.feet;
        }
        let (high, hangs) = (self.feet + self.step, self.over(self.feet, self.reach));
        if !hangs && !self.stuck {
            return self.feet;
        }
        match self.ledge(stood) {
            Some(ledge) if hangs || !self.over(ledge, high) => {
                (self.reach, self.crest) = (high, ledge + self.step);
                ledge
            }
            _ => stood,
        }
    }

    fn pushed(&self, mut at: DVec2) -> DVec2 {
        for _ in 0..4 {
            for solid in self.place.solids {
                let (gap, out) = self.gap(solid, at);
                if self.blocks(solid) && self.over(self.radius, gap) {
                    at += out * (self.radius - gap + SKIN);
                }
            }
        }
        at
    }

    fn sinks(&self, to: DVec2) -> bool {
        let lower = match (self.ground(self.from), self.ground(to)) {
            (Some(here), there) => there.is_some_and(|there| !self.over(there, here + SKIN)),
            (None, there) => there.is_none_or(|there| !self.over(there, self.crest)),
        };
        let eases = ring().map(|way| {
            let out = way * self.radius;
            let here = self.ground(self.from + out);
            let there = self.ground(to + out);
            let both = here.zip(there);
            let level = both.is_some_and(|(a, b)| !self.over(b, a + SKIN));
            here.is_none() || !self.steep(to + out) || level
        });
        let floor = self.floor(to, self.most());
        self.stuck && lower && !self.over(floor, self.feet + SKIN) && !eases.contains(&false)
    }

    fn most(&self) -> f64 {
        self.crest.max(self.feet + self.step)
    }

    fn leaves(&self, solid: &Solid, to: DVec2) -> bool {
        let least = self.gap(solid, self.from).0.min(self.radius - SKIN);
        !self.over(least, self.gap(solid, to).0)
    }

    fn recedes(&self, to: DVec2) -> bool {
        let eases = |out: DVec2| match (self.ground(self.from + out), self.ground(to + out)) {
            (_, None) => false,
            (here, Some(there)) => !self.over(there, here.unwrap_or(self.feet).max(self.feet)),
        };
        let foot = ring().map(|way| eases(way * self.radius * FOOT));
        let tops = self.place.solids.iter().all(|solid| {
            let high = f64::from(solid.high);
            let within =
                !self.over(self.feet + SKIN, high) && !self.over(high, self.feet + self.step);
            !within || self.leaves(solid, to)
        });
        eases(DVec2::ZERO) && !foot.contains(&false) && tops
    }

    fn apart(&self, to: DVec2) -> bool {
        let mut solids = self.place.solids.iter();
        solids.all(|solid| !self.blocks(solid) || self.leaves(solid, to))
    }

    fn open(&self, to: DVec2) -> bool {
        let floor = self.floor(to, self.most());
        let room = !self.over(floor + self.height, self.ceiling(to) + SKIN);
        let roomy = !self.over(floor, self.feet) || room || self.recedes(to);
        (!self.walled(to) || self.sinks(to)) && self.apart(to) && roomy
    }

    fn walls(&self, at: DVec2) -> [Option<f64>; 8] {
        ring().map(|way| {
            let edge = self.ground(at + way * self.radius)?;
            let wall = self.over(edge, self.crest);
            Some(if wall { edge - self.crest } else { 0.0 })
        })
    }

    fn slips(&self, to: DVec2) -> Option<f64> {
        let (here, there) = (self.ground(self.from)?, self.ground(to)?);
        let (mut before, mut after, mut height) = (0.0, 0.0, there);
        for (own, met) in self.walls(self.from).into_iter().zip(self.walls(to)) {
            if own.is_some() && met.is_none() {
                return None;
            }
            if own == Some(0.0) && self.over(met?, self.radius / 2.0) {
                return None;
            }
            before += own.unwrap_or(0.0);
            after += met.unwrap_or(0.0);
            height += met.unwrap_or(self.radius).min(self.radius);
        }
        let falls = here - there - ((after - before) / 8.0).max(0.0);
        let down = self.over(falls, 0.1 * self.from.distance(to));
        let lifts = self.over(self.floor(to, self.most()), self.feet + SKIN);
        (down && !lifts && self.apart(to)).then_some(height)
    }

    fn slipped(&self, by: DVec2) -> Option<DVec2> {
        let here = self.ground(self.from)?;
        if !self.stuck || self.over(here, self.feet + SKIN) {
            return None;
        }
        let ways = ring().into_iter().filter(|way| self.over(way.dot(by), 0.0));
        let ends: Vec<_> = ways
            .map(|way| self.from + way * by.length())
            .filter_map(|to| Some((self.slips(to)?, to)))
            .collect();
        let least = ends
            .iter()
            .fold(f64::INFINITY, |least, (h, _)| least.min(*h));
        let mut best: Option<(f64, DVec2)> = None;
        for (height, to) in ends {
            let along = (to - self.from).normalize().dot(by);
            if !self.over(height, least + SKIN)
                && best.is_none_or(|(most, _)| !self.over(most, along))
            {
                best = Some((along, to));
            }
        }
        best.map(|(_, to)| to)
    }

    fn free(&self, to: DVec2) -> Option<DVec2> {
        let pushed = self.pushed(to);
        if self.open(pushed) {
            return Some(pushed);
        }
        self.open(to).then_some(to)
    }

    fn crossing(&self, at: DVec2, mut steep: DVec2, mut open: DVec2) -> DVec2 {
        for _ in 0..12 {
            let mid = (steep + open).normalize();
            if self.steep(at + mid * self.radius) {
                steep = mid;
            } else {
                open = mid;
            }
        }
        open
    }

    fn edges(&self, at: DVec2) -> Vec<DVec2> {
        let round = ring();
        let steep = round.map(|way| self.steep(at + way * self.radius));
        let mut outs = Vec::new();
        for i in 0..8 {
            if steep[i] || !steep[(i + 1) % 8] {
                continue;
            }
            let on = |n: usize| (i + n) % 8;
            let end = (2..=8).find(|n| !steep[on(*n)]).unwrap();
            let near = self.crossing(at, round[on(1)], round[i]);
            let far = self.crossing(at, round[on(end - 1)], round[on(end)]);
            outs.push(-(near + far).normalize_or_zero());
        }
        outs
    }

    fn slid(&self, by: DVec2, out: DVec2) -> Option<DVec2> {
        let slide = by - out * by.dot(out).min(0.0);
        [0.0, 0.1_f32, 0.4].into_iter().find_map(|lean| {
            let leant = slide + out * f64::from(lean) * slide.length();
            let much = by.length() / leant.length().max(by.length()).max(1e-300);
            self.free(self.from + leant * much)
        })
    }

    fn end_of(&self, by: DVec2) -> DVec2 {
        let goal = self.from + by;
        if let Some(to) = self.free(goal) {
            return to;
        }
        let mut outs = self.edges(self.pushed(goal));
        for solid in self.place.solids {
            let (gap, out) = self.gap(solid, goal);
            if self.blocks(solid) && self.over(self.radius, gap) {
                outs.push(out);
            }
        }
        let mut ends: Vec<_> = outs.iter().filter_map(|out| self.slid(by, *out)).collect();
        let straight = [DVec2::new(by.x, 0.0), DVec2::new(0.0, by.y)];
        let straight = straight.map(|part| self.free(self.from + part));
        ends.extend(straight.into_iter().flatten());
        let (mut best, mut most) = (self.from, 0.0);
        for end in ends {
            let gain = (end - self.from).dot(by);
            if best == self.from && end != best {
                self.note(gain - most);
            }
            if self.over(gain, most) {
                (best, most) = (end, gain);
            }
        }
        best
    }

    fn raised(
        &self,
        body: &Body,
        (line, wade): (Option<f64>, f64),
        (floor, most): (f64, f64),
        dt: f64,
    ) -> (f64, f64, Footing) {
        let feet = self.feet;
        let (mut rise, mut footing, mut high) = (f64::from(body.velocity.y), body.footing, feet);
        match (footing, line) {
            (Footing::Ground, None) if !self.over(feet - floor, self.step) => {
                (high, rise) = (floor, 0.0);
            }
            (Footing::Water, Some(line)) => {
                rise += (30.0 * (line - feet) - 9.0 * rise) * dt;
                high += rise * dt;
            }
            _ => {
                rise -= f64::from(GAIT.gravity) * dt;
                high += rise * dt;
                footing = Footing::Air;
                if let Some(line) = line
                    && !self.over(high, line)
                    && !self.over(rise, 0.0)
                {
                    (high, rise, footing) =
                        (high.max(line - wade / 2.0), rise / 4.0, Footing::Water);
                }
            }
        }
        if self.over(high, most) {
            (high, rise) = (most, rise.min(0.0));
        }
        if high.total_cmp(&floor).is_eq() || !self.over(high, floor) {
            high = floor;
            if footing != Footing::Air || !self.over(rise, 0.0) {
                rise = 0.0;
                footing = line.map_or(Footing::Ground, |_| Footing::Water);
            }
        }
        (high, rise, footing)
    }
}

struct After {
    at: DVec3,
    velocity: DVec3,
    as_fast: Option<DVec3>,
    footing: Footing,
    stood: f64,
    slid: bool,
    closest: f64,
}

fn after(body: &Body, wish: DVec2, gait: &Gait, place: &Place, dt: f64) -> After {
    let feet = f64::from(body.at.y);
    let mut plain = Plain {
        place,
        radius: gait.radius.into(),
        height: gait.height.into(),
        step: gait.step.into(),
        from: DVec2::new(body.at.x.into(), body.at.z.into()),
        feet,
        reach: 0.0,
        crest: 0.0,
        stuck: false,
        closest: Cell::new(f64::INFINITY),
    };
    let stood = plain.hold(body.footing, body.stood.into());
    let by = wish * dt;
    let mut to = plain.end_of(by);
    let creeps = plain.free(plain.from + by).is_none()
        && plain.over(0.1 * by.length_squared(), (to - plain.from).dot(by));
    let slip = (creeps && body.footing == Footing::Ground)
        .then(|| plain.slipped(by))
        .flatten();
    to = slip.unwrap_or(to);
    let moved = (to - plain.from) / dt;
    let top = plain.ceiling(to) - plain.height;
    let floor = plain.floor(to, plain.most().min(feet.max(top + SKIN)));
    let wade = f64::from(gait.wade);
    let deep = |water: &f64| plain.over(water - floor, wade);
    let water = place.water.map(f64::from).filter(deep);
    let line = water.map(|water| water - wade);
    let (at, rise, footing) = plain.raised(body, (line, wade), (floor, top.max(feet)), dt);
    let (kept, other) = if plain.over(wish.length(), moved.length()) {
        (moved, wish)
    } else {
        (wish, moved)
    };
    let even = (wish.length() - moved.length()).abs() < ROUNDING;
    After {
        at: DVec3::new(to.x, at, to.y),
        velocity: DVec3::new(kept.x, rise, kept.y),
        as_fast: even.then_some(DVec3::new(other.x, rise, other.y)),
        footing,
        stood,
        slid: slip.is_some(),
        closest: plain.closest.get(),
    }
}

fn eighths(cases: &mut Cases, from: i16, to: i16) -> f32 {
    let span = u16::try_from(to - from + 1).unwrap();
    f32::from(from + i16::try_from(cases.below(span)).unwrap()) / 8.0
}

fn way(cases: &mut Cases) -> Vec2 {
    let (x, y, odd) = (Vec2::X, Vec2::Y, Vec2::new(0.6, 0.8));
    let turned = [x, y, -x, -y, odd, odd.perp()];
    cases.pick(&turned).normalize()
}

const HEIGHTS: [f32; 10] = {
    let (a, b, c) = (0.125, 0.25, 0.375);
    [-1.0, -c, -b, -a, 0.0, a, b, c, 1.0, f32::NAN]
};

fn land(cases: &mut Cases) -> Land {
    let many = cases.below(5);
    let patch = |cases: &mut Cases| {
        let centre = Vec2::new(eighths(cases, -6, 6), eighths(cases, -6, 6));
        Patch {
            centre: centre.as_dvec2(),
            past: (cases.below(3) > 0).then(|| way(cases).as_dvec2()),
            radius: eighths(cases, 1, 6).into(),
            height: cases.pick(&HEIGHTS),
        }
    };
    Land {
        base: cases.pick(&[0.0, 0.0, 0.0, 0.0, 0.125, f32::NAN]),
        tilt: Vec2::ZERO,
        patches: (0..many).map(|_| patch(cases)).collect(),
    }
}

fn solid(cases: &mut Cases) -> Solid {
    let centre = Vec2::new(eighths(cases, -8, 8), eighths(cases, -8, 8));
    let tall = cases.pick(&[
        [-1.0, 0.125],
        [-1.0, 0.25],
        [-1.0, 0.375],
        [-1.0, 3.0],
        [0.25, 0.5],
        [0.375, 3.0],
        [1.25, 1.5],
        [1.375, 1.625],
        [1.5, 2.0],
        [1.625, 2.0],
        [1.75, 2.0],
    ]);
    if cases.below(3) == 0 {
        return Solid::post(centre, eighths(cases, 1, 4), tall);
    }
    let half = Vec2::new(eighths(cases, 1, 8), eighths(cases, 1, 8));
    Solid::block(centre, half, way(cases), tall)
}

fn standing(cases: &mut Cases, from: Vec2, own: f32) -> Body {
    let feet = cases.pick(&[own, own, 0.0, 0.0, 0.125, 0.25, 0.375, 0.5]);
    let feet = if feet.is_finite() { feet } else { 0.0 };
    let mut body = Body::new(Vec3::new(from.x, feet, from.y));
    let (ground, air, water) = (Footing::Ground, Footing::Air, Footing::Water);
    body.footing = cases.pick(&[ground, ground, air, water]);
    body.stood = feet + cases.pick(&[0.0, 0.0, 0.125, 0.25, 0.375, -0.125, -0.25]);
    body.velocity.y = cases.pick(&[0.0, 0.0, 2.0, -2.0]);
    body
}

fn wished(cases: &mut Cases) -> Vec2 {
    let speed = cases.pick(&[0.0, 1.0, 2.0, 4.0, 7.5]);
    let turned = Vec2::from_angle(f32::from(cases.below(1_000)) * 0.0063);
    let straight = way(cases);
    cases.pick(&[turned, straight]) * speed
}

fn compared(
    case: usize,
    body: &mut Body,
    velocity: Vec2,
    gait: &Gait,
    place: &Place,
) -> Option<After> {
    let (dt, land, solids, water) = (1.0 / 64.0, place.land, place.solids, place.water);
    let want = after(body, velocity.as_dvec2(), gait, place, f64::from(dt));
    if want.closest < ROUNDING {
        return None;
    }
    let around = Around {
        ground: &|at| land.at(at.as_dvec2(), |_| ()),
        water: &|_| water,
        solids,
    };
    let before = *body;
    let wish = Wish {
        velocity,
        jump: false,
    };
    body.step(wish, gait, &around, dt);
    let off = body.at.as_dvec3().distance(want.at);
    let velocities = [Some(want.velocity), want.as_fast].into_iter().flatten();
    let faster = velocities
        .map(|velocity| body.velocity.as_dvec3().distance(velocity))
        .fold(f64::INFINITY, f64::min);
    let stood = (f64::from(body.stood) - want.stood).abs();
    assert!(
        off < 1e-5 && faster < 1e-3 && stood < 1e-6 && body.footing == want.footing,
        "case {case}: {before:?} by {velocity}, {:?} {:?} {solids:?} {water:?}\n{body:?}\nnot {} {} {:?} {}",
        land.tilt,
        land.patches,
        want.at,
        want.velocity,
        want.footing,
        want.stood,
    );
    Some(want)
}

#[test]
fn a_step_among_edges_and_solids_ends_where_a_second_account_says() {
    let mut cases = Cases::new(238);
    let (mut told, mut close, mut held) = (0, 0, 0);
    for case in 0..60_000 {
        let gait = Gait {
            height: cases.pick(&[0.375, 1.5]),
            ..GAIT
        };
        let land = land(&mut cases);
        let many = cases.below(4);
        let solids: Vec<Solid> = (0..many).map(|_| solid(&mut cases)).collect();
        let water = cases.pick(&[None, None, None, Some(0.25), Some(0.75)]);
        let place = Place {
            land: &land,
            solids: &solids,
            water,
        };
        let from = Vec2::new(eighths(&mut cases, -2, 2), eighths(&mut cases, -2, 2));
        let mut body = standing(&mut cases, from, land.at(from.as_dvec2(), |_| ()));
        let velocity = wished(&mut cases);
        if compared(case, &mut body, velocity, &gait, &place).is_none() {
            close += 1;
            continue;
        }
        told += 1;
        held += i32::from((body.stood - body.at.y).abs() > 0.0 && body.footing == Footing::Ground);
    }
    let many = told > 30_000 && held > 9_000;
    assert!(many, "{told} told, {close} too close, {held} held");
}

#[test]
fn a_body_wedged_on_a_slope_ends_where_a_second_account_says() {
    let mut cases = Cases::new(341);
    let (mut told, mut slid) = (0, 0);
    for case in 0..280_000 {
        let steep = [
            -4.0, -3.0, -2.0, -2.0, -1.0, -0.125, 0.0, 0.0625, 0.5, 1.0, 2.0, 3.0,
        ];
        let mut land = Land {
            base: 0.0,
            tilt: Vec2::new(cases.pick(&steep), cases.pick(&steep)),
            patches: Vec::new(),
        };
        for _ in 0..2 + cases.below(3) {
            let centre = Vec2::new(eighths(&mut cases, -3, 3), eighths(&mut cases, -3, 3));
            land.patches.push(Patch {
                centre: centre.as_dvec2(),
                past: (cases.below(3) > 0).then(|| way(&mut cases).as_dvec2()),
                radius: eighths(&mut cases, 1, 3).into(),
                height: cases.pick(&[-0.5, 0.125, 0.28125, 0.3125, 0.34375, 0.375, 0.5, 1.0]),
            });
        }
        let from = Vec2::new(eighths(&mut cases, -2, 2), eighths(&mut cases, -2, 2));
        let own = land.at(from.as_dvec2(), |_| ());
        let feet = own + cases.pick(&[0.0, 0.0, 0.125, 0.1875]);
        let mut body = Body::new(Vec3::new(from.x, feet, from.y));
        let box_top = cases.pick(&[feet, feet - 0.125, feet + 0.125, feet + 1.0]);
        let mut block = solid(&mut cases);
        (block.low, block.high) = (-3.0, box_top);
        let solids = if cases.below(3) == 0 {
            vec![block]
        } else {
            Vec::new()
        };
        let place = Place {
            land: &land,
            solids: &solids,
            water: None,
        };
        let velocity = wished(&mut cases);
        let want = after(&body, velocity.as_dvec2(), &GAIT, &place, 1.0 / 64.0);
        let stays = DVec2::new(want.at.x, want.at.z) == from.as_dvec2();
        if !stays && !want.slid {
            continue;
        }
        if let Some(want) = compared(case, &mut body, velocity, &GAIT, &place) {
            told += 1;
            slid += i32::from(want.slid);
        }
    }
    assert!(told > 12_000 && slid > 2_500, "{told} told, {slid} slid");
}

fn one_step(ground: &dyn Fn(Vec2) -> f32, velocity: Vec2) -> Vec2 {
    let around = Around {
        ground,
        water: &|_| None,
        solids: &[],
    };
    let mut body = Body::new(Vec3::ZERO);
    let jump = false;
    body.step(Wish { velocity, jump }, &GAIT, &around, 1.0 / 64.0);
    Vec2::new(body.at.x, body.at.z)
}

#[test]
fn a_slip_meets_a_new_wall_only_down_a_slope_and_never_a_hole() {
    let walks = |slope: f32, wall: f32, back: f32| {
        let ground = |at: Vec2| match at.x {
            x if x > 0.255 => GAIT.step + wall,
            x if x < -0.2 => 3.0 - x * back,
            x => -x * slope,
        };
        one_step(&ground, Vec2::X).x
    };
    for (slope, wall, back) in [
        (0.11, 0.001, 0.0),
        (0.101, 0.001, 1.0),
        (1.0, 0.11, 0.0),
        (2.0, 0.124, 0.0),
    ] {
        let x = walks(slope, wall, back);
        assert_eq!(x, 1.0 / 64.0, "{slope} {wall} {back}");
    }
    for (slope, wall, back) in [
        (0.0, 0.001, 0.0),
        (0.1, 0.001, 1.0),
        (0.101, 0.001, 0.0),
        (1.0, 0.114, 0.0),
        (2.0, 0.126, 0.0),
        (9.0, 3.0, 0.0),
        (9.0, f32::NAN, 0.0),
        (9.0, f32::NEG_INFINITY, 0.0),
    ] {
        let x = walks(slope, wall, back);
        assert_eq!(x, 0.0, "{slope} {wall} {back}");
    }
}

#[test]
fn a_slip_goes_from_no_wall_into_a_hole_behind_it_nor_over_one() {
    let walks = |behind: f32, under: f32| {
        let ground = |at: Vec2| match at.x {
            x if x > 0.255 => behind,
            x if x > 0.2 => 0.3,
            x if x > 0.01 && at.length() < 0.02 => under,
            x => -x * 2.0,
        };
        one_step(&ground, Vec2::X).x
    };
    assert_eq!(walks(0.31, -0.03), 1.0 / 64.0);
    for hole in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(walks(hole, -0.03), 0.0, "{hole}");
        assert_eq!(walks(0.31, hole), 0.0, "{hole}");
    }
}

#[test]
fn a_body_that_gets_a_tenth_of_the_way_along_a_wall_does_not_slip() {
    let ground = |at: Vec2| match at {
        _ if at.x < -0.2 => 3.0,
        _ if at.y > 0.255 => 0.3,
        _ => at.y * -2.0,
    };
    let along = one_step(&ground, Vec2::new(1.0, 3.0));
    assert_eq!(along, Vec2::new(1.0 / 64.0, 0.0));
    let slipped = one_step(&ground, Vec2::new(0.99, 3.0));
    assert!(slipped.y > 0.03, "{slipped}");
}

#[test]
fn a_push_out_of_a_solid_that_gains_nothing_on_the_wish_is_not_taken() {
    let block = Solid::block(Vec2::NEG_X, Vec2::ONE, Vec2::X, [-1.0, 3.0]);
    let around = Around {
        ground: &|at| if at.y > 0.255 { 3.0 } else { 0.0 },
        water: &|_| None,
        solids: &[block],
    };
    let mut body = Body::new(Vec3::X * 0.2);
    let wish = Wish {
        velocity: Vec2::Y,
        jump: false,
    };
    body.step(wish, &GAIT, &around, 1.0 / 64.0);
    assert_eq!(body.at, Vec3::X * 0.2);
}

#[test]
fn of_slips_about_as_low_the_one_nearest_the_wish_is_taken() {
    for tilt in [-0.01, 0.0, 0.01] {
        let ground = |at: Vec2| match at.length() {
            _ if at.x < -0.24 => 3.0,
            far if far > 0.2502 => 0.3,
            far if far > 0.01 => at.y * tilt - 0.1,
            _ => 0.0,
        };
        assert_eq!(
            one_step(&ground, Vec2::X),
            Vec2::new(1.0 / 64.0, 0.0),
            "{tilt}"
        );
    }
}

#[test]
fn a_solid_that_only_just_misses_a_body_is_not_met() {
    let (skin, gait) = (1e-3_f32, Gait::default());
    let edge = gait.radius - skin;
    let head = gait.height - 2.0 * skin;
    let after = |low: f32, high: f32| {
        let solids = [Solid::post(Vec2::X * edge, 0.0, [low, high])];
        let around = Around {
            ground: &|_| 0.0,
            water: &|_| None,
            solids: &solids,
        };
        let mut body = Body::new(Vec3::ZERO);
        body.step(Wish::default(), &gait, &around, 1.0 / 64.0);
        body.at
    };
    assert_eq!(after(-1.0, 0.125), Vec3::ZERO, "beside its feet");
    assert_eq!(after(head, 3.0), Vec3::ZERO, "beside the top of its head");
    let beside = after(head - 0.25, 3.0);
    assert!(beside.x < 0.0 && beside.y == 0.0, "in its way: {beside}");
}
