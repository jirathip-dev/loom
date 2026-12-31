use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;

use loom_film::{Export, Film, Fingerprint, Moment, Needs, Opened, Raw, Record, Shutter};
use loom_render::{Exposed, Gpu, Settings};
use loom_trace::{Missing, Painted, Painter, Reel, Tracer};

use super::dress::Finery;
use super::feel::SEED;
use super::pair::{self, CLEANED, GRAINY};
use super::run::Run;
use super::show::{Props, SIZE, Show};
use super::stage::Detail;
use crate::folder::{LIGHT, MASTER, RECORD, found, light, name, unfinished};
use crate::kept::{claimed, held, joined, master, note, recorded, written};
use crate::limit::{GRAIN, SAMPLES, cost};
use crate::machine::{COMMITS, Failed, commits, fed, kept, maker, moved, plain, tool};
use crate::number::percent;
use crate::{HOW, picture, range};

const SCENES: u16 = 8;
const SETTLE: u16 = 4;
const SOUND: &str = "sound.wav";
const FINISHED: Needs<'_> = Needs {
    steps: &["drawn", "finished"],
    commits: &COMMITS,
    seeds: &["mixer"],
    samples: true,
    sound: true,
};

fn say(what: impl Display) -> Result<(), Failed> {
    Ok(writeln!(io::stdout(), "{what}")?)
}

fn sized(words: &[String]) -> Result<(Vec<&String>, (u32, u32)), Failed> {
    let (sizes, others): (Vec<_>, Vec<_>) = words.iter().partition(|own| own.contains('x'));
    let size = match sizes.as_slice() {
        [] => SIZE,
        [own] => {
            let both = own.split_once('x');
            let both = both.and_then(|(one, other)| one.parse().ok().zip(other.parse().ok()));
            both.ok_or_else(|| format!("{own} is no size, as 960x540 is"))?
        }
        [_, more, ..] => return Err(format!("{more} is a second size").into()),
    };
    Ok((others, size))
}

fn told(words: &[String]) -> Result<(Vec<f32>, (u32, u32)), Failed> {
    let (numbers, size) = sized(words)?;
    let numbers = numbers.into_iter().map(|own| number(own));
    Ok((numbers.collect::<Result<_, _>>()?, size))
}

fn number<T: FromStr>(word: &str) -> Result<T, Failed> {
    let own = word.parse();
    Ok(own.map_err(|_| format!("{word} is no number that fits here"))?)
}

pub(crate) fn at_most(words: &[String], most: usize) -> Result<(), Failed> {
    match words.get(most) {
        Some(more) => Err(format!("{more} is one word too many\n{HOW}").into()),
        None => Ok(()),
    }
}

fn counted(word: Option<&String>) -> Result<Option<u32>, Failed> {
    word.map(|own| number(own)).transpose()
}

#[derive(Debug, PartialEq)]
struct Asked {
    range: [Option<u32>; 2],
    limits: (u32, f32),
    size: (u32, u32),
}

fn asked(words: &[String]) -> Result<Asked, Failed> {
    let (numbers, size) = sized(words)?;
    let numbers: Vec<String> = numbers.into_iter().cloned().collect();
    at_most(&numbers, 4)?;
    let nth = |own: usize| counted(numbers.get(own));
    let grain = numbers.get(3).map(|own| number(own)).transpose()?;
    Ok(Asked {
        range: [nth(0)?, nth(1)?],
        limits: (nth(2)?.unwrap_or(SAMPLES), grain.unwrap_or(GRAIN)),
        size,
    })
}

struct Studio {
    run: Arc<Run>,
    film: Film<Props>,
    gpu: Gpu,
    props: Props,
}

