use std::{cmp::Ordering, collections::BTreeSet, f64::consts::TAU, sync::Arc};

use crate::{
    axis::{Axis, each},
    fill,
    list::{List, pairs},
    number,
    plane::{Corner, GRID, Planes, Side, cross, dot},
    solid::{Face, Solid, SolidError, crossed, length, snap, snap_all},
};

type Point = [i32; 3];
const SHORTEST: f64 = 4.0;

fn minus(a: Point, b: Point) -> [i64; 3] {
    each(|axis| i64::from(axis.of(&a)) - i64::from(axis.of(&b)))
}

fn plane(planes: &mut Planes, [a, b, c]: [Point; 3]) -> Option<Side> {
    let normal = cross(minus(b, a), minus(c, a)).map(number::narrow);
    (normal != [0; 3]).then(|| planes.add(normal, -dot(normal, a.map(i64::from))))
}

impl Solid {
    pub(crate) fn face(&mut self, ring: &[Point]) {
        let mut ring = List::from(ring.to_vec());
        while let Some(idle) = straight(&ring.all, |a, b, c| {
            cross(minus(b, a), minus(c, b)) == [0; 3]
        }) {
            ring.all.remove(idle);
        }
        let &[a, b, c, ..] = ring.all.as_slice() else {
            return;
        };
        let Some(side) = plane(&mut self.planes, [a, b, c]) else {
            return;
        };
        let normal = self.planes.get(side.id).normal;
        let steepest = Axis::longest(&normal.map(number::float));
        let up = if steepest.of(&normal).is_positive() == side.back {
            -1
        } else {
            1
        };
        let edges: List<Side> = ring
            .pairs()
            .map(|(&a, &b)| {
                let outward = cross(minus(b, a), steepest.place([0; 2], up)).map(number::narrow);
                self.planes.add(outward, -dot(outward, a.map(i64::from)))
            })
            .collect();
        let before = edges.iter().cycle().skip(edges.len() - 1);
        let corners = ring
            .iter()
            .zip(before.zip(edges.iter()))
            .map(|(&place, (last, next))| Corner::on_grid([side.id, last.id, next.id], place));
        let corners = corners.collect();
        self.faces.push(Arc::new(Face {
            side,
            edges,
            corners,
        }));
    }

    fn quad(&mut self, [a, b, c, d]: [Point; 4]) {
        let normal = cross(minus(b, a), minus(c, a)).map(number::narrow);
        if normal != [0; 3] && dot(normal, minus(d, a)) == 0 {
            self.face(&[a, b, c, d]);
        } else {
            self.face(&[a, b, c]);
            self.face(&[a, c, d]);
        }
    }

    /// A box between two opposite corners.
    pub fn block(one: [f64; 3], other: [f64; 3]) -> Result<Self, SolidError> {
        let ([left, near, low], [right, far, high]) = (one, other);
        Self::pulled(
            &[[left, near], [right, near], [right, far], [left, far]],
            Axis::Z,
            low,
            high,
        )
    }

    /// An outline pulled along an axis. Its places are (y, z) along X, (z, x) along Y and (x, y) along Z.
    pub fn pulled(
        outline: &[[f64; 2]],
        axis: Axis,
        from: f64,
        to: f64,
    ) -> Result<Self, SolidError> {
        let ring = snapped(outline)?;
        let (from, to) = (snap(from)?, snap(to)?);
        let (low, high) = (from.min(to), from.max(to));
        if low == high {
            return Err(SolidError::Outline);
        }
        let mut solid = Self::default();
        for part in fill::parts(&ring) {
            let at = |along: i32| part.iter().map(move |place| axis.place(*place, along));
            solid.face(&at(high).collect::<Vec<_>>());
            solid.face(&at(low).rev().collect::<Vec<_>>());
        }
        for (&one, &next) in ring.pairs() {
            solid.face(&[
                axis.place(one, low),
                axis.place(next, low),
                axis.place(next, high),
                axis.place(one, high),
            ]);
        }
        Ok(solid)
    }

    /// An outline of (place along the axis, distance from it), turned all the way round a line along `axis` through `centre`.
    pub fn spun(
        outline: &[[f64; 2]],
        axis: Axis,
        centre: [f64; 2],
        parts: u32,
    ) -> Result<Self, SolidError> {
        let ring = snapped(outline)?;
        if ring.iter().any(|[_, far]| *far < 0) {
            return Err(SolidError::Outline);
        }
        let hoop = |[along, far]: [i32; 2]| -> Result<Vec<Point>, SolidError> {
            let round = hoop(f64::from(far) / GRID, parts)?.into_iter();
            let [right, up] = centre;
            round
                .map(|[x, y]| Ok(axis.place([snap(right + x)?, snap(up + y)?], along)))
                .collect()
        };
        let hoops = ring
            .iter()
            .map(|place| hoop(*place))
            .collect::<Result<Vec<_>, _>>()?;
        lie_apart(&hoops)?;
        let mut solid = Self::default();
        for (one, next) in pairs(&hoops) {
            for ((&a, &d), (&b, &c)) in pairs(one).zip(pairs(next)) {
                solid.quad([a, b, c, d]);
            }
        }
        Ok(solid)
    }

