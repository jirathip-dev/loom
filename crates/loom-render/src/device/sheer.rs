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

#[cfg(test)]
mod tests {
    use super::{Run, Sheer, Span};
    use crate::effects::tests::scene;
    use crate::{Emitter, Instance, MaterialId, MeshId};
    use glam::{Mat4, Vec3};
    use proptest::collection::vec;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn prop_what_is_seen_through_is_drawn_once_each_and_the_farthest_first(
            places in vec([-9.0..9.0_f32, 0.0..4.0, -9.0..9.0], 0..12),
            cut in 0..13_usize,
            fires in vec(([-9.0..9.0_f32, 0.0..4.0, -9.0..9.0], 0.0..3.0_f32), 0..3),
        ) {
            let one = |at: &[f32; 3]| Instance::new(Mat4::from_translation(Vec3::from(*at)), [1.0; 4]);
            let placed: Vec<Instance> = places.iter().map(one).collect();
            let [cut, end] = [cut.min(placed.len()), placed.len()].map(|at| u32::try_from(at).unwrap());
            let span = |instances| Span { mesh: MeshId(0), material: MaterialId(0), instances, bent: None, casts: true };
            let mut scene = scene();
            let mut expected = 0;
            for (nth, (at, time)) in (0..).zip(fires) {
                let fire = Emitter::fire(nth, Vec3::from(at), time);
                expected += fire.particles().len();
                scene.emitter(fire);
            }
            let eye = Vec3::new(0.0, 2.0, 12.0);
            let sheer = Sheer::new(&scene, &[span(0..cut), span(cut..end)], &placed, eye);
            prop_assert_eq!(sheer.particles.len(), expected);
            let (mut far, mut meshes, mut next) = (f32::INFINITY, Vec::new(), 0);
            for run in sheer.runs {
                let (places, is_mesh) = match run {
                    Run::Mesh(span) => {
                        prop_assert_eq!(span.instances.len(), 1);
                        meshes.push(span.instances.start);
                        let at = usize::try_from(span.instances.start).unwrap();
                        (vec![placed[at].place.w_axis.truncate()], true)
                    }
                    Run::Particles(run) => {
                        prop_assert_eq!(run.start, next);
                        next = run.end;
                        let own = run.map(|at| Vec3::from(sheer.particles[usize::try_from(at).unwrap()].at));
                        (own.collect(), false)
                    }
                };
                prop_assert!(is_mesh || !places.is_empty());
                for at in places {
                    let own = at.distance_squared(eye);
                    prop_assert!(own <= far, "{own} after {far}");
                    far = own;
                }
            }
            meshes.sort_unstable();
            prop_assert_eq!(meshes, (0..end).collect::<Vec<_>>());
            prop_assert_eq!(usize::try_from(next).unwrap(), expected);
        }
    }
}
