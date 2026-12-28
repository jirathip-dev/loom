use super::{Record, RecordError, level, named};
use crate::film::{counted, rated, sized};
use crate::maker::{plain, told};
use crate::{FilmError, Fingerprint, Maker};
use std::collections::BTreeMap;
use std::fmt::Display;
use std::str::FromStr;

const FIRST: &str = "loom film record 1";

fn line(out: &mut String, words: &[&str]) -> Result<(), RecordError> {
    let unwritable = |what: &str| Err(RecordError::Unwritable(what.into()));
    let Some((value, names)) = words.split_last() else {
        return Ok(());
    };
    for name in names {
        if name.is_empty() || name.contains(char::is_whitespace) {
            return unwritable(name);
        }
    }
    if value.is_empty() || value.trim() != *value || value.contains(char::is_control) {
        return unwritable(value);
    }
    out.push_str(&words.join(" "));
    out.push('\n');
    Ok(())
}

type Found<'a> = BTreeMap<&'a str, (usize, &'a str)>;

struct Lines<'a>(Found<'a>);

fn cut(text: &str) -> Option<(&str, &str)> {
    let (name, value) = text.split_once(' ')?;
    let fits = !name.is_empty() && !name.contains(char::is_whitespace);
    let begins = value.chars().next().is_some_and(|one| !one.is_whitespace());
    (fits && begins).then_some((name, value))
}

fn number<T: FromStr>(at: usize, value: &str) -> Result<T, RecordError> {
    let wrong = |_| RecordError::Line(at, format!("{value:?} is no such number"));
    value.parse().map_err(wrong)
}

fn possible(at: usize, fits: Result<(), FilmError>) -> Result<(), RecordError> {
    fits.map_err(|why| RecordError::Line(at, why.to_string()))
}

fn print(at: usize, value: &str) -> Result<Fingerprint, RecordError> {
    let wrong = || RecordError::Line(at, format!("{value:?} is no fingerprint"));
    Fingerprint::read(value).ok_or_else(wrong)
}

fn once<K: Ord + Display + Clone, T>(
    all: &mut BTreeMap<K, T>,
    at: usize,
    (name, value): (K, T),
) -> Result<(), RecordError> {
    if all.contains_key(&name) {
        return Err(RecordError::Line(at, format!("{name} is there twice")));
    }
    all.insert(name, value);
    Ok(())
}

impl<'a> Lines<'a> {
    fn take(&mut self, name: &str) -> Option<(usize, &'a str)> {
        self.0.remove(name)
    }

    fn need(&mut self, name: &str) -> Result<(usize, &'a str), RecordError> {
        let found = self.take(name);
        found.ok_or_else(|| RecordError::Lacks(name.into()))
    }

    fn size(&mut self) -> Result<(u32, u32), RecordError> {
        let (at, value) = self.need("size")?;
        let wrong = || RecordError::Line(at, format!("{value:?} is no size"));
        let (width, height) = value.split_once('x').ok_or_else(wrong)?;
        let size = (number(at, width)?, number(at, height)?);
        possible(at, sized(size))?;
        Ok(size)
    }

    fn grain(&mut self) -> Result<Option<f32>, RecordError> {
        let Some((at, value)) = self.take("grain") else {
            return Ok(None);
        };
        let own = number(at, value)?;
        if level(own) {
            return Ok(Some(own));
        }
        Err(RecordError::Line(
            at,
            format!("{value:?} is no level of grain"),
        ))
    }

    fn whole(
        &mut self,
        name: &str,
        fits: impl Fn(u32) -> Result<(), FilmError>,
    ) -> Result<u32, RecordError> {
        let (at, value) = self.need(name)?;
        let own = number(at, value)?;
        possible(at, fits(own))?;
        Ok(own)
    }
}

fn maker(step: &str, mut parts: Found<'_>) -> Result<Maker, RecordError> {
    let mut part = |name: &str| {
        let lacks = || RecordError::Lacks(format!("{name} for the step {step}"));
        let (at, value) = parts.remove(name).ok_or_else(lacks)?;
        if plain(value) && told(value) {
            return Ok(value.to_owned());
        }
        Err(RecordError::Line(at, format!("{value:?} names no {name}")))
    };
    let own = Maker {
        machine: part("machine")?,
        os: part("os")?,
        gpu: part("gpu")?,
        driver: part("driver")?,
    };
    match parts.pop_first() {
        Some((name, (at, _))) => Err(RecordError::Line(at, format!("{name:?} is not known"))),
        None => Ok(own),
    }
}

