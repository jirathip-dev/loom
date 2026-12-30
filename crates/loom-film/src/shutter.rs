#[cfg(kani)]
mod proofs;

use crate::Raw;
use crate::film::{Film, Moment, Shot, Take};
use crate::number::nearest;
use loom_render::{Exposed, Gpu, GpuError, Scene, Settings};
use std::ops::Range;

/// How long each frame's shutter is open, about the frame's own moment, and how many scenes stand for that time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shutter {
    /// The share of a frame's time, 0 to 1: a half is what a film camera has.
    pub open: f32,
    pub scenes: u16,
}

impl Default for Shutter {
    fn default() -> Self {
        Self {
            open: 0.5,
            scenes: 16,
        }
    }
}

/// One frame for a renderer of final frames: when it is, the stops its draft is exposed by, what its shot had set on the GPU for it, and by `scenes` what its open shutter sees.
pub struct Opened<'a, W> {
    pub moment: Moment,
    pub stops: f32,
    pub settings: Settings,
    seen: Vec<Moment>,
    shot: &'a Shot<W>,
    world: &'a mut W,
}

impl<W> Opened<'_, W> {
    /// What `take` makes of each scene that the open shutter sees, in order, or its first error. A scene is taken before the shot is asked for the next, as that may free what the last one drew.
    pub fn scenes<T, E>(
        &mut self,
        gpu: &mut Gpu,
        mut take: impl FnMut(&mut Gpu, &Scene) -> Result<T, E>,
    ) -> Result<Vec<T>, E> {
        let seen = self.seen.iter().map(|now| {
            let scene = (self.shot.scene)(gpu, self.world, *now);
            take(gpu, &scene)
        });
        seen.collect()
    }
}

impl Shutter {
    fn moments(self, now: Moment, frame: f64) -> impl Iterator<Item = Moment> {
        let many = self.scenes.max(1);
        let open = if self.open.is_finite() {
            f64::from(self.open.clamp(0.0, 1.0))
        } else {
            0.0
        };
        (0..many).map(move |nth| {
            let share = (f64::from(nth) + 0.5) / f64::from(many) - 0.5;
            let (from, to) = (-f64::from(now.at), f64::from(now.secs - now.at));
            let by = (share * open * frame).clamp(from, to);
            Moment {
                at: nearest(f64::from(now.at) + by),
                film: now.film + by,
                ..now
            }
        })
    }
}

impl<W> Film<W> {
    /// Gives `paint` the frames whose numbers are in `which`, in order, and stops at its first error. The draft of each shot is drawn from its start for the exposure, and each shot begins with the GPU set as it was given, so a frame is the same alone and among others. A shot is asked for moments between its frames too, and the GPU is left set as it was.
    pub fn open<E: From<GpuError>>(
        &self,
        (gpu, world): (&mut Gpu, &mut W),
        which: Range<u32>,
        shutter: Shutter,
        paint: impl FnMut(&mut Gpu, Opened<'_, W>) -> Result<(), E>,
    ) -> Result<(), E> {
        let own = gpu.settings();
        let done = self.open_from(&own, (&mut *gpu, world), which, shutter, paint);
        gpu.set(&own);
        done
    }

    fn open_from<E: From<GpuError>>(
        &self,
        own: &Settings,
        (gpu, world): (&mut Gpu, &mut W),
        which: Range<u32>,
        shutter: Shutter,
        mut paint: impl FnMut(&mut Gpu, Opened<'_, W>) -> Result<(), E>,
    ) -> Result<(), E> {
        for (take, shot) in self.takes().zip(self.shots()) {
            let first = which.start.saturating_sub(take.starts);
            let end = which.end.saturating_sub(take.starts).min(take.frames);
            if first >= end {
                continue;
            }
            let drafts = self.drafts(own, (&mut *gpu, &mut *world), take, first..end)?;
            for (step, (stops, settings)) in (first..end).zip(drafts) {
                let moment = self.moment(take, step);
                let seen = shutter.moments(moment, f64::from(self.rate()).recip());
                let opened = Opened {
                    moment,
                    stops,
                    settings,
                    seen: seen.collect(),
                    shot,
                    world: &mut *world,
                };
                paint(gpu, opened)?;
            }
        }
        Ok(())
    }

    fn drafts(
        &self,
        own: &Settings,
        (gpu, world): (&mut Gpu, &mut W),
        take: Take,
        which: Range<u32>,
    ) -> Result<Vec<(f32, Settings)>, GpuError> {
        let mut drafts = Vec::new();
        for step in 0..which.end {
            let moment = self.moment(take, step);
            self.draw((&mut *gpu, &mut *world), moment, (step == 0).then_some(own))?;
            if step >= which.start {
                drafts.push((gpu.stops()?, gpu.settings()));
            }
        }
        Ok(drafts)
    }

    /// Finishes the light that another renderer drew of a frame as its draft is finished, by the `stops` and the `settings` of its `Opened`, titles and all, into what `Film::pictures` gives.
    pub fn finished(
        &self,
        gpu: &mut Gpu,
        (moment, stops, settings): (Moment, f32, &Settings),
        light: Exposed<'_>,
    ) -> Result<Vec<u8>, GpuError> {
        if gpu.shown() != self.size() {
            gpu.resize(self.size());
        }
        let mut pixels = gpu.develop(light, stops, settings)?;
        for title in self.laid() {
            title.over(&mut pixels, moment.film);
        }
        Ok(pixels)
    }

    /// `finished` for a master, on a `Gpu::offscreen_linear`.
    pub fn finished_raw(
        &self,
        gpu: &mut Gpu,
        (moment, stops, settings): (Moment, f32, &Settings),
        light: Exposed<'_>,
    ) -> Result<Raw, GpuError> {
        if gpu.shown() != self.size() {
            gpu.resize(self.size());
        }
        let light = gpu.develop_linear(light, stops, settings)?;
        self.titled(light, &self.laid(), moment)
    }
}

#[cfg(test)]
mod tests {
    use super::Shutter;
    use crate::Moment;

    #[test]
    fn a_shutter_opens_about_its_frame_and_never_leaves_the_shot() {
        let at = |at: f32| Moment {
            shot: 0,
            frame: 7,
            at,
            secs: 2.0,
            film: 10.0 + f64::from(at),
            aspect: 1.0,
        };
        let times = |shutter: Shutter, now| -> Vec<f32> {
            shutter.moments(at(now), 0.5).map(|now| now.at).collect()
        };
        let four = Shutter {
            open: 1.0,
            scenes: 4,
        };
        assert_eq!(times(four, 1.0), [0.8125, 0.9375, 1.0625, 1.1875]);
        assert_eq!(times(four, 0.0), [0.0, 0.0, 0.0625, 0.1875]);
        assert_eq!(times(four, 2.0), [1.8125, 1.9375, 2.0, 2.0]);
        for (open, scenes) in [(1.0, 1), (0.0, 1), (f32::NAN, 0)] {
            assert_eq!(times(Shutter { open, scenes }, 1.0), [1.0]);
        }
        let film: Vec<f64> = four.moments(at(1.0), 0.5).map(|now| now.film).collect();
        assert_eq!(film, [10.8125, 10.9375, 11.0625, 11.1875]);
    }
}
