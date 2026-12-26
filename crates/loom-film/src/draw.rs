use crate::film::{Film, Moment};
use crate::number::{float, whole};
use crate::title::Laid;
use loom_render::{Gpu, GpuError};

/// One shot's picture for the storyboard, `pixels` as `Film::pictures` gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct Still {
    pub id: String,
    pub moment: Moment,
    pub pixels: Vec<u8>,
}

impl<W> Film<W> {
    /// Draws the film frame by frame as it is asked for: RGBA8 in sRGB, row by row from the top left, the alpha without a meaning. It sets the size of `gpu`, and ask for no more after an error.
    pub fn pictures<'a>(
        &'a self,
        gpu: &'a mut Gpu,
        world: &'a mut W,
    ) -> impl Iterator<Item = Result<Vec<u8>, GpuError>> + 'a {
        let titles = self.laid();
        let mut last = None;
        self.moments().map(move |moment| {
            let cut = last.replace(moment.shot) != Some(moment.shot);
            self.picture((&mut *gpu, &mut *world), &titles, moment, cut)
        })
    }

    /// Draws each shot's still: the frame nearest its moment, with the titles that lie over it.
    pub fn stills<'a>(
        &'a self,
        gpu: &'a mut Gpu,
        world: &'a mut W,
    ) -> impl Iterator<Item = Result<Still, GpuError>> + 'a {
        let titles = self.laid();
        let shots = self.takes().zip(self.shots());
        shots.map(move |(take, shot)| {
            let step = whole(shot.still * float(self.rate())).min(take.frames - 1);
            let moment = self.moment(take, step);
            let pixels = self.picture((&mut *gpu, &mut *world), &titles, moment, true)?;
            Ok(Still {
                id: shot.id.clone(),
                moment,
                pixels,
            })
        })
    }

    fn laid(&self) -> Vec<Laid> {
        let laid = |title: &crate::Title| title.laid(self.size());
        self.titles.iter().map(laid).collect()
    }

    fn picture(
        &self,
        (gpu, world): (&mut Gpu, &mut W),
        titles: &[Laid],
        moment: Moment,
        cut: bool,
    ) -> Result<Vec<u8>, GpuError> {
        let mut times = 1;
        if cut {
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
        let mut pixels = gpu.pixels()?;
        for title in titles {
            title.over(&mut pixels, moment.film);
        }
        Ok(pixels)
    }
}
