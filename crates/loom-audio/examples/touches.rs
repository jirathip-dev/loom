#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Write};

use loom_audio::{
    Contact, Layer, Mixer, Recipe, Says, Source, Touch, Touches, Wave, materials, wav,
};
use loom_streams::Seed;

const RATE: u32 = 48_000;
const TICKS: u16 = 60;
const FRAMES_A_TICK: usize = 800;

type Scene = fn(&mut Mixer, &mut Touches) -> Option<Vec<(f32, Touch)>>;

fn blocks(mixer: &mut Mixer, touches: &mut Touches) -> Option<Vec<(f32, Touch)>> {
    let wood = touches.add(mixer, &materials::WOOD)?;
    let stone = touches.add(mixer, &materials::STONE)?;
    let mut all = Vec::new();
    for (n, kilos) in (0_u8..).zip([0.1, 0.4, 1.5, 6.0]) {
        let (mut at, mut speed) = (f32::from(n) * 0.7, 4.0);
        while speed > 0.4 {
            let place = [f32::from(n) * 2.0 - 3.0, 0.0, -2.0];
            let push = [speed, kilos * speed];
            all.push((at, Touch::knock([wood, stone], place, push)));
            speed *= 0.55;
            at += speed * 2.0 / 9.81;
        }
    }
    for n in 0..400_u16 {
        let share = f32::from(n) / 400.0;
        let place = [(share * 97.0).fract() * 2.0 - 1.0, 0.0, -2.0];
        let push = [1.0 + (share * 31.0).fract(), 0.002];
        all.push((3.4 + share * 1.2, Touch::knock([wood, stone], place, push)));
    }
    Some(all)
}

fn blanket(mixer: &mut Mixer, touches: &mut Touches) -> Option<Vec<(f32, Touch)>> {
    let wool = touches.add(mixer, &materials::WOOL)?;
    let leaf = touches.add(mixer, &materials::LEAF)?;
    let water = touches.add(mixer, &materials::WATER)?;
    let squeak = mixer.add_recipe(&Recipe {
        layers: vec![Layer::new(Source::Tone {
            wave: Wave::Triangle,
            hz: 700.0,
            to_hz: 1_300.0,
            glide: 0.15,
        })],
    })?;
    let mut all = Vec::new();
    for tick in 0..TICKS * 2 {
        let at = f32::from(tick) / f32::from(TICKS);
        let place = [at * 3.0 - 3.0, 0.0, -1.5];
        let push = [1.5 - (at - 1.0).abs(), 12.0];
        all.push((at, Touch::new(Contact::Brushed, [wool, leaf], place, push)));
    }
    let end = [3.0, 0.0, -1.5];
    let press = Touch::new(Contact::Pressed, [wool, leaf], end, [0.3, 80.0]);
    let part = Touch::new(Contact::LetGo, [wool, leaf], end, [0.8, 20.0]);
    let splash = Touch::knock([wool, water], end, [3.0, 4.0]);
    let says = Says::Instead(squeak);
    all.extend([(2.4, press), (3.0, part), (3.6, splash)]);
    all.push((4.4, Touch { says, ..splash }));
    Some(all)
}

fn heard(scene: Scene, secs: u16) -> Option<(Vec<f32>, usize, usize)> {
    let mut mixer = Mixer::new(RATE, 64, Seed(297));
    let mut touches = Touches::new(Seed(297));
    let all = scene(&mut mixer, &mut touches)?;
    let (mut samples, mut played) = (Vec::new(), 0);
    for tick in 0..secs * TICKS {
        let due = |at: f32| (at * f32::from(TICKS)).round() >= f32::from(tick);
        let past = |at: f32| (at * f32::from(TICKS)).round() > f32::from(tick);
        let now = all.iter().filter(|(at, _)| due(*at) && !past(*at));
        let now: Vec<_> = now.map(|(_, touch)| *touch).collect();
        for play in touches.heard(1.0 / f32::from(TICKS), &now) {
            played += usize::from(mixer.play(play).is_some());
        }
        let mut more = vec![0.0; FRAMES_A_TICK * 2];
        mixer.fill(&mut more);
        samples.append(&mut more);
    }
    Some((samples, all.len(), played))
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    fs::create_dir_all("target/touches")?;
    let scenes: [(&str, Scene, u16); 2] = [("blocks", blocks, 6), ("blanket", blanket, 6)];
    for (name, scene, secs) in scenes {
        let Some((samples, touched, played)) = heard(scene, secs) else {
            continue;
        };
        let path = format!("target/touches/{name}.wav");
        fs::write(&path, wav(&samples, RATE))?;
        writeln!(out, "{path}: {touched} touches, {played} sounds")?;
    }
    Ok(())
}
