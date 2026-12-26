use crate::film::Film;
use std::ffi::OsString;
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

impl<W> Film<W> {
    /// The arguments for an `ffmpeg` that reads `pictures` on its standard input and the wave file `sound`, and writes the MP4 `out` over what is there.
    #[must_use]
    pub fn export(&self, how: &Export, sound: &Path, out: &Path) -> Vec<OsString> {
        let mut args = self.reads();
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
        let mut args = self.reads();
        args.extend(words("-frames:v 1 -update 1"));
        args.push(out.into());
        args
    }

    fn reads(&self) -> Vec<OsString> {
        let (width, height) = self.size();
        let rate = self.rate();
        words(&format!(
            "-hide_banner -loglevel error -y -f rawvideo -pixel_format rgb0 -video_size {width}x{height} -framerate {rate} -i pipe:0"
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
