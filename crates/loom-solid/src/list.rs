use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    ops::{Index, IndexMut},
};

/// A list that is read by numbers it gave out itself, or that were counted from its length.
#[derive(Clone, Debug, PartialEq)]
pub struct List<T> {
    pub all: Vec<T>,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self { all: Vec::new() }
    }
}

impl<T> From<Vec<T>> for List<T> {
    fn from(all: Vec<T>) -> Self {
        Self { all }
    }
}

impl<T> FromIterator<T> for List<T> {
    fn from_iter<I: IntoIterator<Item = T>>(all: I) -> Self {
        Self {
            all: all.into_iter().collect(),
        }
    }
}

impl<T> List<T> {
    pub const fn len(&self) -> usize {
        self.all.len()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.all.iter()
    }

    /// Each thing with the one after it, and the last with the first.
    pub fn pairs(&self) -> impl Iterator<Item = (&T, &T)> {
        pairs(&self.all)
    }
}

impl<T> Index<usize> for List<T> {
    type Output = T;

    #[expect(
        clippy::indexing_slicing,
        reason = "no number comes from a caller of the crate, and a wrong one must not pass for a shape"
    )]
    fn index(&self, at: usize) -> &T {
        &self.all[at]
    }
}

impl<T> IndexMut<usize> for List<T> {
    #[expect(clippy::indexing_slicing, reason = "as above")]
    fn index_mut(&mut self, at: usize) -> &mut T {
        &mut self.all[at]
    }
}

/// Each thing in a ring with the one after it, and the last with the first.
pub fn pairs<T>(ring: &[T]) -> impl Iterator<Item = (&T, &T)> {
    ring.iter().zip(ring.iter().cycle().skip(1))
}

/// A quick hash for numbers that nobody outside can choose so that they collide, and the same in every run.
#[derive(Clone, Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(8) {
            let mut word = [0; 8];
            word.iter_mut().zip(part).for_each(|(to, byte)| *to = *byte);
            self.write_u64(u64::from_le_bytes(word));
        }
    }

    fn write_u64(&mut self, n: u64) {
        let mixed = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(u64::try_from(n).unwrap_or(u64::MAX));
    }
}

pub type Table<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

#[cfg(test)]
mod tests;