impl Studio {
    fn open(show: Show, size: (u32, u32)) -> Result<Self, Failed> {
        let start = Instant::now();
        let run = Arc::new(show.run(Detail::FILM).ok_or("a toy has no form")?);
        let film = show.film(&run, size, 0.0)?;
        let mut gpu = Gpu::offscreen_linear(size)?;
        let props = Show::props(&mut gpu, &run, Finery::FILM);
        say(format_args!(
            "{}: {} steps, {} pairs of things that touched, {} sounds, a toy pressed to {} of its volume, played in {:.1} s",
            show.name,
            run.ticks.len(),
            run.met.len(),
            run.plays.len(),
            percent(Some(run.least_volume.into())),
            start.elapsed().as_secs_f64()
        ))?;
        Ok(Self {
            run,
            film,
            gpu,
            props,
        })
    }

    fn sound(&self) -> Vec<u8> {
        let mixer = &self.run.mixer;
        loom_audio::wav(&self.film.sound(mixer), mixer.rate())
    }
}

pub(crate) fn named(name: &str) -> Result<Show, Failed> {
    Ok(Show::named(name).ok_or_else(|| format!("no film of the proof is named {name}\n{HOW}"))?)
}

fn finished(
    film: &Film<Props>,
    gpu: &mut Gpu,
    seen: (Moment, f32, &Settings),
    light: &Painted,
) -> Result<Raw, Failed> {
    let light = Exposed {
        size: light.size.into(),
        light: &light.light,
        front: &light.front,
        sky: &light.open,
    };
    Ok(film.finished_raw(gpu, seen, light)?)
}

fn png(to: &Path, raw: &Raw) -> Result<(), Failed> {
    let size = raw.size();
    let row = usize::try_from(size.0)? * 4;
    let pixels = raw.pixels();
    let rows = pixels.chunks(row).map(|row| {
        let own = row.chunks(4).flat_map(|p| p.iter().take(3));
        own.copied().collect()
    });
    Ok(picture::encoded(to, size.into(), rows)?)
}

pub(crate) fn painted(
    gpu: &mut Gpu,
    frame: &mut Opened<'_, Props>,
    tracer: &Tracer,
    (samples, grain): (u32, f32),
) -> Result<(Painted, BTreeSet<Missing>), Failed> {
    let mut reel = Reel::default();
    let seen = frame.scenes(gpu, |gpu, scene| reel.moment(gpu, scene))?;
    let mut ask = reel.frame(gpu, seen, (frame.moment.frame, samples));
    ask.grain = grain;
    let painter = Painter::new(tracer.clone(), reel.world)?;
    Ok((painter.paint(&ask)?, reel.missing))
}

fn shutter() -> Shutter {
    Shutter {
        scenes: SCENES,
        ..Shutter::default()
    }
}

fn stills(words: &[String]) -> Result<(), Failed> {
    let [which, out, more @ ..] = words else {
        return Err(HOW.into());
    };
    let show = named(which)?;
    let (at, size) = told(more)?;
    let run = Arc::new(show.run(Detail::FILM).ok_or("a toy has no form")?);
    let mut gpu = Gpu::offscreen(size)?;
    let mut props = Show::props(&mut gpu, &run, Finery::FILM);
    fs::create_dir_all(out)?;
    for at in if at.is_empty() { vec![0.5] } else { at } {
        let mut film = show.film(&run, size, at)?;
        film.settle = SETTLE;
        for still in film.stills(&mut gpu, &mut props) {
            let still = still?;
            let to = Path::new(out).join(format!("{}-{at}.png", still.id));
            let row = usize::try_from(size.0)? * 4;
            let rows = still.pixels.chunks(row).map(|row| {
                let own = row.chunks(4).flat_map(|p| p.iter().take(3));
                own.copied().collect()
            });
            picture::encoded(&to, size.into(), rows)?;
            say(to.display())?;
        }
    }
    Ok(())
}

