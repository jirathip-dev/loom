#![forbid(unsafe_code)]

mod film;

use film::Props;
use loom_audio::Mixer;
use loom_film::{Export, Film};
use loom_render::Gpu;
use std::error::Error;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};

const SIZE: (u32, u32) = (1080, 1920);
const RATE: u32 = 30;
const HOW: &str = "shapes [film | draft | storyboard] [folder]";

type Done = Result<(), Box<dyn Error>>;

fn main() -> Done {
    let mut args = std::env::args().skip(1);
    let what = args.next().unwrap_or_else(|| "film".into());
    let folder = args.next().unwrap_or_else(|| "target/film".into());
    let folder = Path::new(&folder);
    let mut mixer = film::mixer();
    let film = film::film(SIZE, RATE, &mut mixer)?;
    std::fs::create_dir_all(folder)?;
    match what.as_str() {
        "film" => video(&film, &mixer, folder, "shapes"),
        "draft" => video(&film.draft(), &mixer, folder, "shapes-draft"),
        "storyboard" => storyboard(&film, &folder.join("shapes-storyboard")),
        _ => Err(HOW.into()),
    }
}

fn open(film: &Film<Props>) -> Result<(Gpu, Props), Box<dyn Error>> {
    let mut gpu = Gpu::offscreen(film.size())?;
    let props = Props::new(&mut gpu);
    Ok((gpu, props))
}

fn ffmpeg(args: Vec<OsString>, feed: impl FnOnce(&mut dyn Write) -> Done) -> Done {
    let mut ffmpeg = Command::new("ffmpeg")
        .args(args)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|why| format!("ffmpeg does not start, is it installed? {why}"))?;
    let given = ffmpeg
        .stdin
        .take()
        .map_or(Ok(()), |mut into| feed(&mut into));
    let ended = ffmpeg.wait()?;
    if !ended.success() {
        return Err(format!("ffmpeg failed: {ended}").into());
    }
    given
}

fn say(what: &Path) -> Done {
    Ok(writeln!(io::stdout(), "{}", what.display())?)
}

fn video(film: &Film<Props>, mixer: &Mixer, folder: &Path, name: &str) -> Done {
    let [sound, out] = ["wav", "mp4"].map(|kind| folder.join(name).with_extension(kind));
    std::fs::write(&sound, loom_audio::wav(&film.sound(mixer), mixer.rate()))?;
    let (mut gpu, mut props) = open(film)?;
    ffmpeg(film.export(&Export::default(), &sound, &out), |into| {
        for picture in film.pictures(&mut gpu, &mut props) {
            into.write_all(&picture?)?;
        }
        Ok(())
    })?;
    say(&out)
}

fn storyboard(film: &Film<Props>, folder: &Path) -> Done {
    std::fs::create_dir_all(folder)?;
    let (mut gpu, mut props) = open(film)?;
    for still in film.stills(&mut gpu, &mut props) {
        let still = still?;
        let out = folder.join(&still.id).with_extension("png");
        ffmpeg(film.image(&out), |into| Ok(into.write_all(&still.pixels)?))?;
    }
    let page = folder.join("index.html");
    std::fs::write(&page, film.page("Shapes"))?;
    say(&page)
}
