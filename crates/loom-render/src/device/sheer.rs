use super::frame::Span;
use crate::wind::Air;
use crate::{Instance, MAX_PARTICLES, Particle, Scene};
use glam::Vec3;
use std::ops::Range;

/// One draw of the transparent pass: neighbours in depth that share a pipeline.
pub enum Run {
    Particles(Range<u32>),
    Mesh(Span),
}

/// The scene's translucent instances and particles, farthest first.
#[derive(Default)]
pub struct Sheer {
    pub runs: Vec<Run>,
    pub particles: Vec<Particle>,
}

enum One {
    Particle(Particle),
    Mesh(Span),
}

impl Sheer {
    /// Sorts the particles with each instance of `meshes`, placed by `placed`, by their distance from `eye`.
    pub fn new(scene: &Scene, meshes: &[Span], placed: &[Instance], eye: Vec3) -> Self {
        let mut all: Vec<(f32, One)> = Vec::new();
        for span in meshes {
            for at in span.instances.clone() {
                let Some(one) = usize::try_from(at).ok().and_then(|at| placed.get(at)) else {
                    continue;
                };
                let far = one.place.w_axis.truncate().distance_squared(eye);
                let instances = at..at + 1;
                all.push((far, One::Mesh(Span { instances, ..*span })));
            }
        }
        let emitters = scene.effects.emitters.iter();
        let wind = Air::new(scene).carries();
        let particles = emitters.flat_map(|emitter| emitter.carried(wind));
        all.extend(particles.take(MAX_PARTICLES).map(|one| {
            let far = Vec3::from_array(one.at).distance_squared(eye);
            (far, One::Particle(one))
        }));
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut made = Self::default();
        for (_, one) in all {
            made.push(one);
        }
        made
    }

    fn push(&mut self, one: One) {
        match one {
            One::Mesh(span) => self.runs.push(Run::Mesh(span)),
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
