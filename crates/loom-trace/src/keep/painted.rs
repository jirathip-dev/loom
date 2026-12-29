use super::{Done, Kept, Walk, all, read, written};
use crate::{Detail, PaintError, Painted};

const PAINTED: u32 = u32::from_le_bytes(*b"LTP4");

impl Kept for u64 {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut halves = [*self, *self >> 32].map(|half| {
            let [a, b, c, d, ..] = half.to_le_bytes();
            u32::from_le_bytes([a, b, c, d])
        });
        halves.walk(by)?;
        let [low, high] = halves.map(Self::from);
        *self = (high << 32) + low;
        Ok(())
    }
}

impl Kept for f64 {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let mut bits = self.to_bits();
        bits.walk(by)?;
        *self = Self::from_bits(bits);
        Ok(())
    }
}

impl Kept for Detail {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            error,
            parts,
            cover,
            normal,
            fibre,
            lies,
            colour,
            errors,
        } = self;
        all([error, parts, cover, normal], by)?;
        all([fibre, lies, colour, errors], by)
    }
}

impl Kept for Painted {
    fn walk(&mut self, by: &mut dyn Walk) -> Done {
        let Self {
            number,
            size,
            light,
            front,
            open,
            detail,
            rays,
            samples,
            grain,
            over,
        } = self;
        all([number, size, light, front, open, detail], by)?;
        all([rays, samples, grain, over], by)
    }
}

impl Painted {
    /// The drawn frame as bytes for a file, so that the film project can finish it on another machine.
    pub fn into_bytes(self) -> Result<Vec<u8>, PaintError> {
        written(PAINTED, self)
    }

    /// The drawn frame that `into_bytes` wrote.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PaintError> {
        read(PAINTED, bytes)
    }
}
