use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::path::Path;

use loom_film::{Film, Moment, Raw, Record, Shutter};
use loom_render::{Exposed, Gpu, GpuError, Settings};
use loom_trace::{Painted, Painter, Reel, Tracer, World};

use crate::folder::{FRAME, LIGHT, MASTER, RECORD, WORLD, found, frame, fresh, light, name};
use crate::kept::{FINISHED, begun, claimed, held, joined, limited, master, recorded, written};
use crate::limit::{GRAIN, SAMPLES};
use crate::machine::{maker, moved, plain, tool};
use crate::shelf::{Shelf, film};
use crate::{HOW, picture, range};

const SIZE: (u32, u32) = (640, 360);
const FILM: &str = "shelf";

type Failed = Box<dyn Error>;

fn opened() -> Result<(Film<Shelf>, Gpu, Shelf), Failed> {
    let mut gpu = Gpu::offscreen_linear(SIZE)?;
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
    let record = Record {
        samples: Some(SAMPLES),
        grain: Some(GRAIN),
        ..Record::of(FILM, &film)
    };
    begun(folder, record)?;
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

fn whole(
    film: &Film<Shelf>,
    (gpu, shelf): (&mut Gpu, &mut Shelf),
    light: &Painted,
) -> Result<Raw, Failed> {
    let own = ends(film, (gpu, shelf), light.number..light.number + 1)?;
    let (moment, stops, settings) = own.first().ok_or("the film has no such frame")?;
    let light = Exposed {
        size: light.size.into(),
        light: &light.light,
        front: &light.front,
        sky: &light.open,
    };
    Ok(film.finished_raw(gpu, (*moment, *stops, settings), light)?)
}

pub(crate) fn finish(words: &[String]) -> Result<(), Failed> {
    let [drawn, out] = words else {
        return Err(HOW.into());
    };
    let (drawn, out) = (Path::new(drawn), Path::new(out));
    let film = film(SIZE)?;
    let (mut record, lights) = joined(drawn, &drawn_of(&film, drawn)?)?;
    record.fits(FILM, &film).map_err(plain)?;
    record.tool = Some(tool()?);
    let (film, mut gpu, mut shelf) = opened()?;
    let own = maker(&gpu.wgpu().adapter_info())?;
    record.makers.insert("finished".into(), own);
    record.finished(&FINISHED)?;
    claimed(out)?;
    let set = gpu.settings();
    for (number, print) in lights {
        gpu.set(&set);
        let light = light(drawn, number, print)?;
        let last = whole(&film, (&mut gpu, &mut shelf), &light)?;
        master(&film, out, (number, &last))?;
        record.keep(number, &last);
        let mut drafts = film.raw(&mut gpu, &mut shelf, number..number + 1);
        let (_, draft) = drafts.next().ok_or("the film has no such frame")??;
        let [draft, last] = [draft, last].map(|raw| raw.pixels());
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
    recorded(out, &record)?;
    writeln!(io::stdout(), "{}", out.join(RECORD).display())?;
    Ok(())
}

pub(crate) fn check(words: &[String]) -> Result<(), Failed> {
    let [folder, out, numbers @ ..] = words else {
        return Err(HOW.into());
    };
    let (folder, out) = (Path::new(folder), Path::new(out));
    let numbers = numbers.iter().map(|word| word.parse::<u32>());
    let numbers = numbers.collect::<Result<Vec<_>, _>>()?;
    let record = written(&out.join(RECORD))?;
    record.fits(FILM, &film(SIZE)?).map_err(plain)?;
    record.finished(&FINISHED).map_err(plain)?;
    let there: Vec<u32> = record.prints.keys().copied().collect();
    if numbers.is_empty() && found(&out.join(MASTER), ".exr")? != there {
        let out = out.display();
        return Err(format!("{out}: the record and the master do not have the same frames").into());
    }
    for why in moved(&record)? {
        writeln!(io::stdout(), "{why}")?;
    }
    let (first, last) = (numbers.first().copied(), numbers.get(1).copied());
    let which = range::wanted(&there, first, last)?;
    tool()?;
    let world = World::from_bytes(&fs::read(folder.join(WORLD))?)?;
    let tracer = Tracer::open()?;
    let (film, mut gpu, mut shelf) = opened()?;
    let makers = [
        ("drawn".to_owned(), maker(&tracer.adapter.get_info())?),
        ("finished".to_owned(), maker(&gpu.wgpu().adapter_info())?),
    ];
    let makers = makers.into();
    let painter = Painter::new(tracer, world)?;
    let mut others = 0;
    for number in which {
        let ask = limited(&record, frame(folder, number)?);
        let mut again = || {
            let again = whole(
                &film,
                (&mut gpu, &mut shelf),
                &painter.paint(&ask)?.cleaned(),
            )?;
            held((&film, out), (&record, &makers), (number, &again))
        };
        if !(again()? || again()?) {
            others += 1;
        }
    }
    if others > 0 {
        return Err(format!("{others} frames are not those of the record").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{FILM, GRAIN, SAMPLES, SIZE, check, film, finish, shot};
    use crate::folder::{FRAME, LIGHT, MASTER, RECORD, WORLD, name};
    use crate::kept::FINISHED;
    use loom_film::{FFMPEG, Fingerprint, Maker, Record};
    use loom_trace::{Frame, Painted, World};
    use std::fs;

    type Change = fn(&mut Record);

    fn finished() -> Record {
        let maker = Maker {
            machine: "one".into(),
            os: "Linux".into(),
            gpu: "RTX 4090".into(),
            driver: "620".into(),
        };
        let makers = FINISHED.steps.iter();
        let commits = FINISHED.commits.iter();
        Record {
            samples: Some(SAMPLES),
            grain: Some(GRAIN),
            tool: Some(format!("ffmpeg version {FFMPEG} Copyright")),
            commits: commits.map(|name| ((*name).into(), "1".into())).collect(),
            makers: makers.map(|step| ((*step).into(), maker.clone())).collect(),
            prints: [(3, Fingerprint::of(b"3")), (4, Fingerprint::of(b"4"))].into(),
            ..Record::of(FILM, &film(SIZE).unwrap())
        }
    }

    #[test]
    fn a_shot_leaves_a_finished_master_and_its_record_alone() {
        let out = std::env::temp_dir().join(format!("loom-kept-{}", std::process::id()));
        drop(fs::remove_dir_all(&out));
        let image = out.join(MASTER).join(name(3, ".exr"));
        fs::create_dir_all(out.join(MASTER)).unwrap();
        fs::write(&image, "3").unwrap();
        let text = finished().text().unwrap();
        fs::write(out.join(RECORD), &text).unwrap();
        let to = out.to_string_lossy().into_owned();
        for held in [
            shot(std::slice::from_ref(&to)),
            crate::balls(&[to.clone(), to]),
        ] {
            let why = held.unwrap_err().to_string();
            assert!(why.contains("already holds a master"), "{why}");
        }
        assert_eq!(fs::read_to_string(out.join(RECORD)).unwrap(), text);
        assert_eq!(fs::read(image).unwrap(), b"3");
        fs::remove_dir_all(out).unwrap();
    }

    #[test]
    fn pictures_are_not_drawn_over_those_of_a_finished_film() {
        let base = std::env::temp_dir().join(format!("loom-over-{}", std::process::id()));
        drop(fs::remove_dir_all(&base));
        let [folder, out] = ["film", "finished"].map(|name| base.join(name));
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(out.join(MASTER)).unwrap();
        let frame = Frame {
            number: 3,
            ..Frame::default()
        };
        let world = World::default().into_bytes().unwrap();
        fs::write(folder.join(WORLD), world).unwrap();
        fs::write(folder.join(name(3, FRAME)), frame.into_bytes().unwrap()).unwrap();
        fs::write(folder.join(RECORD), finished().text().unwrap()).unwrap();
        fs::write(out.join(name(3, ".png")), "draft and final").unwrap();
        let words = [&folder, &out].map(|to| to.to_string_lossy().into_owned());
        let why = crate::draw(&words).unwrap_err().to_string();
        assert!(why.contains("already holds a master"), "{why}");
        let mut left: Vec<_> = fs::read_dir(&out)
            .unwrap()
            .map(|f| f.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, [&*name(3, ".png"), MASTER]);
        assert_eq!(
            fs::read(out.join(name(3, ".png"))).unwrap(),
            b"draft and final"
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_finished_record_that_leaves_something_out_is_not_checked() {
        let out = std::env::temp_dir().join(format!("loom-lacks-{}", std::process::id()));
        drop(fs::remove_dir_all(&out));
        fs::create_dir_all(out.join(MASTER)).unwrap();
        fs::write(out.join(MASTER).join(name(3, ".exr")), "").unwrap();
        fs::write(out.join(MASTER).join(name(4, ".exr")), "").unwrap();
        let changes: [(&str, Change); 6] = [
            ("no tool", |own| own.tool = None),
            ("no commit of loom", |own| {
                drop(own.commits.remove("loom"));
            }),
            ("no commit of scene", |own| {
                drop(own.commits.remove("scene"));
            }),
            ("no sample limit", |own| own.samples = None),
            ("no grain level", |own| own.grain = None),
            ("do not have the same frames", |own| {
                own.prints.retain(|number, _| *number != 4);
            }),
        ];
        for (wanted, change) in changes {
            let mut own = finished();
            change(&mut own);
            fs::write(out.join(RECORD), own.text().unwrap()).unwrap();
            let to = out.to_string_lossy().into_owned();
            let why = check(&[to.clone(), to]).unwrap_err().to_string();
            assert!(why.contains(wanted), "{why}");
        }
        fs::remove_dir_all(out).unwrap();
    }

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
