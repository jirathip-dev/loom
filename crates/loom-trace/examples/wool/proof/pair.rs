use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::Command;

use loom_film::Fingerprint;

use crate::folder::name;
use crate::kept::Lights;
use crate::machine::{Failed, fed};

pub(crate) const GRAINY: &str = "-grain.png";
pub(crate) const CLEANED: &str = ".png";
const PRINTS: &str = ".pair";

pub(crate) fn noted(drawn: &Path, number: u32, light: &[u8]) -> Result<(), Failed> {
    let [grainy, cleaned] = [GRAINY, CLEANED].map(|end| read(drawn, number, end));
    let [of, grainy, cleaned] = [light, &grainy?, &cleaned?].map(Fingerprint::of);
    let text = format!("{of}\n{grainy}\n{cleaned}\n");
    Ok(fs::write(drawn.join(name(number, PRINTS)), text)?)
}

fn read(drawn: &Path, number: u32, end: &str) -> Result<Vec<u8>, Failed> {
    let file = drawn.join(name(number, end));
    Ok(fs::read(&file).map_err(|why| format!("{}: {why}", file.display()))?)
}

fn picture(drawn: &Path, number: u32, (end, print): (&str, &str)) -> Result<Vec<u8>, Failed> {
    let own = read(drawn, number, end)?;
    if Fingerprint::read(print) == Some(Fingerprint::of(&own)) {
        return Ok(own);
    }
    let file = drawn.join(name(number, end));
    Err(format!("{} is not the picture that was drawn", file.display()).into())
}

fn pair(drawn: &Path, number: u32, light: Fingerprint) -> Result<[Vec<u8>; 2], Failed> {
    let prints = String::from_utf8(read(drawn, number, PRINTS)?)?;
    let prints: Vec<&str> = prints.lines().collect();
    let [of, grainy, cleaned] = prints.as_slice() else {
        return Err(format!("{} is damaged", drawn.join(name(number, PRINTS)).display()).into());
    };
    if Fingerprint::read(of) != Some(light) {
        return Err(
            format!("the pictures of frame {number} are not of the light beside them").into(),
        );
    }
    Ok([
        picture(drawn, number, (GRAINY, grainy))?,
        picture(drawn, number, (CLEANED, cleaned))?,
    ])
}

pub(crate) fn whole(drawn: &Path, lights: &Lights) -> Result<(), Failed> {
    let mut all = lights.iter();
    all.try_for_each(|(number, light)| pair(drawn, *number, *light).map(drop))
}

fn args(rate: u32, out: &Path) -> Vec<OsString> {
    let own = format!(
        "-hide_banner -loglevel error -xerror -y -f image2pipe -framerate {} -c:v png -i pipe:0 -vf tile=2x1 -c:v libx264 -crf 12 -pix_fmt yuv420p",
        rate * 2
    );
    let mut args: Vec<OsString> = own.split(' ').map(OsString::from).collect();
    args.push(out.into());
    args
}

fn shown(film: &Path) -> Result<usize, Failed> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-xerror", "-i"])
        .arg(film)
        .args(["-map", "0:v", "-f", "framecrc", "pipe:1"])
        .output()?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{}: {why}", film.display()).into());
    }
    let lines = String::from_utf8(out.stdout)?;
    let frames = lines.lines().filter(|line| !line.starts_with('#'));
    Ok(frames.count())
}

pub(crate) fn beside(drawn: &Path, lights: &Lights, rate: u32, out: &Path) -> Result<(), Failed> {
    let made = fed(args(rate, out), |into| {
        for (number, light) in lights {
            for own in pair(drawn, *number, *light)? {
                into.write_all(&own)?;
            }
        }
        Ok(())
    });
    let many = made.and_then(|()| shown(out));
    let why = match many {
        Ok(many) if many == lights.len() => return Ok(()),
        Ok(many) => format!("{} has {many} frames of {}", out.display(), lights.len()).into(),
        Err(why) => why,
    };
    drop(fs::remove_file(out));
    Err(whole(drawn, lights).err().unwrap_or(why))
}

