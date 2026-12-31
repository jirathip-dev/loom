use std::io::{self, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use loom_app::{App, Binds, Next, Pacer, Turn, WindowSpec, run};
use loom_audio::Output;
use loom_render::Gpu;

use super::cast::Cast;
use super::dress::{Finery, Seen, Wardrobe};
use super::feel::Voices;
use super::script::SECS;
use super::show::eye;
use super::stage::{Detail, Stage};
use super::work::{at_most, named};
use crate::machine::Failed;
use crate::number::real;

const SIZE: (u32, u32) = (1280, 720);
const CUSHION: f32 = 0.05;
const TELLS: Duration = Duration::from_secs(2);

struct Live {
    cast: Cast,
    stage: Option<Stage>,
    voices: Option<Voices>,
    wardrobe: Option<Wardrobe>,
    output: Output,
    pacer: Pacer,
    told: Instant,
    frames: u32,
    playing: Duration,
    left: Option<f32>,
}

impl Live {
    fn new(cast: Cast, secs: Option<f32>, gpu: &mut Gpu) -> Self {
        let output = Output::open(CUSHION);
        let stage = Stage::new(cast.clone(), Detail::LIVE);
        let dressed = stage.as_ref();
        let wardrobe = dressed.map(|own| Wardrobe::new(gpu, &cast, &own.forms, Finery::LIVE));
        Self {
            voices: Voices::new(&cast, Some(output.rate())),
            cast,
            stage,
            wardrobe,
            output,
            pacer: Pacer::new(Detail::LIVE.rate),
            told: Instant::now(),
            frames: 0,
            playing: Duration::ZERO,
            left: secs,
        }
    }

    fn step(&mut self) {
        let (Some(stage), Some(voices)) = (&mut self.stage, &mut self.voices) else {
            return;
        };
        let (told, wet) = stage.step();
        let heard = voices.heard(1.0 / real(Detail::LIVE.rate), &told, &wet);
        for own in heard.into_iter().filter(|_| stage.secs() >= 0.0) {
            voices.mixer.play(own);
        }
    }

    fn tell(&mut self) {
        let took = self.told.elapsed();
        if took < TELLS {
            return;
        }
        let each = |own: Duration| own.as_secs_f64() * 1000.0 / f64::from(self.frames.max(1));
        let [whole, playing] = [took, self.playing].map(each);
        drop(writeln!(
            io::stdout(),
            "a frame each {whole:.1} ms, {playing:.1} ms of it to play the scene and find its touches"
        ));
        (self.told, self.frames, self.playing) = (Instant::now(), 0, Duration::ZERO);
    }
}

impl App for Live {
    type Action = u8;

    fn frame(&mut self, turn: &Turn<'_, u8>, gpu: &mut Gpu) -> Next {
        let start = Instant::now();
        if self.stage.as_ref().is_none_or(|own| own.secs() > SECS) {
            self.stage = Stage::new(self.cast.clone(), Detail::LIVE);
        }
        while self.stage.as_ref().is_some_and(|own| own.secs() < 0.0) {
            self.step();
        }
        for _ in 0..self.pacer.add(turn.dt, 1) {
            self.step();
        }
        self.playing += start.elapsed();
        self.frames += 1;
        self.tell();
        if let Some(voices) = &mut self.voices {
            self.output.pump(&mut voices.mixer, turn.dt);
        }
        let (Some(stage), Some(wardrobe)) = (&self.stage, &mut self.wardrobe) else {
            return Next::Quit;
        };
        let (width, height) = turn.size;
        let secs = stage.secs().max(0.0);
        let seen = Seen {
            camera: eye(self.cast.tall, secs),
            aspect: real(width.max(1)) / real(height.max(1)),
            clock: secs,
        };
        let scene = wardrobe.scene(gpu, &stage.tick(), seen);
        if let Err(why) = gpu.render_ahead(&scene) {
            drop(writeln!(io::stderr(), "{why}"));
            return Next::Quit;
        }
        self.left = self.left.map(|own| own - turn.dt);
        if self.left.is_some_and(|own| own < 0.0) {
            return Next::Quit;
        }
        Next::Go
    }
}

pub(crate) fn live(words: &[String]) -> Result<(), Failed> {
    let [which, more @ ..] = words else {
        return Err(crate::HOW.into());
    };
    let show = named(which)?;
    at_most(more, 1)?;
    let secs = more.first().map(|own| own.parse::<f32>()).transpose()?;
    let window = WindowSpec {
        title: "loom: soft toys in the moss".into(),
        size: SIZE,
    };
    let cast = show.cast();
    let ended = run(window, Binds(Vec::new()), |gpu| Live::new(cast, secs, gpu));
    if ended == ExitCode::SUCCESS {
        return Ok(());
    }
    Err("the window did not open, or closed on an error".into())
}
