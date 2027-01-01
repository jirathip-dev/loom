use crate::{Tick, World};

/// One tick's systems, run once each on one thread in the order given.
pub struct Runner(Vec<fn(&mut World)>);

impl Runner {
    /// A runner over `systems`, in the order they are listed.
    #[must_use]
    pub fn new(systems: &[fn(&mut World)]) -> Self {
        Self(systems.to_vec())
    }

    /// Runs every system once, then advances the world's `Tick` by one.
    pub fn step(&mut self, world: &mut World) {
        for system in &self.0 {
            system(world);
        }
        let tick = world.get_resource().copied().unwrap_or_default();
        world.insert_resource(Tick::next(tick));
    }
}
