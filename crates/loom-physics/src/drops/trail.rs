use super::one::Bed;
use glam::DVec3;

/// A drop on what it lies on: where that is by the end of the tick, half as wide as it lies there, and the radius of the ball it would be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    pub bed: Bed,
    pub at: DVec3,
    pub wide: f32,
    pub radius: f32,
}

/// What a drop did: it landed and wets as far round itself for a moment as is told, ran to where it is now, let go of what it lay on, or became one with the larger drop of a number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Lands(Rest, f32),
    Runs(Rest),
    Leaves,
    Joins(u32),
}

/// What the drop of this number did, and when: how many seconds before the end of a step, and once it is told, how many after the start of the tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    pub name: u32,
    pub when: f32,
    pub deed: Deed,
}

/// All that the drops of a tick did where they lie, in the order they did it.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    each: Vec<Told>,
}

impl Trail {
    pub fn tell(&mut self, name: u32, left: f32, deed: Deed) {
        let when = left;
        self.each.push(Told { name, when, deed });
    }

    /// Takes in what was done in a step that ends `end` seconds after the start of a tick of `dt` seconds, but for what was told with `told` seconds of the step left, or before.
    pub fn follow(&mut self, step: Self, told: f32, [end, dt]: [f32; 2]) {
        let new = step.each.into_iter().filter(|own| own.when < told);
        let first = self.each.len();
        self.each.extend(new.map(|own| Told {
            when: (end - own.when).clamp(0.0, dt),
            ..own
        }));
        if let Some(new) = self.each.get_mut(first..) {
            new.sort_by(|a, b| a.when.total_cmp(&b.when));
        }
    }

    pub fn each(&self) -> &[Told] {
        &self.each
    }

    pub fn clear(&mut self) {
        self.each.clear();
    }
}
