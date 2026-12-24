use super::drawn::Drawn;
use crate::{Instance, MAX_PARTICLES, Particle, Scene};
use glam::Vec3;
use std::ops::Range;

/// One draw of the transparent pass: neighbours in depth that share a pipeline.
pub enum Run {
    Particles(Range<u32>),
    Mesh(usize),
}

/// The scene's translucent instances and particles, farthest first.
#[derive(Default)]
pub struct Sheer {
    pub runs: Vec<Run>,
    pub meshes: Vec<Drawn>,
    pub particles: Vec<Particle>,
}

#[derive(Clone, Copy)]
enum One {
    Particle(Particle),
    Mesh(usize),
}

impl Sheer {
    /// Sorts the particles with `meshes`, each one instance of `instances`, by their distance from `eye`.
    pub fn new(scene: &Scene, meshes: Vec<Drawn>, instances: &[Instance], eye: Vec3) -> Self {
        let mut all: Vec<(f32, One)> = Vec::new();
        for (index, mesh) in meshes.iter().enumerate() {
            let placed = usize::try_from(mesh.instances.start)
                .ok()
                .and_then(|at| instances.get(at));
            if let Some(one) = placed {
                let at = one.place.w_axis.truncate();
                all.push((at.distance_squared(eye), One::Mesh(index)));
            }
        }
        let particles = scene
            .effects
            .emitters
            .iter()
            .flat_map(crate::Emitter::particles)
            .take(MAX_PARTICLES);
        for one in particles {
            let far = Vec3::from_array(one.at).distance_squared(eye);
            all.push((far, One::Particle(one)));
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut made = Self {
            meshes,
            ..Self::default()
        };
        for (_, one) in all {
            made.push(one);
        }
        made
    }

    fn push(&mut self, one: One) {
        match one {
            One::Mesh(index) => self.runs.push(Run::Mesh(index)),
            One::Particle(particle) => {
                let next = u32::try_from(self.particles.len()).unwrap_or(u32::MAX);
                self.particles.push(particle);
                if let Some(Run::Particles(run)) = self.runs.last_mut() {
                    run.end = next + 1;
                } else {
                    self.runs.push(Run::Particles(next..next + 1));
                }
            }
        }
    }
}