fn draw(words: &[String]) -> Result<(), Failed> {
    let [which, out, more @ ..] = words else {
        return Err(HOW.into());
    };
    let (show, out) = (named(which)?, Path::new(out));
    let Asked {
        range: [first, last],
        limits: (samples, grain),
        size,
    } = asked(more)?;
    unfinished(out)?;
    let tracer = Tracer::open()?;
    let drawn = maker(&tracer.adapter.get_info())?;
    let mut own = Studio::open(show, size)?;
    let there: Vec<u32> = (0..own.film.frames()).collect();
    let wanted = range::wanted(&there, first, last)?;
    let part = Record {
        samples: Some(samples),
        grain: Some(grain),
        seeds: [("mixer".to_owned(), SEED)].into(),
        commits: commits()?,
        makers: [("drawn".to_owned(), drawn)].into(),
        ..Record::of(show.name, &own.film)
    };
    fs::create_dir_all(out)?;
    let which = wanted.first().copied().unwrap_or(0)..wanted.last().map_or(0, |own| own + 1);
    let mut missing = BTreeSet::new();
    let (film, props) = (&own.film, &mut own.props);
    film.open((&mut own.gpu, props), which, shutter(), |gpu, mut frame| {
        let start = Instant::now();
        let number = frame.moment.frame;
        let (light, lacks) = painted(gpu, &mut frame, &tracer, (samples, grain))?;
        missing.extend(lacks);
        let seen = (frame.moment, frame.stops, &frame.settings);
        png(&out.join(name(number, GRAINY)), &finished(film, gpu, seen, &light)?)?;
        let light = light.cleaned();
        png(&out.join(name(number, CLEANED)), &finished(film, gpu, seen, &light)?)?;
        let (took, share) = (start.elapsed(), percent(light.grain));
        let price = cost(took, light.samples, light.size)?;
        let over = light.over;
        let light = light.into_bytes()?;
        pair::noted(out, number, &light)?;
        note(out, &part, number, &light)?;
        say(format_args!(
            "frame {number}: {:.1} of {samples} samples, {:.1} s, {} ns a sample, grain {share}, {over} pixels with too much left",
            price.samples,
            took.as_secs_f64(),
            price.price,
        ))
    })?;
    for what in missing {
        say(format_args!("not in these frames: {what}"))?;
    }
    Ok(())
}

fn saved(out: &Path, record: &Record) -> Result<Vec<u8>, Failed> {
    let file = out.join(SOUND);
    let own = fs::read(&file).map_err(|why| format!("{}: {why}", file.display()))?;
    if record.sound == Some(Fingerprint::of(&own)) {
        return Ok(own);
    }
    Err(format!("{} is not the sound of the record", file.display()).into())
}

fn heard_again(saved: &[u8], again: &[u8]) -> Result<(), Failed> {
    if saved == again {
        return Ok(());
    }
    Err("the sound of the scene played again is not that of the record".into())
}

fn finish(words: &[String]) -> Result<(), Failed> {
    let [drawn, out] = words else {
        return Err(HOW.into());
    };
    let (drawn, out) = (Path::new(drawn), Path::new(out));
    let numbers = found(drawn, LIGHT)?;
    let numbers = range::wanted(&numbers, None, None)?;
    let (mut record, lights) = joined(drawn, &numbers)?;
    pair::whole(drawn, &lights)?;
    let show = named(&record.film)?;
    record.tool = Some(tool()?);
    unfinished(out)?;
    let mut own = Studio::open(show, record.size)?;
    record.fits(show.name, &own.film).map_err(plain)?;
    let sound = own.sound();
    record.sound = Some(Fingerprint::of(&sound));
    let gpu = maker(&own.gpu.wgpu().adapter_info())?;
    record.makers.insert("finished".into(), gpu);
    record.finished(&FINISHED)?;
    claimed(out)?;
    fs::write(out.join(SOUND), sound)?;
    let first = numbers.first().copied().unwrap_or(0);
    let which = first..first.saturating_add(u32::try_from(numbers.len())?);
    let one = Shutter {
        open: 0.0,
        scenes: 1,
    };
    let (film, props) = (&own.film, &mut own.props);
    film.open((&mut own.gpu, props), which.clone(), one, |gpu, frame| {
        let number = frame.moment.frame;
        let print = lights.get(&number).ok_or("a frame is not drawn")?;
        let light = light(drawn, number, *print)?;
        let seen = (frame.moment, frame.stops, &frame.settings);
        let raw = finished(film, gpu, seen, &light)?;
        master(film, out, (number, &raw))?;
        record.keep(number, &raw);
        Ok::<(), Failed>(())
    })?;
    recorded(out, &record)?;
    say(out.join(RECORD).display())?;
    let pair = out.join("beside.mp4");
    let many = which.end - which.start;
    pair::beside(drawn, &lights, film.rate(), &pair)?;
    say(format_args!(
        "{}: uncleaned on the left, cleaned on the right",
        pair.display()
    ))?;
    if many == film.frames() {
        let to = out.join(show.name).with_extension("mp4");
        let own = film.export(&Export::default(), &out.join(SOUND), &to);
        fed(own, |into| {
            kept((film, &out.join(MASTER)), which, |_, raw| {
                Ok(into.write_all(&raw.pixels())?)
            })
        })?;
        say(to.display())?;
    }
    Ok(())
}

