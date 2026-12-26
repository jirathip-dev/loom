use crate::Actions;

pub struct Pads;

impl Pads {
    pub fn new() -> Self {
        Self
    }

    #[expect(clippy::unused_self, reason = "one signature on every platform")]
    pub fn poll<A: Copy + Ord>(&mut self, _: &mut Actions<A>) {}
}
