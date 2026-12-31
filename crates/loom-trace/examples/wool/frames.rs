#![forbid(unsafe_code)]

mod balls;
mod folder;
mod kept;
mod limit;
mod machine;
mod number;
mod picture;
mod proof;
mod range;
mod shelf;
mod shot;
mod vector;

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use folder::{FRAME, LIGHT, WORLD, found, frame, fresh, name, unfinished};
use loom_film::Record;
use loom_trace::{Painted, Painter, Tracer, World};
use number::percent;

const HOW: &str = "\
frames balls <a folder of fibres> <a film's folder>
    writes one frame of two woolly balls: their fibres, 1920x1080, 320 samples at most
frames shot <a film's folder> [first] [last]
    writes frames of a loom-film shot, and says what of its scenes they lack;
    a folder takes one film, so an older one in it is an error
frames draw <a film's folder> <a folder for pictures> [first] [last] [samples] [grain]
    draws the frames from first up to last, or all of them, with no window;
    a pixel takes samples until its grain, a share as 0.2, is under the level, or it has the most;
    each frame is cleaned, a -grain.png beside it shows it before that,
    and those with too much grain left are named at the end;
    draws none if one of them is not in the folder or holds another frame, or if
    the folder for pictures holds a master
frames limit <minutes> <frames> <width> <height> <ns a sample> [ns a sample ..]
    the most samples for a film to be drawn in that time, by what draw said of its shots, as 100.417
frames finish <the folder of pictures> <another folder>
    finishes what was drawn of the shot as its draft is finished: a master, its
    record, and a picture of each frame beside its draft; frames that were not all
    drawn by one GPU model and driver, or do not say by which, are an error, and so
    is a folder that already holds a master
frames check <a film's folder> <the finished folder> [first] [last]
    draws and finishes frames again and holds them to the master
frames proof stills <film> <a folder> [second ..]
    pictures of the draft of the proof scene at those seconds of each shot, on any GPU; its films
    are round and long, the scene with one or the other cast, and round-moving and long-moving,
    a slow camera and a moving toy to judge the grain by; they are 1920x1080, or as told, as 960x540
frames proof draw <film> <a folder> [first] [last] [samples] [grain]
    draws final frames of it as draw does, each before and after its cleanup, exposed as the film is
frames proof finish <the folder of those> <another folder>
    a master, its record, its sound, beside.mp4 with the uncleaned frames beside the cleaned, and,
    if all frames are there, the film
frames proof check <the finished folder> [first] [last]
    plays the scene again, draws and finishes its frames again and holds them and the sound to the master
frames proof live <round | long> [seconds]
    the same scene played in a window, on rougher settings";

fn balls(words: &[String]) -> Result<(), Box<dyn Error>> {
    let [fibres, folder] = words else {
        return Err(HOW.into());
    };
    let folder = Path::new(folder);
    fresh(folder)?;
    let (world, frame) = balls::balls(Path::new(fibres))?;
    let record = Record {
        film: "balls".into(),
        size: frame.size.into(),
        rate: 24,
        frames: frame.number + 1,
        samples: Some(frame.samples),
        grain: Some(frame.grain),
        ..Record::default()
    };
    kept::begun(folder, record)?;
    fs::write(folder.join(WORLD), world.into_bytes()?)?;
    fs::write(folder.join(name(frame.number, FRAME)), frame.into_bytes()?)?;
    Ok(())
}

struct Ask {
    folder: PathBuf,
    out: PathBuf,
    frames: Vec<u32>,
    samples: Option<u32>,
    grain: Option<f32>,
}

