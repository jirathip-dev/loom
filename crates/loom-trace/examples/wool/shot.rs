use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;

use loom_film::{Film, Moment, Shutter};
use loom_render::{Exposed, Gpu, GpuError, Settings};
use loom_trace::Reel;

use crate::folder::{FRAME, LIGHT, WORLD, found, fresh, light, name};
use crate::limit::{GRAIN, SAMPLES};
use crate::shelf::{Shelf, film};
use crate::{HOW, picture};

const SIZE: (u32, u32) = (640, 360);

type Failed = Box<dyn Error>;

fn opened() -> Result<(Film<Shelf>, Gpu, Shelf), Failed> {
    let mut gpu = Gpu::offscreen(SIZE)?;
    let shelf = Shelf::new(&mut gpu);
    Ok((film(SIZE)?, gpu, shelf))
}

pub(crate) fn shot(words: &[String]) -> Result<(), Failed> {
    let [folder, numbers @ ..] = words else {
        return Err(HOW.into());
    };
    let numbers = numbers.iter().map(|word| word.parse::<u32>());
    let numbers = numbers.collect::<Result<Vec<_>, _>>()?;
    let first = numbers.first().copied().unwrap_or(0);
    let last = numbers.get(1).copied().unwrap_or(u32::MAX - 1);
    let folder = Path::new(folder);
    fresh(folder)?;
    let (film, mut gpu, mut shelf) = opened()?;
    let mut reel = Reel::default();
    let which = first..last.saturating_add(1);
    let shutter = Shutter::default();
    film.open((&mut gpu, &mut shelf), which, shutter, |gpu, mut frame| {
        let number = frame.moment.frame;
        let seen = frame.scenes(gpu, |gpu, scene| reel.moment(gpu, scene))?;
        let mut own = reel.frame(gpu, seen, (number, SAMPLES));
        own.grain = GRAIN;
        fs::write(folder.join(name(number, FRAME)), own.into_bytes()?)?;
        Ok::<(), Failed>(())
    })?;
    for what in &reel.missing {
        writeln!(io::stdout(), "not in these frames: {what}")?;
    }
    fs::write(folder.join(WORLD), reel.world.into_bytes()?)?;
    Ok(())
}

fn ends(
    film: &Film<Shelf>,
    (gpu, shelf): (&mut Gpu, &mut Shelf),
    which: Range<u32>,
) -> Result<Vec<(Moment, f32, Settings)>, GpuError> {
    let mut ends = Vec::new();
    film.open((gpu, shelf), which, Shutter::default(), |_, frame| {
        ends.push((frame.moment, frame.stops, frame.settings));
        Ok::<(), GpuError>(())
    })?;
    Ok(ends)
}

fn drawn_of(film: &Film<Shelf>, folder: &Path) -> Result<Vec<u32>, Failed> {
    let (numbers, frames) = (found(folder, LIGHT)?, film.frames());
    if let Some(number) = numbers.iter().find(|number| **number >= frames) {
        let folder = folder.display();
        return Err(format!("{folder}: no frame {number} is in a film of {frames}").into());
    }
    Ok(numbers)
}

pub(crate) fn finish(words: &[String]) -> Result<(), Failed> {
    let [drawn, out] = words else {
        return Err(HOW.into());
    };
    let (drawn, out) = (Path::new(drawn), Path::new(out));
    let numbers = drawn_of(&film(SIZE)?, drawn)?;
    fs::create_dir_all(out)?;
    let (film, mut gpu, mut shelf) = opened()?;
    let set = gpu.settings();
    for number in numbers {
        gpu.set(&set);
        let light = light(drawn, number)?;
        let own = ends(&film, (&mut gpu, &mut shelf), number..number + 1)?;
        let (moment, stops, settings) = own.first().ok_or("the film has no such frame")?;
        let light = Exposed {
            size: light.size.into(),
            light: &light.light,
            front: &light.front,
            sky: &light.open,
        };
        let last = film.finished(&mut gpu, (*moment, *stops, settings), light)?;
        let mut drafts = film.pictures(&mut gpu, &mut shelf);
        let draft = drafts.nth(usize::try_from(number)?);
        let draft = draft.ok_or("the film has no such frame")??;
        let (width, height) = SIZE;
        let row = usize::try_from(width)? * 4;
        let pairs = draft.chunks(row).zip(last.chunks(row));
        let pairs = pairs.map(|(draft, last)| {
            let pixels = draft.chunks(4).chain(last.chunks(4));
            pixels.flat_map(|p| p.iter().take(3)).copied().collect()
        });
        let to = out.join(name(number, ".png"));
        picture::encoded(&to, [2 * width, height], pairs)?;
        writeln!(io::stdout(), "{}: draft and final frame", to.display())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::finish;
    use crate::folder::{LIGHT, name};
    use loom_trace::Painted;
    use std::fs;

    #[test]
    fn light_of_a_frame_that_the_film_does_not_have_is_refused() {
        let folder = std::env::temp_dir().join(format!("loom-past-{}", std::process::id()));
        for number in [48, u32::MAX] {
            drop(fs::remove_dir_all(&folder));
            fs::create_dir_all(&folder).unwrap();
            let light = Painted {
                number,
                ..Painted::default()
            };
            let light = light.into_bytes().unwrap();
            fs::write(folder.join(name(number, LIGHT)), light).unwrap();
            let words = [&folder, &folder.join("out")].map(|to| to.to_string_lossy().into_owned());
            let why = finish(&words).unwrap_err().to_string();
            let wanted = format!("no frame {number} is in a film of 48");
            assert!(why.contains(&wanted), "{why}");
            assert!(!folder.join("out").exists());
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
