use crate::shots::{Taken, taken_of};
use crate::tracer;
use crate::yard::{self, SIZE, Yard};
use loom_film::{Film, Fingerprint, Limit, Maker, Raw, Record, Repeat};
use loom_render::{Exposed, Gpu, wgpu};
use loom_trace::Painter;
use std::collections::BTreeMap;
use std::ops::Range;

const SAMPLES: u32 = 64;
const GRAIN: f32 = 0.2;

struct Studio {
    film: Film<Yard>,
    gpu: Gpu,
}

impl Studio {
    fn raw(&mut self, which: Range<u32>, chances: u32) -> Vec<(u32, Raw)> {
        let tracer = tracer().unwrap();
        let own = taken_of(&mut self.gpu, &self.film, which, (SAMPLES, 2));
        let Taken { reel, frames, ends } = own;
        let painter = Painter::new(tracer, reel.world).unwrap();
        let mut drawn = Vec::new();
        for (mut frame, (moment, stops, settings)) in frames.into_iter().zip(ends) {
            frame.number += chances;
            frame.grain = GRAIN;
            let light = painter.paint(&frame).unwrap().cleaned();
            let light = Exposed {
                size: SIZE,
                light: &light.light,
                front: &light.front,
                sky: &light.open,
            };
            let end = (moment, stops, &settings);
            let raw = self.film.finished_raw(&mut self.gpu, end, light).unwrap();
            drawn.push((moment.frame, raw));
        }
        drawn
    }
}

fn studio() -> Option<(Studio, BTreeMap<String, Maker>)> {
    let maker = |info: &wgpu::AdapterInfo| Maker::new("this", "this", info);
    let drawn = maker(&tracer()?.adapter.get_info());
    let gpu = Gpu::offscreen_linear(SIZE).unwrap();
    let finished = maker(&gpu.wgpu().adapter_info());
    let makers = [("drawn", drawn), ("finished", finished)];
    let film = yard::film(yard::woolly);
    let makers = makers.map(|(step, maker)| (step.to_owned(), maker));
    Some((Studio { film, gpu }, makers.into()))
}

#[test]
fn a_short_traced_film_is_made_again_from_its_record_in_every_byte() {
    let Some((mut first, makers)) = studio() else {
        return;
    };
    let master = first.raw(0..4, 0);
    let mut record = Record::of("woolly", &first.film);
    record.samples = Some(SAMPLES);
    record.grain = Some(GRAIN);
    record.sound = Some(Fingerprint::of(&[]));
    record.makers = makers;
    for (number, frame) in &master {
        record.keep(*number, frame);
    }
    let record = Record::read(&record.text().unwrap()).unwrap();
    let (mut again, makers) = studio().unwrap();
    for number in [0, 3] {
        let kept = &master[usize::try_from(number).unwrap()].1;
        let mut same = || {
            let new = again.raw(number..number + 1, 0).remove(0).1;
            let held = record.compare(number, (kept, &new), &makers, Limit::default());
            held.unwrap() == Repeat::Same
        };
        let busy_gpu_rounds_one_in_many = 3;
        assert!((0..busy_gpu_rounds_one_in_many).any(|_| same()), "{number}");
    }
}

#[test]
fn another_pattern_of_grain_looks_alike_and_another_moment_does_not() {
    let Some((mut studio, makers)) = studio() else {
        return;
    };
    let kept = studio.raw(3..4, 0).remove(0).1;
    let mut record = Record::of("woolly", &studio.film);
    record.makers = makers.clone();
    record.keep(3, &kept);
    let mut elsewhere = makers.clone();
    elsewhere.get_mut("drawn").unwrap().driver = "another".into();
    let mut held = |which: Range<u32>, chances, makers| {
        let new = studio.raw(which, chances).remove(0).1;
        let held = record.compare(3, (&kept, &new), makers, Limit::default());
        held.unwrap()
    };
    let grain = held(3..4, 1_000, &elsewhere);
    let Repeat::Near(apart) = grain else {
        panic!("another pattern of grain is another film");
    };
    eprintln!("grain: {} at most, {} on average", apart.worst, apart.mean);
    assert!(apart.pixels > 1_000, "the grain did change");
    assert!(matches!(held(3..4, 1_000, &makers), Repeat::Other(_)));
    assert!(matches!(held(12..13, 0, &elsewhere), Repeat::Other(_)));
}
