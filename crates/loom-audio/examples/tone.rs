#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::thread::sleep;
use std::time::{Duration, Instant};

use loom_audio::{Envelope, Layer, Mixer, Output, Play, Recipe, Source, Wave};
use loom_streams::Seed;

fn main() -> io::Result<()> {
    let mut output = Output::open(0.04);
    let mut mixer = Mixer::new(output.rate(), 8, Seed(185));
    let mut out = io::stdout().lock();
    writeln!(out, "opened: {:?} at {} Hz", output.status(), output.rate())?;
    let layers = vec![Layer {
        level: 0.04,
        envelope: Envelope {
            delay: 0.0,
            attack: 0.05,
            hold: 0.35,
            decay: 0.1,
        },
        ..Layer::new(Source::tone(Wave::Sine, 440.0))
    }];
    let voice = mixer
        .add_recipe(&Recipe { layers })
        .and_then(|sound| mixer.play(Play::new(sound)));
    let start = Instant::now();
    let mut last = start;
    while start.elapsed() < Duration::from_millis(800) {
        let now = Instant::now();
        output.pump(&mut mixer, (now - last).as_secs_f32());
        last = now;
        sleep(Duration::from_millis(16));
    }
    let ended = voice.is_some_and(|voice| !mixer.playing(voice));
    let (status, missed) = (output.status(), output.missed());
    writeln!(
        out,
        "closing: {status:?}, tone mixed to its end: {ended}, {missed} frames missed"
    )
}