fn asked(words: &[String]) -> Result<Ask, Box<dyn Error>> {
    let [folder, out, numbers @ ..] = words else {
        return Err(HOW.into());
    };
    unfinished(Path::new(out))?;
    let (numbers, grain) = numbers.split_at(numbers.len().min(3));
    let numbers = numbers.iter().map(|word| word.parse::<u32>());
    let mut numbers = numbers.collect::<Result<Vec<_>, _>>()?.into_iter();
    let (first, last) = (numbers.next(), numbers.next());
    let folder = PathBuf::from(folder);
    let frames = range::wanted(&found(&folder, FRAME)?, first, last);
    let frames = frames.map_err(|why| format!("{}: {why}", folder.display()))?;
    for number in &frames {
        frame(&folder, *number)?;
    }
    Ok(Ask {
        folder,
        out: PathBuf::from(out),
        frames,
        samples: numbers.next(),
        grain: grain.first().map(|word| word.parse()).transpose()?,
    })
}

fn draw(words: &[String]) -> Result<(), Box<dyn Error>> {
    let ask = asked(words)?;
    let start = Instant::now();
    let world = World::from_bytes(&fs::read(ask.folder.join(WORLD))?)?;
    let tracer = Tracer::open()?;
    let gpu = tracer.adapter.get_info();
    let part = kept::part(&ask.folder, (ask.samples, ask.grain), machine::maker(&gpu)?)?;
    let painter = Painter::new(tracer, world)?;
    let built = start.elapsed().as_secs_f64();
    writeln!(
        io::stdout(),
        "{} through {}: the world is built in {built:.1} s",
        gpu.name,
        gpu.backend
    )?;
    fs::create_dir_all(&ask.out)?;
    let mut grainy = Vec::new();
    for number in ask.frames {
        let start = Instant::now();
        let frame = kept::limited(&part, frame(&ask.folder, number)?);
        let film = painter.paint(&frame)?;
        let to = ask.out.join(name(number, LIGHT));
        picture::png(
            &to.with_file_name(name(number, "-grain.png")),
            film.size,
            &rows(&film)?,
        )?;
        let film = film.cleaned();
        let light = rows(&film)?;
        picture::png(&to.with_extension("png"), film.size, &light)?;
        picture::pfm(&to.with_extension("pfm"), film.size, &light)?;
        grainy.extend(over(&film));
        let (size, samples) = (film.size, film.samples);
        let (rays, grain) = (film.rays, percent(film.grain));
        kept::note(&ask.out, &part, number, &film.into_bytes()?)?;
        let took = start.elapsed();
        let own = limit::cost(took, samples, size)?;
        let [width, height] = size;
        writeln!(
            io::stdout(),
            "frame {number}: {width}x{height}, {:.1} of {} samples, {:.1} s, {} ns a sample, {rays} rays, grain {grain}",
            own.samples,
            frame.samples,
            took.as_secs_f64(),
            own.price,
        )?;
    }
    writeln!(io::stdout(), "{}", told(&grainy))?;
    Ok(())
}

fn rows(film: &Painted) -> Result<Vec<Vec<[f32; 3]>>, Box<dyn Error>> {
    let light = film.light.iter().map(|[r, g, b, _]| [*r, *g, *b]);
    let light: Vec<_> = light.collect();
    let rows = light.chunks(usize::try_from(film.size[0])?);
    Ok(rows.map(<[_]>::to_vec).collect())
}

fn over(film: &Painted) -> Option<String> {
    let [width, height] = film.size.map(f64::from);
    let share = f64::from(film.over) / (width * height);
    (film.over > 0).then(|| format!("{} ({})", film.number, percent(Some(share))))
}

fn told(grainy: &[String]) -> String {
    if grainy.is_empty() {
        return "no frame ran out of samples with too much grain left".to_owned();
    }
    let frames = grainy.join(", ");
    format!(
        "frames that ran out of samples, and how many of their pixels have too much grain left: {frames}"
    )
}

