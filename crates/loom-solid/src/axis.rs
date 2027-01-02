/// One of the three directions of space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub(crate) const fn next(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::Z,
            Self::Z => Self::X,
        }
    }

    pub(crate) const fn view(self) -> [Self; 2] {
        [self.next(), self.next().next()]
    }

    pub(crate) const fn of<T: Copy>(self, three: &[T; 3]) -> T {
        match self {
            Self::X => three[0],
            Self::Y => three[1],
            Self::Z => three[2],
        }
    }

    pub(crate) fn longest(vector: &[f64; 3]) -> Self {
        let size = |axis: Self| axis.of(vector).abs();
        let first = if size(Self::Y) > size(Self::X) {
            Self::Y
        } else {
            Self::X
        };
        if size(Self::Z) > size(first) {
            Self::Z
        } else {
            first
        }
    }

    pub(crate) const fn place<T: Copy>(self, [right, up]: [T; 2], along: T) -> [T; 3] {
        match self {
            Self::X => [along, right, up],
            Self::Y => [up, along, right],
            Self::Z => [right, up, along],
        }
    }
}

pub fn each<T>(of: impl FnMut(Axis) -> T) -> [T; 3] {
    [Axis::X, Axis::Y, Axis::Z].map(of)
}

#[cfg(test)]
mod tests;