    /// A round bar between two places in flat parts, or a cone if its radii differ. One of them may be zero.
    pub fn bar(
        from: [f64; 3],
        to: [f64; 3],
        radii: [f64; 2],
        parts: u32,
    ) -> Result<Self, SolidError> {
        let (start, end) = (snap_all(from)?, snap_all(to)?);
        let way = each(|axis| axis.of(&to) - axis.of(&from));
        let size = length(way);
        if start == end
            || radii.iter().any(|radius| *radius < 0.0)
            || radii.iter().all(|radius| *radius == 0.0)
        {
            return Err(SolidError::Round);
        }
        let way = way.map(|part| part / size);
        let thin = Axis::longest(&way.map(f64::recip));
        let across = crossed(way, thin.place([0.0; 2], 1.0));
        let across = across.map(|part| part / length(across));
        let up = crossed(way, across);
        let hoop = |centre: [f64; 3], radius: f64| -> Result<Vec<Point>, SolidError> {
            let place = |[x, y]: [f64; 2]| {
                snap_all(each(|axis| {
                    axis.of(&centre) + x * axis.of(&across) + y * axis.of(&up)
                }))
            };
            hoop(radius, parts)?.into_iter().map(place).collect()
        };
        let [first, last] = radii;
        let hoops = [hoop(from, first)?, hoop(to, last)?];
        lie_apart(&hoops)?;
        let [first, last] = hoops;
        let mut solid = Self::default();
        for ((&a, &b), (&d, &c)) in pairs(&first).zip(pairs(&last)) {
            solid.quad([a, b, c, d]);
            solid.face(&[start, b, a]);
            solid.face(&[end, d, c]);
        }
        Ok(solid)
    }
}

/// The places of a circle in flat parts, for an outline.
#[must_use]
pub fn circle(centre: [f64; 2], radius: f64, parts: u32) -> Vec<[f64; 2]> {
    let [right, up] = centre;
    (0..parts)
        .map(|part| round(part, parts))
        .map(|[x, y]| [right + radius * x, up + radius * y])
        .collect()
}

fn lie_apart(hoops: &[Vec<Point>]) -> Result<(), SolidError> {
    let places = |hoops: &[Vec<Point>]| hoops.iter().flatten().collect::<BTreeSet<_>>().len();
    let each: usize = hoops.chunks(1).map(places).sum();
    if places(hoops) == each {
        Ok(())
    } else {
        Err(SolidError::Round)
    }
}

fn hoop(radius: f64, parts: u32) -> Result<Vec<[f64; 2]>, SolidError> {
    let big_enough = radius == 0.0 || radius * GRID * TAU >= SHORTEST * f64::from(parts);
    (parts >= 3 && big_enough)
        .then(|| {
            (0..parts)
                .map(|part| round(part, parts).map(|x| x * radius))
                .collect()
        })
        .ok_or(SolidError::Round)
}

fn round(part: u32, parts: u32) -> [f64; 2] {
    let (quarter, within) = if parts.is_multiple_of(4) {
        (part / (parts / 4), part % (parts / 4))
    } else {
        (0, part)
    };
    let angle = TAU * f64::from(within) / f64::from(parts);
    let (cos, sin) = (libm::cos(angle), libm::sin(angle));
    match quarter {
        0 => [cos, sin],
        1 => [-sin, cos],
        2 => [-cos, -sin],
        _ => [sin, -cos],
    }
}

fn straight<T: Copy>(ring: &[T], in_line: impl Fn(T, T, T) -> bool) -> Option<usize> {
    let last = ring.len().checked_sub(1)?;
    let beside = ring
        .iter()
        .cycle()
        .skip(last)
        .zip(ring)
        .zip(ring.iter().cycle().skip(1));
    beside
        .into_iter()
        .position(|((&a, &b), &c)| in_line(a, b, c))
}

fn snapped(outline: &[[f64; 2]]) -> Result<List<[i32; 2]>, SolidError> {
    let mut ring = outline
        .iter()
        .map(|&[x, y]| Ok([snap(x)?, snap(y)?]))
        .collect::<Result<List<_>, _>>()?;
    ring.all.dedup();
    if ring.all.first() == ring.all.last() {
        ring.all.pop();
    }
    if !fill::simple(&ring) {
        return Err(SolidError::Outline);
    }
    while let Some(idle) = straight(&ring.all, |a, b, c| fill::bend([a, b, c]) == 0) {
        ring.all.remove(idle);
    }
    let twice_area: i128 = ring
        .pairs()
        .map(|(a, b)| fill::bend([[0; 2], *a, *b]))
        .sum();
    match twice_area.cmp(&0) {
        Ordering::Less => ring.all.reverse(),
        Ordering::Equal => return Err(SolidError::Outline),
        Ordering::Greater => {}
    }
    Ok(ring)
}

#[cfg(test)]
mod tests;
