use crate::take::{Body, Moment, Strands, World};

const MOMENTS_TO_BE_STILL: u64 = 2;

#[derive(Debug)]
struct Coat {
    last: Strands,
    alike: u64,
    wanted: u64,
}

impl Default for Coat {
    fn default() -> Self {
        Self {
            last: Strands::default(),
            alike: 0,
            wanted: MOMENTS_TO_BE_STILL,
        }
    }
}

impl Coat {
    fn is_still(&mut self, own: &Strands, many: u64) -> bool {
        if self.last != *own {
            self.last = own.clone();
            self.alike = 0;
        }
        self.alike += many;
        if self.alike < self.wanted {
            return false;
        }
        *self = Self {
            wanted: 2 * self.alike,
            ..Self::default()
        };
        true
    }
}

#[derive(Debug, Default)]
pub(super) struct Coats(Vec<Coat>);

impl Coats {
    pub(super) fn settle(&mut self, world: &mut World, moments: &mut [Moment]) {
        let many = moments.iter().map(|_| 1).sum();
        let Some((first, rest)) = moments.split_first_mut() else {
            return;
        };
        let mut nth = 0;
        for at in 0..first.things.len() {
            let own = first.things.get(at).map(|thing| &thing.body);
            let Some(Body::Grown(own)) = own else {
                continue;
            };
            if self.0.len() <= nth {
                self.0.push(Coat::default());
            }
            let coat = self.0.get_mut(nth);
            nth += 1;
            let alike = |moment: &Moment| {
                let other = moment.things.get(at).map(|thing| &thing.body);
                matches!(other, Some(Body::Grown(other)) if other == own)
            };
            if !rest.iter().all(alike) {
                if let Some(coat) = coat {
                    (coat.last, coat.alike) = (Strands::default(), 0);
                }
                continue;
            }
            let known = world.strands.iter().position(|other| other == own);
            let still = known.is_some() || coat.is_some_and(|coat| coat.is_still(own, many));
            if !still {
                continue;
            }
            let which = known.unwrap_or_else(|| {
                world.strands.push(own.clone());
                world.strands.len() - 1
            });
            for moment in std::iter::once(&mut *first).chain(&mut *rest) {
                if let Some(thing) = moment.things.get_mut(at) {
                    thing.body = Body::Strands(which);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Coats;
    use crate::take::{Body, Moment, Strands, Thing, World};

    fn grown(length: f32) -> Moment {
        let own = Strands {
            steps: 1,
            points: vec![[0.0; 4], [0.0, length, 0.0, 0.0]],
            colours: vec![[1.0; 3]],
            ..Strands::default()
        };
        Moment {
            things: vec![Thing {
                body: Body::Grown(own),
                ..Thing::default()
            }],
            ..Moment::default()
        }
    }

    fn kept(frames: &[Vec<f32>]) -> (World, Vec<bool>) {
        let (mut coats, mut world) = (Coats::default(), World::default());
        let settled = frames.iter().map(|lengths| {
            let mut moments: Vec<_> = lengths.iter().copied().map(grown).collect();
            coats.settle(&mut world, &mut moments);
            let mut bodies = moments.iter().flat_map(|moment| &moment.things);
            bodies.all(|thing| matches!(thing.body, Body::Strands(0)))
        });
        let settled = settled.collect();
        (world, settled)
    }

    #[test]
    fn a_coat_that_changes_stays_with_its_frame_however_few_moments_that_has() {
        let one: Vec<Vec<f32>> = (0_u8..48).map(|n| vec![f32::from(n)]).collect();
        let four = (0_u8..48).map(|n| [0.0, 0.1, 0.2, 0.3].map(|part| f32::from(n) + part));
        let four: Vec<Vec<f32>> = four.map(Vec::from).collect();
        for frames in [one, four] {
            let (world, settled) = kept(&frames);
            assert!(world.strands.is_empty() && !settled.contains(&true));
        }
    }

    #[test]
    fn a_coat_that_holds_still_is_kept_once() {
        let (world, settled) = kept(&vec![vec![1.0]; 4]);
        assert_eq!(
            (world.strands.len(), settled),
            (1, vec![false, true, true, true])
        );
        let (world, settled) = kept(&vec![vec![1.0; 16]; 3]);
        assert_eq!((world.strands.len(), settled), (1, vec![true; 3]));
        let coats = |next| kept(&[vec![1.0; 16], vec![2.0; next]]).0.strands.len();
        assert_eq!(
            [31, 32].map(coats),
            [1, 2],
            "the next is held twice as long"
        );
    }

    #[test]
    fn each_of_two_coats_holds_still_by_itself() {
        let (mut coats, mut world) = (Coats::default(), World::default());
        for _ in 0..2 {
            let mut both = grown(1.0);
            both.things.extend(grown(2.0).things);
            coats.settle(&mut world, &mut [both]);
        }
        assert_eq!(world.strands.len(), 2);
    }

    #[test]
    fn a_coat_held_for_a_few_frames_at_a_time_does_not_fill_the_world() {
        for (held, moments) in [(2_u8, 1), (3, 1), (1, 16), (2, 16)] {
            let frame = |n: u8| vec![f32::from(n / held); moments];
            let frames: Vec<_> = (0..=u8::MAX).map(frame).collect();
            let many = kept(&frames).0.strands.len();
            assert!(many <= 2, "{many} coats, each held for {held} frames");
        }
    }
}
