use loom_film::{Film, MACHINE, Maker, OS, Raw, Record, SOURCE, exr_size, video_tool};
use loom_render::wgpu::AdapterInfo;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::ops::Range;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub(crate) type Failed = Box<dyn Error>;

pub(crate) fn plain(why: impl std::fmt::Display) -> Failed {
    why.to_string().into()
}

const HEAD: u64 = 1 << 16;
pub(crate) const COMMITS: [&str; 2] = ["loom", "scene"];

fn told(line: &[&str]) -> Result<Vec<u8>, Failed> {
    let [program, args @ ..] = line else {
        return Err("no program to ask".into());
    };
    let out = Command::new(program).args(args).output();
    let out = out.map_err(|why| format!("{program} does not start, is it installed? {why}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{}: {why}", line.join(" ")).into());
    }
    Ok(out.stdout)
}

fn said(line: &[&str]) -> Result<String, Failed> {
    Ok(String::from_utf8_lossy(&told(line)?).trim().to_owned())
}

pub(crate) fn tool() -> Result<String, Failed> {
    video_tool(&said(&["ffmpeg", "-version"])?).map_err(plain)
}

pub(crate) fn maker(gpu: &AdapterInfo) -> Result<Maker, Failed> {
    Ok(Maker::new(&said(MACHINE)?, &said(OS)?, gpu))
}

pub(crate) fn commits() -> Result<BTreeMap<String, String>, Failed> {
    if SOURCE.is_empty() {
        return Err("this program was built outside a git checkout of loom, so it cannot say of what source it is".into());
    }
    Ok(COMMITS
        .map(|name| (name.to_owned(), SOURCE.to_owned()))
        .into())
}

pub(crate) fn moved(record: &Record) -> Result<Vec<String>, Failed> {
    let now = commits()?;
    let names: BTreeSet<_> = now.keys().chain(record.commits.keys()).collect();
    let at = |commits: &BTreeMap<String, String>, name| {
        let own = commits.get(name).map(String::as_str);
        own.unwrap_or("no commit").to_owned()
    };
    let both = names.into_iter().map(|name| {
        let [own, now] = [&record.commits, &now].map(|commits| at(commits, name));
        (own != now).then(|| format!("the film is made with {name} at {own}, and this is {now}"))
    });
    Ok(both.flatten().collect())
}

pub(crate) fn image(number: u32) -> String {
    format!("frame-{number:06}.exr")
}

fn sized(image: &Path, size: (u32, u32)) -> Result<(), Failed> {
    let file = image.display();
    let mut head = Vec::new();
    let open = fs::File::open(image).map_err(|why| format!("{file}: {why}"))?;
    open.take(HEAD).read_to_end(&mut head)?;
    let own = exr_size(&head).ok_or_else(|| format!("{file} is no image of a master"))?;
    if own == size {
        return Ok(());
    }
    let [own, size] = [own, size].map(|(width, height)| format!("{width}x{height}"));
    Err(format!("{file} is {own}, and the film is {size}").into())
}

pub(crate) fn kept<W>(
    (film, master): (&Film<W>, &Path),
    which: Range<u32>,
    each: impl FnMut(u32, Raw) -> Result<(), Failed>,
) -> Result<(), Failed> {
    for number in which.clone() {
        sized(&master.join(image(number)), film.size())?;
    }
    let args = film.from_master(&which, master);
    read(args, film.size(), which, each)
}

fn ended(mut ffmpeg: Child) -> Result<(), Failed> {
    let ended = ffmpeg.wait()?;
    if ended.success() {
        return Ok(());
    }
    Err(format!("ffmpeg failed: {ended}").into())
}

fn ffmpeg(args: Vec<OsString>, [reads, writes]: [bool; 2]) -> Result<Child, Failed> {
    let pipe = |on| if on { Stdio::piped() } else { Stdio::null() };
    let started = Command::new("ffmpeg")
        .args(args)
        .stdin(pipe(reads))
        .stdout(pipe(writes))
        .spawn();
    Ok(started.map_err(|why| format!("ffmpeg does not start: {why}"))?)
}

pub(crate) fn fed(
    args: Vec<OsString>,
    feed: impl FnOnce(&mut dyn Write) -> Result<(), Failed>,
) -> Result<(), Failed> {
    let mut ffmpeg = ffmpeg(args, [true, false])?;
    let into = ffmpeg.stdin.take();
    let given = into.map_or(Ok(()), |mut into| feed(&mut into));
    ended(ffmpeg)?;
    given
}

fn read(
    args: Vec<OsString>,
    size: (u32, u32),
    which: Range<u32>,
    mut each: impl FnMut(u32, Raw) -> Result<(), Failed>,
) -> Result<(), Failed> {
    let mut ffmpeg = ffmpeg(args, [false, true])?;
    let mut from = ffmpeg.stdout.take().ok_or("ffmpeg writes nothing")?;
    let mut bytes = vec![0; Raw::long(size)];
    let mut taken = Ok(());
    for number in which {
        taken = from
            .read_exact(&mut bytes)
            .map_err(|why| format!("a frame of the master is damaged or not there: {why}").into())
            .and_then(|()| Raw::from_bytes(size, &bytes).ok_or_else(|| "half a frame".into()))
            .and_then(|raw| each(number, raw));
        if taken.is_err() {
            break;
        }
    }
    drop(from);
    taken?;
    ended(ffmpeg)
}
