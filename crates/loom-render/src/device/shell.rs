use crate::recipe::filled;
use crate::{Coat, Root, Vertex};
use std::collections::HashMap;
use wgpu::{BufferUsages, Features};

const SHOWN: f32 = 0.354;

/// A figure's coat as a shell over its skin, for a device that traces rays: how high it stands and how much light it stops.
#[derive(Clone, Debug)]
pub struct Shell {
    pub figure: usize,
    pub grown: wgpu::Buffer,
    pub tall: f32,
    pub thick: f32,
}

pub fn traces(gpu: &wgpu::Device) -> bool {
    gpu.features().contains(Features::EXPERIMENTAL_RAY_QUERY)
}

/// For each corner the next one at the same place, the last of them naming the first again: where a mesh is parted for its paint or its edges, its shell is not.
pub fn twins(corners: &[Vertex]) -> Vec<u32> {
    let mut last: HashMap<[u32; 3], usize> = HashMap::with_capacity(corners.len());
    let mut next: Vec<u32> = (0..).take(corners.len()).collect();
    for (own, corner) in corners.iter().enumerate() {
        let at = corner.at.map(|side| (side + 0.0).to_bits());
        if let Some(before) = last.insert(at, own) {
            next.swap(before, own);
        }
    }
    next
}

/// How long the fibres about each corner are, as a share of the coat's: the mean of those on its triangles, each by how near it grows, and 0 where none does.
pub fn grown(roots: &[Root]) -> Vec<f32> {
    let last = roots.iter().flat_map(|root| root.corners).max();
    let many = last.and_then(|last| usize::try_from(last).ok());
    let mut sums = vec![(0.0_f32, 0.0_f32); many.map_or(0, |last| last + 1)];
    for root in roots {
        let [second, third] = root.share;
        let shares = [1.0 - second - third, second, third];
        for (corner, share) in root.corners.into_iter().zip(shares) {
            let own = usize::try_from(corner).ok().and_then(|at| sums.get_mut(at));
            if let Some((long, all)) = own {
                *long += share * root.length;
                *all += share;
            }
        }
    }
    let mean = |(long, all): (f32, f32)| if all > 0.0 { long / all } else { 0.0 };
    sums.into_iter().map(mean).collect()
}

/// How much of the light a metre of the way through `coat` stops, as the exponent of its loss: what its fibres cover, seen from a middling side, spread over its height.
pub fn thick(coat: &Coat) -> f32 {
    let stopped = SHOWN * coat.density * coat.width * coat.length / coat.tall();
    if stopped.is_finite() {
        stopped.max(0.0)
    } else {
        0.0
    }
}

/// `rows` for a shader of a device that traces rays, and nothing on any other.
pub fn lent<T: bytemuck::NoUninit>(
    gpu: &wgpu::Device,
    label: &str,
    rows: impl FnOnce() -> Vec<T>,
) -> Option<wgpu::Buffer> {
    traces(gpu).then(|| {
        let rows = rows();
        filled(
            gpu,
            label,
            bytemuck::cast_slice(&rows),
            BufferUsages::STORAGE,
        )
    })
}

#[cfg(test)]
mod tests;
