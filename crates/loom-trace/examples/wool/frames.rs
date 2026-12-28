#![forbid(unsafe_code)]

mod balls;
mod folder;
mod number;
mod picture;
mod range;
mod shelf;
mod shot;
mod vector;

use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use folder::{FRAME, LIGHT, WORLD, found, frame, fresh, name};
use loom_trace::{Painter, Tracer, World};

const HOW: &str = "\
frames balls <a folder of fibres> <a film's folder>
    writes one frame of two woolly balls: their fibres, 1920x1080, 320 samples
frames shot <a film's folder> [first] [last]
    writes frames of a loom-film shot, and says what of its scenes they lack;
    a folder takes one film, so an older one in it is an error
frames draw <a film's folder> <a folder for pictures> [first] [last] [samples]
    draws the frames from first up to last, or all of them, with no window;
    draws none if one of them is not in the folder or holds another frame
frames finish <the folder of pictures> <another folder>
    finishes what was drawn of the shot as its draft is finished, each beside its draft";

fn balls(words: &[String]) -> Result<(), Box<dyn Error>> {
    let [fibres, folder] = words else {
        return Err(HOW.into());
    };
    let folder = Path::new(folder);
    fresh(folder)?;
    let (world, frame) = balls::balls(Path::new(fibres))?;
    fs::write(folder.join(WORLD), world.into_bytes()?)?;
    fs::write(folder.join(name(frame.number, FRAME)), frame.into_bytes()?)?;
    Ok(())
}

struct Ask {
    folder: PathBuf,
    out: PathBuf,
    frames: Vec<u32>,
    samples: Option<u32>,
}

fn asked(words: &[String]) -> Result<Ask, Box<dyn Error>> {
    let [folder, out, numbers @ ..] = words else {
        return Err(HOW.into());
    };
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
    })
}

fn draw(words: &[String]) -> Result<(), Box<dyn Error>> {
    let ask = asked(words)?;
    let start = Instant::now();
    let world = World::from_bytes(&fs::read(ask.folder.join(WORLD))?)?;
    let tracer = Tracer::open()?;
    let gpu = tracer.adapter.get_info();
    let painter = Painter::new(tracer, world)?;
    let built = start.elapsed().as_secs_f64();
    writeln!(
        io::stdout(),
        "{} through {}: the world is built in {built:.1} s",
        gpu.name,
        gpu.backend
    )?;
    fs::create_dir_all(&ask.out)?;
    for number in ask.frames {
        let start = Instant::now();
        let mut frame = frame(&ask.folder, number)?;
        frame.samples = ask.samples.unwrap_or(frame.samples);
        let film = painter.paint(&frame)?;
        let light = film.light.iter().map(|[r, g, b, _]| [*r, *g, *b]);
        let light: Vec<_> = light.collect();
        let rows = light.chunks(usize::try_from(film.size[0])?);
        let rows: Vec<_> = rows.map(<[_]>::to_vec).collect();
        let to = ask.out.join(name(number, LIGHT));
        picture::png(&to.with_extension("png"), film.size, &rows)?;
        picture::pfm(&to.with_extension("pfm"), film.size, &rows)?;
        let [width, height] = film.size;
        let (rays, grain) = (film.rays, film.grain.unwrap_or_default());
        fs::write(to, film.into_bytes()?)?;
        writeln!(
            io::stdout(),
            "frame {number}: {width}x{height}, {} samples, {:.1} s, {} rays, grain {:.2} %",
            frame.samples,
            start.elapsed().as_secs_f64(),
            rays,
            100.0 * grain,
        )?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match words.split_first() {
        Some((verb, rest)) if verb == "balls" => balls(rest),
        Some((verb, rest)) if verb == "draw" => draw(rest),
        Some((verb, rest)) if verb == "shot" => shot::shot(rest),
        Some((verb, rest)) if verb == "finish" => shot::finish(rest),
        _ => Err(HOW.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::asked;
    use crate::folder::{FRAME, LIGHT, light, name};
    use loom_trace::{Frame, Painted};
    use std::fs;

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
        assert!(light(&folder, 2).is_ok());
        let why = light(&folder, 3).unwrap_err().to_string();
        assert!(why.contains("frame-000003.light holds frame 2"), "{why}");
        fs::remove_dir_all(folder).unwrap();
    }
}