fn limit(words: &[String]) -> Result<u64, Box<dyn Error>> {
    let (film, measured) = words.split_at(words.len().min(4));
    let film = film.iter().map(|word| word.parse::<u64>());
    let film = film.collect::<Result<Vec<_>, _>>()?;
    let [minutes, frames, width, height] = film.as_slice() else {
        return Err(HOW.into());
    };
    let measured = measured.iter().map(|word| word.parse());
    let measured = measured.collect::<Result<Vec<_>, _>>()?;
    limit::most(*minutes, *frames, [*width, *height], &measured)
}

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.split_first() {
        Some((verb, rest)) if verb == "balls" => balls(rest),
        Some((verb, rest)) if verb == "draw" => draw(rest),
        Some((verb, rest)) if verb == "limit" => {
            writeln!(io::stdout(), "{} samples a pixel at most", limit(rest)?)?;
            Ok(())
        }
        Some((verb, rest)) if verb == "shot" => shot::shot(rest),
        Some((verb, rest)) if verb == "finish" => shot::finish(rest),
        Some((verb, rest)) if verb == "check" => shot::check(rest),
        Some((verb, rest)) if verb == "proof" => proof::work::proof(rest),
        _ => Err(HOW.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::{asked, limit, over, percent, told};
    use crate::folder::{FRAME, LIGHT, light, name};
    use crate::limit::cost;
    use loom_film::Fingerprint;
    use loom_trace::{Frame, Painted};
    use std::fs;
    use std::time::Duration;

    #[test]
    fn the_limit_of_a_measured_shot_fits_the_time_the_film_may_take() {
        let size = [1920, 1080];
        let pixels = 1920 * 1080;
        for (picoseconds, fits) in [(100_400, 240), (100_499, 239), (99_600, 242), (400, 60_281)] {
            let took = Duration::from_nanos(pixels * 100 * picoseconds / 1000);
            let shot = cost(took, 100 * pixels, size).unwrap();
            let words = format!("600 720 1920 1080 {}", shot.price);
            let words: Vec<_> = words.split(' ').map(str::to_owned).collect();
            assert_eq!(limit(&words).unwrap(), fits, "{picoseconds}");
            let film = |samples| u128::from(720 * pixels * samples) * u128::from(picoseconds);
            let time = 600 * 60 * 1_000_000_000_000;
            assert!(film(fits) <= time && film(fits + 1) > time);
        }
    }

    #[test]
    fn a_frame_of_one_sample_says_that_its_grain_is_unknown_and_not_that_it_has_none() {
        let one = Painted {
            number: 7,
            size: [4, 2],
            samples: 8,
            over: 8,
            ..Painted::default()
        };
        assert_eq!(percent(one.grain), "unknown");
        let ran_out = told(&over(&one).into_iter().collect::<Vec<_>>());
        assert!(ran_out.ends_with(": 7 (100.00 %)"), "{ran_out}");
        let clean = Painted {
            grain: Some(0.0),
            over: 0,
            ..one
        };
        assert_eq!(percent(clean.grain), "0.00 %");
        assert_eq!(over(&clean), None);
    }

    #[test]
    fn a_file_that_holds_another_frame_is_refused_before_any_is_drawn() {
        let folder = std::env::temp_dir().join(format!("loom-copied-{}", std::process::id()));
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).unwrap();
        for (file, number) in [(1, 1), (2, 2), (3, 2)] {
            let frame = Frame {
                number,
                ..Frame::default()
            };
            let drawn = Painted {
                number,
                ..Painted::default()
            };
            let [frame, drawn] = [frame.into_bytes(), drawn.into_bytes()].map(Result::unwrap);
            fs::write(folder.join(name(file, FRAME)), frame).unwrap();
            fs::write(folder.join(name(file, LIGHT)), drawn).unwrap();
        }
        let from = |first: &str, last: &str| {
            let to = folder.to_string_lossy().into_owned();
            asked(&[to.clone(), to, first.into(), last.into()])
        };
        assert_eq!(from("1", "2").unwrap().frames, [1, 2]);
        let why = from("1", "3").err().unwrap().to_string();
        assert!(why.contains("frame-000003.bin holds frame 2"), "{why}");
        let light = |number| {
            let bytes = fs::read(folder.join(name(number, LIGHT))).unwrap();
            light(&folder, number, Fingerprint::of(&bytes))
        };
        assert!(light(2).is_ok());
        let why = light(3).unwrap_err().to_string();
        assert!(why.contains("frame-000003.light holds frame 2"), "{why}");
        fs::remove_dir_all(folder).unwrap();
    }
}
