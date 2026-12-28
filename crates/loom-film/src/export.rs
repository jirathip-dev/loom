use crate::film::Film;
use std::ffi::OsString;
use std::ops::Range;
use std::path::Path;

/// How the video is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Export {
    /// x264's constant rate factor: 0 keeps everything, 51 the least.
    pub quality: u8,
    /// How loud the whole film is, in LUFS, -70 to -5.
    pub loudness: f32,
    /// The highest peak of its sound, in dB below full, -9 to 0.
    pub peak: f32,
}

impl Default for Export {
    fn default() -> Self {
        Self {
            quality: 18,
            loudness: -14.0,
            peak: -1.5,
        }
    }
}

const QUIET: &str = "-hide_banner -loglevel error -xerror";
const HZ: u32 = 48_000;
const COLOURS: &str = "scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p,setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709";
const TAGS: [&str; 8] = [
    "-colorspace",
    "bt709",
    "-color_primaries",
    "bt709",
    "-color_trc",
    "bt709",
    "-color_range",
    "tv",
];

fn words(line: &str) -> impl Iterator<Item = OsString> + '_ {
    line.split(' ').map(OsString::from)
}

fn frames(folder: &Path) -> OsString {
    let plain = folder.to_string_lossy();
    if plain.contains('%') {
        return format!("{}/frame-%06d.exr", plain.replace('%', "%%")).into();
    }
    folder.join("frame-%06d.exr").into()
}

impl<W> Film<W> {
    /// The arguments for an `ffmpeg` that reads the `Raw::bytes` of one frame after another on its standard input, the first of them frame `first`, and writes each into `folder` as an EXR image that has every bit of them, `frame-000010.exr`.
    #[must_use]
    pub fn master(&self, first: u32, folder: &Path) -> Vec<OsString> {
        let mut args = self.takes_in("gbrpf32le");
        args.extend(words(&format!(
            "-c:v exr -compression zip16 -format float -color_primaries bt709 -color_trc linear -f image2 -start_number {first}"
        )));
        args.push(frames(folder));
        args
    }

    /// The arguments for an `ffmpeg` that reads the frames `which` of the master in `folder` and writes the `Raw::bytes` of one after another on its standard output. It fails at the first image that is damaged, and does not give the next one in its place.
    #[must_use]
    pub fn from_master(&self, which: &Range<u32>, folder: &Path) -> Vec<OsString> {
        let (first, many) = (which.start, which.end.saturating_sub(which.start));
        let rate = self.rate();
        let mut args: Vec<_> = words(&format!(
            "{QUIET} -f image2 -framerate {rate} -start_number {first} -start_number_range 1 -i"
        ))
        .collect();
        args.push(frames(folder));
        args.extend(words(&format!(
            "-frames:v {many} -f rawvideo -pix_fmt gbrpf32le pipe:1"
        )));
        args
    }

    /// The arguments for an `ffmpeg` that reads `pictures`, or the `Raw::pixels` of a master's frames, on its standard input and the wave file `sound`, and writes the MP4 `out` over what is there.
    #[must_use]
    pub fn export(&self, how: &Export, sound: &Path, out: &Path) -> Vec<OsString> {
        let mut args = self.takes_in("rgb0");
        args.extend(["-i".into(), sound.into()]);
        args.extend(words("-map 0:v -map 1:a -vf"));
        args.push(COLOURS.into());
        args.extend(words("-c:v libx264 -preset medium -crf"));
        args.push(how.quality.min(51).to_string().into());
        args.extend(TAGS.map(OsString::from));
        args.push("-af".into());
        args.push(self.evened(how).into());
        args.extend(words("-c:a aac -b:a 192k -movflags +faststart"));
        args.push(out.into());
        args
    }

    /// The arguments for an `ffmpeg` that reads one picture on its standard input and writes it as the image `out`, over what is there.
    #[must_use]
    pub fn image(&self, out: &Path) -> Vec<OsString> {
        let mut args = self.takes_in("rgb0");
        args.extend(words("-frames:v 1 -update 1"));
        args.push(out.into());
        args
    }

    fn takes_in(&self, pixels: &str) -> Vec<OsString> {
        let (width, height) = self.size();
        let rate = self.rate();
        words(&format!(
            "{QUIET} -y -f rawvideo -pixel_format {pixels} -video_size {width}x{height} -framerate {rate} -i pipe:0"
        ))
        .collect()
    }

    fn evened(&self, how: &Export) -> String {
        let loudness = how.loudness.clamp(-70.0, -5.0);
        let peak = how.peak.clamp(-9.0, 0.0);
        let long = self.samples(HZ);
        format!(
            "loudnorm=I={loudness}:TP={peak}:LRA=11,aresample={HZ},apad=whole_len={long},atrim=end_sample={long}"
        )
    }
}