impl Record {
    /// The record as lines of text, each a name and what it has.
    pub fn text(&self) -> Result<String, RecordError> {
        let mut out = format!("{FIRST}\n");
        let (width, height) = self.size;
        line(&mut out, &["film", &self.film])?;
        line(&mut out, &["size", &format!("{width}x{height}")])?;
        line(&mut out, &["rate", &self.rate.to_string()])?;
        line(&mut out, &["frames", &self.frames.to_string()])?;
        if let Some(samples) = self.samples {
            line(&mut out, &["samples", &samples.to_string()])?;
        }
        if let Some(grain) = self.grain {
            let own = grain.to_string();
            if !level(grain) {
                return Err(RecordError::Unwritable(own));
            }
            line(&mut out, &["grain", &own])?;
        }
        if let Some(tool) = &self.tool {
            line(&mut out, &["tool", tool])?;
        }
        if let Some(sound) = &self.sound {
            line(&mut out, &["sound", &sound.to_string()])?;
        }
        for (name, seed) in &self.seeds {
            line(&mut out, &["seed", name, &seed.to_string()])?;
        }
        for (name, commit) in &self.commits {
            line(&mut out, &["commit", name, commit])?;
        }
        if !self.makers.is_empty() {
            named(&self.makers)?;
        }
        for (step, maker) in &self.makers {
            for (part, value) in maker.parts() {
                line(&mut out, &["maker", step, part, value])?;
            }
        }
        for (frame, print) in &self.prints {
            line(&mut out, &["frame", &frame.to_string(), &print.to_string()])?;
        }
        Ok(out)
    }

    /// Reads what `text` wrote. A line that it does not know, one with a blank or padded value, one that is there twice, or a size, rate or number of frames that no `Film` has is an error.
    pub fn read(text: &str) -> Result<Self, RecordError> {
        let mut lines = (1..).zip(text.lines());
        if lines.next().is_none_or(|(_, first)| first != FIRST) {
            return Err(RecordError::Line(1, format!("it is not {FIRST:?}")));
        }
        let mut own = Self::default();
        let mut steps: BTreeMap<&str, Found<'_>> = BTreeMap::new();
        let mut single = Lines(BTreeMap::new());
        for (at, line) in lines {
            let wrong = || RecordError::Line(at, format!("{line:?} is no name with its value"));
            let whole = line.trim_end() == line && !line.contains(char::is_control);
            let (kind, value) = cut(line).filter(|_| whole).ok_or_else(wrong)?;
            let named = || cut(value).ok_or_else(wrong);
            match kind {
                "seed" => {
                    let (name, seed) = named()?;
                    once(&mut own.seeds, at, (name.into(), number(at, seed)?))?;
                }
                "commit" => {
                    let (name, commit) = named()?;
                    once(&mut own.commits, at, (name.into(), commit.into()))?;
                }
                "frame" => {
                    let (frame, own_print) = named()?;
                    let one = (number(at, frame)?, print(at, own_print)?);
                    once(&mut own.prints, at, one)?;
                }
                "maker" => {
                    let (step, part) = named()?;
                    let (part, value) = cut(part).ok_or_else(wrong)?;
                    once(steps.entry(step).or_default(), at, (part, (at, value)))?;
                }
                _ => once(&mut single.0, at, (kind, (at, value)))?,
            }
        }
        own.film = single.need("film")?.1.into();
        own.size = single.size()?;
        own.rate = single.whole("rate", rated)?;
        own.frames = single.whole("frames", |frames| counted(frames.into()))?;
        let samples = single.take("samples");
        own.samples = samples.map(|(at, n)| number(at, n)).transpose()?;
        own.grain = single.grain()?;
        own.tool = single.take("tool").map(|(_, tool)| tool.into());
        let sound = single.take("sound");
        own.sound = sound.map(|(at, own)| print(at, own)).transpose()?;
        for (step, parts) in steps {
            own.makers.insert(step.into(), maker(step, parts)?);
        }
        if let Some((name, (at, _))) = single.0.pop_first() {
            return Err(RecordError::Line(at, format!("{name:?} is not known")));
        }
        let last = own.prints.last_key_value().map(|(frame, _)| *frame);
        match last.filter(|frame| *frame >= own.frames) {
            Some(frame) => Err(RecordError::NoFrame(frame)),
            None => Ok(own),
        }
    }
}