#[cfg(test)]
mod tests {
    use super::{CLEANED, GRAINY, PRINTS, beside, noted, shown, whole};
    use crate::folder::name;
    use crate::kept::Lights;
    use crate::machine::tool;
    use crate::picture::encoded;
    use loom_film::Fingerprint;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const SIZE: [u32; 2] = [32, 16];

    fn plain(file: &Path, light: u8) {
        encoded(file, SIZE, (0..SIZE[1]).map(|_| vec![light; 96])).unwrap();
    }

    fn drawn(name_of: &str) -> (PathBuf, Lights) {
        let folder = format!("loom-{name_of}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).unwrap();
        let mut lights = Lights::new();
        for (number, shade) in (30..36).zip([20_u8, 60, 100, 140, 180, 220]) {
            plain(&folder.join(name(number, GRAINY)), shade);
            plain(&folder.join(name(number, CLEANED)), shade + 20);
            noted(&folder, number, &[shade]).unwrap();
            lights.insert(number, Fingerprint::of(&[shade]));
        }
        (folder, lights)
    }

    fn halves(film: &Path) -> Vec<[u8; 2]> {
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(film)
            .args(["-f", "rawvideo", "-pix_fmt", "gray", "-"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let rows = out.stdout.chunks(64 * 16);
        rows.map(|own| [own[8 * 64 + 16], own[8 * 64 + 48]])
            .collect()
    }

    #[test]
    fn every_frame_stands_uncleaned_on_the_left_of_itself_cleaned() {
        let (folder, lights) = drawn("100%d of it");
        whole(&folder, &lights).unwrap();
        if tool().is_ok() {
            let film = folder.join("beside.mp4");
            beside(&folder, &lights, 24, &film).unwrap();
            assert_eq!(shown(&film).unwrap(), 6);
            let halves = halves(&film);
            assert_eq!(halves.len(), 6);
            for ([left, right], shade) in halves.iter().zip([20_u8, 60, 100, 140, 180, 220]) {
                assert!(left.abs_diff(shade) < 4, "{left} of {shade}");
                assert!(right.abs_diff(shade + 20) < 4, "{right} of {shade} + 20");
            }
        }
        fs::remove_dir_all(folder).unwrap();
    }

    type Harm = fn(&Path, &Path);

    #[test]
    fn a_picture_that_is_missing_cut_short_or_another_is_no_film() {
        let missing: Harm = |own, _| fs::remove_file(own).unwrap();
        let empty: Harm = |own, _| fs::write(own, []).unwrap();
        let cut: Harm = |own, _| {
            let whole = fs::read(own).unwrap();
            fs::write(own, &whole[..whole.len() / 2]).unwrap();
        };
        let last: Harm = |own, _| {
            let whole = fs::read(own).unwrap();
            fs::write(own, &whole[..whole.len() - 2]).unwrap();
        };
        let another: Harm = |own, next| fs::write(own, fs::read(next).unwrap()).unwrap();
        let (folder, lights) = drawn("harmed");
        let film = folder.join("beside.mp4");
        for end in [GRAINY, CLEANED, PRINTS] {
            for number in [30, 32, 35] {
                for harm in [missing, empty, cut, last, another] {
                    let own = folder.join(name(number, end));
                    let kept = fs::read(&own).unwrap();
                    let next = if number == 32 { 33 } else { 32 };
                    harm(&own, &folder.join(name(next, end)));
                    let why = whole(&folder, &lights).unwrap_err().to_string();
                    assert!(why.contains(&number.to_string()), "{why}");
                    let told = beside(&folder, &lights, 24, &film).unwrap_err();
                    assert_eq!(told.to_string(), why);
                    assert!(!film.exists(), "half a film is no film");
                    fs::write(&own, kept).unwrap();
                }
            }
        }
        whole(&folder, &lights).unwrap();
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn pictures_of_a_frame_drawn_again_do_not_stand_for_the_light_kept() {
        let (folder, lights) = drawn("again");
        noted(&folder, 33, b"another light").unwrap();
        let why = whole(&folder, &lights).unwrap_err().to_string();
        assert!(why.contains("frame 33 are not of the light"), "{why}");
        fs::remove_dir_all(folder).unwrap();
    }
}