fn check(words: &[String]) -> Result<(), Failed> {
    let [out, more @ ..] = words else {
        return Err(HOW.into());
    };
    at_most(more, 2)?;
    let out = Path::new(out);
    let record = written(&out.join(RECORD))?;
    let show = named(&record.film)?;
    record.finished(&FINISHED).map_err(plain)?;
    let sound = saved(out, &record)?;
    let there: Vec<u32> = record.prints.keys().copied().collect();
    let wanted = range::wanted(&there, counted(more.first())?, counted(more.get(1))?)?;
    for why in moved(&record)? {
        say(why)?;
    }
    tool()?;
    let limits = record
        .samples
        .zip(record.grain)
        .ok_or("the record has no limits")?;
    let tracer = Tracer::open()?;
    let mut own = Studio::open(show, record.size)?;
    record.fits(show.name, &own.film).map_err(plain)?;
    heard_again(&sound, &own.sound())?;
    say("the sound: every sample is the same")?;
    let makers = [
        ("drawn".to_owned(), maker(&tracer.adapter.get_info())?),
        (
            "finished".to_owned(),
            maker(&own.gpu.wgpu().adapter_info())?,
        ),
    ];
    let makers = makers.into();
    let which = wanted.first().copied().unwrap_or(0)..wanted.last().map_or(0, |own| own + 1);
    let mut others = 0;
    let (film, props) = (&own.film, &mut own.props);
    film.open((&mut own.gpu, props), which, shutter(), |gpu, mut frame| {
        let light = painted(gpu, &mut frame, &tracer, limits)?.0.cleaned();
        let seen = (frame.moment, frame.stops, &frame.settings);
        let raw = finished(film, gpu, seen, &light)?;
        let number = frame.moment.frame;
        if !held((film, out), (&record, &makers), (number, &raw))? {
            others += 1;
        }
        Ok::<(), Failed>(())
    })?;
    if others > 0 {
        return Err(format!("{others} frames are not those of the record").into());
    }
    Ok(())
}

