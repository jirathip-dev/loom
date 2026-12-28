use crate::Raw;
use crate::film::{Film, Moment};
use crate::number::{float, whole};
use crate::title::Laid;
use loom_render::{Gpu, GpuError, Settings};
use std::ops::Range;

/// One shot's picture for the storyboard, `pixels` as `Film::pictures` gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    pub id: String,
    pub moment: Moment,
    pub pixels: Vec<u8>,
}

impl<W> Film<W> {
    /// Draws the film frame by frame as it is asked for: RGBA8 in sRGB, row by row from the top left, the alpha without a meaning. Each shot begins with `gpu` set as it was given. It sets the size of `gpu`, and ask for no more after an error.
    pub fn pictures<'a>(
        &'a self,
        gpu: &'a mut Gpu,
        world: &'a mut W,
    ) -> impl Iterator<Item = Result<Vec<u8>, GpuError>> + 'a {
        let (titles, own) = (self.laid(), gpu.settings());
        let mut last = None;
        self.moments().map(move |moment| {
            let cut = last.replace(moment.shot) != Some(moment.shot);
            let cut = cut.then_some(&own);
            self.picture((&mut *gpu, &mut *world), &titles, moment, cut)
        })
    }

    /// Draws the frames whose numbers are in `which` for a master, on a `Gpu::offscreen_linear`. A shot is drawn from its start, so each frame is the one the whole film has. It sets the size of `gpu`, and ask for no more after an error.
    pub fn raw<'a>(
        &'a self,
        gpu: &'a mut Gpu,
        world: &'a mut W,
        which: Range<u32>,
    ) -> impl Iterator<Item = Result<(u32, Raw), GpuError>> + 'a {
        let (titles, own) = (self.laid(), gpu.settings());
        let last = which.end;
        let steps = self.takes().flat_map(move |take| {
            let seen = which.start < take.starts + take.frames;
            let steps = if seen { 0..take.frames } else { 0..0 };
            steps.map(move |step| (take, step))
        });
        let steps = steps.take_while(move |(take, step)| take.starts + step < last);
        steps.filter_map(move |(take, step)| {
            let moment = self.moment(take, step);
            let cut = (step == 0).then_some(&own);
            let drawn = self.draw((&mut *gpu, &mut *world), moment, cut);
            let wanted = moment.frame >= which.start;
            match drawn {
                Ok(()) if !wanted => None,
                Ok(()) => Some(gpu.linear().and_then(|light| {
                    let raw = self.titled(light, &titles, moment)?;
                    Ok((moment.frame, raw))
                })),
                Err(why) => Some(Err(why)),
            }
        })
    }

    pub(crate) fn titled(
        &self,
        mut light: Vec<[f32; 3]>,
        titles: &[Laid],
        moment: Moment,
    ) -> Result<Raw, GpuError> {
        for title in titles {
            title.over_light(&mut light, moment.film);
        }
        let short = || GpuError::Readback("the image is not as large as the film".into());
        Raw::new(self.size(), light).ok_or_else(short)
    }

    /// Draws each shot's still: the frame nearest its moment, with the titles that lie over it.
    pub fn stills<'a>(
        &'a self,
        gpu: &'a mut Gpu,
        world: &'a mut W,
    ) -> impl Iterator<Item = Result<Still, GpuError>> + 'a {
        let (titles, own) = (self.laid(), gpu.settings());
        let shots = self.takes().zip(self.shots());
        shots.map(move |(take, shot)| {
            let step = whole(shot.still * float(self.rate())).min(take.frames - 1);
            let moment = self.moment(take, step);
            let pixels = self.picture((&mut *gpu, &mut *world), &titles, moment, Some(&own))?;
            Ok(Still {
                id: shot.id.clone(),
                moment,
                pixels,
            })
        })
    }

    pub(crate) fn laid(&self) -> Vec<Laid> {
        let laid = |title: &crate::Title| title.laid(self.size());
        self.titles.iter().map(laid).collect()
    }

    fn picture(
        &self,
        (gpu, world): (&mut Gpu, &mut W),
        titles: &[Laid],
        moment: Moment,
        cut: Option<&Settings>,
    ) -> Result<Vec<u8>, GpuError> {
        self.draw((&mut *gpu, world), moment, cut)?;
        let mut pixels = gpu.pixels()?;
        for title in titles {
            title.over(&mut pixels, moment.film);
        }
        Ok(pixels)
    }

    pub(crate) fn draw(
        &self,
        (gpu, world): (&mut Gpu, &mut W),
        moment: Moment,
        cut: Option<&Settings>,
    ) -> Result<(), GpuError> {
        let mut times = 1;
        if let Some(own) = cut {
            gpu.set(own);
            if gpu.shown() != self.size() {
                gpu.resize(self.size());
            }
            gpu.cut();
            times = self.settle.max(1);
        }
        let shot = self.shots().get(moment.shot);
        if let Some(shot) = shot {
            let scene = (shot.scene)(gpu, world, moment);
            for _ in 0..times {
                gpu.render_ahead(&scene)?;
            }
        }
        Ok(())
    }
}