pub(crate) fn proof(words: &[String]) -> Result<(), Failed> {
    match words.split_first() {
        Some((verb, rest)) if verb == "stills" => stills(rest),
        Some((verb, rest)) if verb == "draw" => draw(rest),
        Some((verb, rest)) if verb == "finish" => finish(rest),
        Some((verb, rest)) if verb == "check" => check(rest),
        Some((verb, rest)) if verb == "live" => super::live::live(rest),
        _ => Err(HOW.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Asked, SIZE, SOUND, asked, heard_again, proof, saved, told};
    use crate::folder::MASTER;
    use crate::limit::{GRAIN, SAMPLES};
    use loom_film::{Fingerprint, Record};
    use std::fs;
    use std::path::Path;

    fn words(own: &str) -> Vec<String> {
        own.split_whitespace().map(Into::into).collect()
    }

    fn why(own: &str) -> String {
        proof(&words(own)).unwrap_err().to_string()
    }

    #[test]
    fn a_word_that_says_nothing_is_refused_before_a_scene_is_played() {
        assert!(why("").contains("frames proof stills"));
        assert!(why("paint round out").contains("frames proof stills"));
        assert!(why("stills round").contains("frames proof stills"));
        assert!(why("draw").contains("frames proof stills"));
        assert!(why("draw square out").contains("no film of the proof is named square"));
        assert!(why("live square").contains("no film of the proof is named square"));
        assert!(why("stills round out soon").contains("soon is no number"));
        assert!(!Path::new("out").exists());
    }

    #[test]
    fn a_size_may_stand_anywhere_among_the_numbers() {
        assert_eq!(told(&words("1.2 4")).unwrap(), (vec![1.2, 4.0], SIZE));
        let small = (vec![1.2, 4.0], (960, 540));
        assert_eq!(told(&words("1.2 960x540 4")).unwrap(), small);
        assert_eq!(told(&words("960x540 1.2 4")).unwrap(), small);
        assert!(told(&words("960xhigh")).is_err());
    }

    #[test]
    fn a_folder_may_be_named_as_a_size_is() {
        let asked = |own: &str| asked(&words(own)).map_err(|why| why.to_string());
        let whole = Asked {
            range: [Some(0), Some(47)],
            limits: (160, 0.2),
            size: SIZE,
        };
        assert_eq!(asked("0 47 160 0.2").unwrap(), whole);
        let small = Asked {
            size: (960, 540),
            ..whole
        };
        for own in [
            "960x540 0 47 160 0.2",
            "0 47 960x540 160 0.2",
            "0 47 160 0.2 960x540",
        ] {
            assert_eq!(asked(own).unwrap(), small);
        }
        let none = Asked {
            range: [None; 2],
            limits: (SAMPLES, GRAIN),
            size: SIZE,
        };
        assert_eq!(asked("").unwrap(), none);
        for (own, wanted) in [
            ("0 47 160 0.2 9", "9 is one word too many"),
            ("960x540 1920x1080", "1920x1080 is a second size"),
            ("960xhigh", "960xhigh is no size"),
            ("0 47 0.2", "0.2 is no number"),
            ("0 soon", "soon is no number"),
        ] {
            let why = asked(own).unwrap_err();
            assert!(why.contains(wanted), "{own}: {why}");
        }
        let folder = std::env::temp_dir().join(format!("loom-named-{}", std::process::id()));
        let folder = folder.join("1920x1080");
        fs::create_dir_all(folder.join(MASTER)).unwrap();
        let to = folder.to_str().unwrap();
        let why = why(&format!("draw round {to} 0 47 160 0.2"));
        assert!(why.contains("1920x1080 already holds a master"), "{why}");
        fs::remove_dir_all(folder.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_word_too_many_is_refused() {
        assert!(why("check out 1 2 3").contains("3 is one word too many"));
        assert!(why("live round 5 6").contains("6 is one word too many"));
        assert!(why("finish drawn out more").contains("frames proof stills"));
    }

    #[test]
    fn a_saved_sound_that_is_missing_cut_short_or_another_is_told() {
        let out = std::env::temp_dir().join(format!("loom-sound-{}", std::process::id()));
        drop(fs::remove_dir_all(&out));
        fs::create_dir_all(&out).unwrap();
        let wave = |own: f32| loom_audio::wav(&[own; 64], 48_000);
        let whole = wave(0.25);
        let record = Record {
            sound: Some(Fingerprint::of(&whole)),
            ..Record::default()
        };
        let file = out.join(SOUND);
        assert!(
            saved(&out, &record)
                .unwrap_err()
                .to_string()
                .contains(SOUND)
        );
        let mut turned = whole.clone();
        *turned.last_mut().unwrap() ^= 1;
        let harmed = [
            vec![],
            whole[..whole.len() / 2].to_vec(),
            whole[..whole.len() - 1].to_vec(),
            wave(0.5),
            turned,
        ];
        for own in harmed {
            fs::write(&file, &own).unwrap();
            let why = saved(&out, &record).unwrap_err().to_string();
            assert!(why.contains("is not the sound of the record"), "{why}");
        }
        fs::write(&file, &whole).unwrap();
        assert!(saved(&out, &Record::default()).is_err());
        let kept = saved(&out, &record).unwrap();
        heard_again(&kept, &whole).unwrap();
        assert!(heard_again(&kept, &wave(0.5)).is_err());
        fs::remove_dir_all(out).unwrap();
    }
}
