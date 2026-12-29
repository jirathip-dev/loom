use crate::raw::{linear, raw};
use crate::{SIZE, made};
use loom_film::{
    Difference, FFMPEG, Fingerprint, Limit, Maker, Needs, Raw, Record, RecordError, Repeat,
    video_tool,
};
use loom_render::wgpu::{AdapterInfo, Backend, DeviceType};
use std::path::Path;

const HOLDS: Limit = Limit {
    block: 4.0,
    mean: 1.0,
};

type Part = fn(&mut Maker) -> &mut String;

fn maker(machine: &str, driver: &str) -> Maker {
    Maker {
        machine: machine.into(),
        os: "Linux 6.18 x86_64".into(),
        gpu: "RTX 4090 through vulkan".into(),
        driver: driver.into(),
    }
}

fn record() -> Record {
    let mut record = Record::of("a film", &made(&[("one", 1.0)]));
    record.samples = Some(320);
    record.grain = Some(0.2);
    record.tool = Some(format!("ffmpeg version {FFMPEG} Copyright"));
    record.sound = Some(Fingerprint::of(b"sound"));
    record.seeds = [("mixer".into(), u64::MAX), ("dust".into(), 0)].into();
    let commits = [("loom", "a97b4c7 and changes in no commit"), ("scene", "1")];
    record.commits = commits.map(|(name, at)| (name.into(), at.into())).into();
    let makers = [("drawn", "one"), ("finished", "two")];
    let makers = makers.map(|(step, own)| (step.into(), maker(own, "NVIDIA 620")));
    record.makers = makers.into();
    record.prints = [(0, Fingerprint::of(b"0")), (7, Fingerprint::of(b"7"))].into();
    record
}

#[test]
fn a_record_comes_back_from_its_text() {
    let own = record();
    let text = own.text().unwrap();
    assert_eq!(Record::read(&text), Ok(own));
    assert!(text.starts_with("loom film record 1\nfilm a film\nsize 64x96\nrate 10\nframes 10\n"));
    assert!(text.contains("\nmaker drawn gpu RTX 4090 through vulkan\n"));
    let least = Record::of("b", &made(&[("one", 1.0)]));
    assert_eq!(Record::read(&least.text().unwrap()), Ok(least));
}

#[test]
fn a_text_that_is_no_record_is_refused_at_its_line() {
    let text = record().text().unwrap();
    let with = |from: &str, to: &str| {
        assert!(text.contains(from), "{from}");
        Record::read(&text.replacen(from, to, 1)).unwrap_err()
    };
    let line = |why| match why {
        RecordError::Line(line, _) => line,
        other => panic!("{other}"),
    };
    assert_eq!(line(Record::read("").unwrap_err()), 1);
    assert_eq!(line(with("record 1", "record 2")), 1);
    assert_eq!(line(with("size 64x96", "size 64")), 3);
    assert_eq!(line(with("rate 10", "rate ten")), 4);
    assert_eq!(line(with("rate 10", "rate 10\nrate 10")), 5);
    assert_eq!(line(with("frames 10", "frames 10\nshoes 2")), 6);
    assert_eq!(line(with("samples 320", "samples")), 6);
    for level in ["", " some", " -0.2", " NaN", " inf", " 1e39"] {
        assert_eq!(line(with("grain 0.2", &format!("grain{level}"))), 7);
    }
    for (from, to) in [
        ("seed dust 0", "seed dust -1"),
        ("seed dust 0", "seed mixer 0"),
        ("commit scene 1", "commit scene"),
        ("maker drawn os", "maker drawn gpu"),
        ("maker drawn os", "maker drawn hat 3\nmaker drawn os"),
        ("frame 7 ", "frame 0 "),
        ("frame 7 ", "frame 7 0"),
        ("seed dust 0", "seed du\u{2003}st 0"),
        ("seed dust 0", "seed dust 0 "),
        ("commit scene 1", "commit scene 1 "),
        ("commit scene 1", "commit scene 1\t1"),
    ] {
        assert!(line(with(from, to)) > 6, "{to}");
    }
    let lacks = |why| matches!(why, RecordError::Lacks(_));
    assert!(lacks(with("film a film\n", "")) && lacks(with("frames 10\n", "")));
    assert!(lacks(with("maker drawn os Linux 6.18 x86_64\n", "")));
    for size in ["0x96", "64x0", "63x96", "4294967294x4294967294"] {
        assert_eq!(line(with("size 64x96", &format!("size {size}"))), 3);
    }
    assert_eq!(line(with("rate 10", "rate 0")), 4);
    let none = RecordError::Line(5, "a film needs a shot".into());
    assert_eq!(with("frames 10", "frames 0"), none);
    assert_eq!(line(with("frames 10", "frames 4294967295")), 5);
    assert_eq!(with("frame 7 ", "frame 10 "), RecordError::NoFrame(10));
}

#[test]
fn what_no_line_can_hold_is_not_written() {
    let unwritable = |change: fn(&mut Record)| {
        let mut own = record();
        change(&mut own);
        matches!(own.text(), Err(RecordError::Unwritable(_)))
    };
    assert!(!unwritable(|_| ()));
    assert!(unwritable(|own| own.film = "two\nlines".into()));
    assert!(unwritable(|own| own.film = " a film".into()));
    assert!(unwritable(|own| own.film = String::new()));
    assert!(unwritable(|own| own.grain = Some(f32::NAN)));
    assert!(unwritable(|own| own.grain = Some(-0.2)));
    assert!(unwritable(|own| own.seeds = [("a b".into(), 1)].into()));
    assert!(unwritable(|own| drop(
        own.commits.insert(String::new(), "1".into())
    )));
}

fn mixed(change: impl FnOnce(&mut Record)) -> Option<String> {
    let mut part = record();
    change(&mut part);
    match record().join(part) {
        Err(RecordError::Mixed(what, _)) => Some(what),
        Err(other) => panic!("{other}"),
        Ok(_) => None,
    }
}

#[test]
fn frames_of_several_machines_join_if_their_gpu_and_driver_are_the_same() {
    let mut part = record();
    part.prints = [(3, Fingerprint::of(b"3")), (7, Fingerprint::of(b"7"))].into();
    part.makers
        .insert("drawn".into(), maker("three", "NVIDIA 620"));
    let all = record().join(part.clone()).unwrap().join(part).unwrap();
    assert!(all.prints.keys().eq(&[0, 3, 7]));
    assert_eq!(all.makers["drawn"].machine, "one, three");
    assert_eq!(all.makers["finished"].machine, "two");
    let other = |change: fn(&mut Maker)| mixed(|own| change(own.makers.get_mut("drawn").unwrap()));
    assert_eq!(other(|own| own.gpu = "RTX 5090".into()).unwrap(), "GPU");
    assert_eq!(
        other(|own| own.driver = "NVIDIA 621".into()).unwrap(),
        "driver"
    );
    assert_eq!(other(|own| own.os = "Linux 6.19".into()).unwrap(), "OS");
    assert_eq!(mixed(|_| ()), None);
}

#[test]
fn parts_of_two_films_do_not_join() {
    assert!(mixed(|own| own.film = "b".into()).is_some());
    assert!(mixed(|own| own.size = (2, 2)).is_some());
    assert!(mixed(|own| own.rate = 24).is_some());
    assert!(mixed(|own| own.frames = 11).is_some());
    assert!(mixed(|own| own.samples = None).is_some());
    assert_eq!(mixed(|own| own.grain = Some(0.1)).unwrap(), "grain level");
    assert_eq!(mixed(|own| own.grain = None).unwrap(), "grain level");
    assert!(mixed(|own| own.seeds.clear()).is_some());
    assert!(mixed(|own| own.commits.clear()).is_some());
    assert!(mixed(|own| own.tool = None).is_some());
    assert!(mixed(|own| own.sound = None).is_some());
    assert!(mixed(|own| drop(own.makers.remove("finished"))).is_some());
    let mut part = record();
    part.prints.insert(7, Fingerprint::of(b"8"));
    assert_eq!(record().join(part), Err(RecordError::OtherFrame(7)));
}

#[test]
fn a_record_fits_the_film_it_is_of_and_no_other() {
    let film = made(&[("one", 1.0)]);
    let other = |name: &str, change: fn(&mut Record)| {
        let mut own = record();
        change(&mut own);
        match own.fits(name, &film) {
            Err(RecordError::Mixed(what, _)) => what,
            held => panic!("{held:?}"),
        }
    };
    assert_eq!(record().fits("a film", &film), Ok(()));
    assert_eq!(other("b", |_| ()), "film");
    assert_eq!(other("a film", |own| own.size = (96, 64)), "size");
    assert_eq!(other("a film", |own| own.rate = 11), "rate");
    assert_eq!(other("a film", |own| own.frames = 9), "number of frames");
}

#[test]
fn a_record_that_does_not_say_who_did_a_step_is_refused() {
    let both = ["drawn", "finished"];
    assert_eq!(record().made_in(&both), Ok(()));
    let mixed = |held| matches!(held, Err(RecordError::Mixed(what, _)) if what == "steps");
    assert!(mixed(record().made_in(&["drawn"])));
    let mut own = record();
    let kept = grey(|_| 0.0);
    own.keep(4, &kept);
    let whole = own.makers.clone();
    let again = grey(|_| 0.001);
    let compared = |own: &Record, makers| own.compare(4, (&kept, &again), makers, Limit::default());
    own.makers.remove("drawn");
    let lacks = RecordError::Lacks("maker for the step drawn".into());
    assert_eq!(own.made_in(&both), Err(lacks.clone()));
    assert_eq!(compared(&own, &whole), Err(lacks));
    assert!(mixed(
        record()
            .compare(4, (&kept, &again), &own.makers, HOLDS)
            .map(drop)
    ));
    own.makers.clear();
    let none = Err(RecordError::Lacks("maker".into()));
    assert_eq!(
        compared(&own, &[].into()),
        none.clone().map(|()| Repeat::Same)
    );
    assert_eq!(own.clone().join(own).map(drop), none);
}

#[test]
fn a_maker_with_a_blank_or_padded_part_is_refused_wherever_it_comes_from() {
    let text = record().text().unwrap();
    let (kept, again) = (grey(|_| 0.0), grey(|n| if n == 70 { 1e-7 } else { 0.0 }));
    let mut good = record();
    good.keep(4, &kept);
    let compared =
        |own: &Record, by: &Record| own.compare(4, (&kept, &again), &by.makers, Limit::default());
    assert!(matches!(compared(&good, &good), Ok(Repeat::Other(_))));
    let parts: [(&str, Part); 4] = [
        ("machine", |own| &mut own.machine),
        ("os", |own| &mut own.os),
        ("gpu", |own| &mut own.gpu),
        ("driver", |own| &mut own.driver),
    ];
    for (name, part) in parts {
        let own = part(&mut maker("one", "NVIDIA 620")).clone();
        let line = format!("maker drawn {name} {own}\n");
        assert!(text.contains(&line), "{line}");
        for value in [
            "",
            " ",
            "\t ",
            "?",
            "? ?",
            "0.0.0.0",
            "NVIDIA ?",
            " RTX",
            "RTX ",
            "RTX  4090",
            "RTX\t4090",
        ] {
            let read = Record::read(&text.replace(&line, &format!("maker drawn {name} {value}\n")));
            assert!(
                matches!(read, Err(RecordError::Line(..))),
                "{name} {value:?}"
            );
            let mut bad = good.clone();
            *part(bad.makers.get_mut("drawn").unwrap()) = value.into();
            let untold = value.contains(['?', '0']) && !value.contains("RTX");
            let why = if value.trim().is_empty() || untold {
                RecordError::Lacks(format!("{name} for the step drawn"))
            } else {
                RecordError::Unwritable(value.into())
            };
            assert_eq!(bad.made_in(&["drawn", "finished"]), Err(why.clone()));
            assert_eq!(bad.text(), Err(why.clone()));
            assert_eq!(compared(&bad, &good), Err(why.clone()));
            assert_eq!(compared(&good, &bad), Err(why.clone()));
            assert_eq!(bad.join(good.clone()), Err(why));
        }
    }
    for (line, blank) in [
        ("commit scene 1\n", "commit scene  \n"),
        ("film a film\n", "film  a film\n"),
    ] {
        assert!(matches!(
            Record::read(&text.replace(line, blank)),
            Err(RecordError::Line(..))
        ));
    }
}

#[test]
fn a_finished_film_says_all_that_it_takes_to_make_it_again() {
    let needs = Needs {
        steps: &["drawn", "finished"],
        commits: &["loom", "scene"],
        seeds: &["mixer"],
        samples: true,
        sound: true,
    };
    assert_eq!(record().finished(&needs), Ok(()));
    let lacks = |change: fn(&mut Record)| {
        let mut own = record();
        change(&mut own);
        match own.finished(&needs) {
            Err(RecordError::Lacks(what)) => what,
            held => panic!("{held:?}"),
        }
    };
    assert_eq!(lacks(|own| own.tool = None), "tool");
    assert_eq!(lacks(|own| own.samples = None), "sample limit");
    assert_eq!(lacks(|own| own.samples = Some(0)), "sample limit");
    assert_eq!(lacks(|own| own.grain = None), "grain level");
    assert_eq!(lacks(|own| own.grain = Some(f32::NAN)), "grain level");
    assert_eq!(lacks(|own| own.sound = None), "sound");
    assert_eq!(lacks(|own| own.seeds.clear()), "seed for mixer");
    assert_eq!(lacks(|own| own.commits.clear()), "commit of loom");
    let blank = |own: &mut Record| drop(own.commits.insert("scene".into(), " ".into()));
    assert_eq!(lacks(blank), "commit of scene");
    assert_eq!(lacks(|own| own.makers.clear()), "maker for the step drawn");
    let mut own = record();
    own.tool = Some("ffmpeg version 8.0 Copyright".into());
    assert!(matches!(own.finished(&needs), Err(RecordError::Tool(_))));
    own = record();
    (own.samples, own.grain, own.sound) = (None, None, None);
    let fewer = Needs {
        samples: false,
        sound: false,
        ..needs
    };
    assert_eq!(own.finished(&fewer), Ok(()));
}

#[test]
fn a_maker_is_named_by_what_the_machine_and_its_gpu_say() {
    let mut gpu = AdapterInfo::new(DeviceType::IntegratedGpu, Backend::Metal);
    gpu.name = "Apple M6".into();
    let said = "ProductName:\t\tmacOS\nProductVersion:\t\t27.2\nBuildVersion:\t\t26B123\n";
    let mac = Maker::new("Mac18,5\n", said, &gpu);
    assert_eq!([&mac.machine, &mac.os], ["Mac18,5", "macOS 27.2 26B123"]);
    assert_eq!(Maker::new("R760, rev 2", said, &gpu).machine, "R760 rev 2");
    assert_eq!(mac.gpu, "Apple M6 through metal");
    assert_eq!(mac.driver, mac.os, "Metal comes with the OS");
}

#[test]
fn a_driver_that_does_not_tell_what_it_is_makes_no_film() {
    let made = |backend, [name, driver, more]: [&str; 3]| {
        let gpu = AdapterInfo {
            name: name.into(),
            driver: driver.into(),
            driver_info: more.into(),
            ..AdapterInfo::new(DeviceType::DiscreteGpu, backend)
        };
        Maker::new("R760", "Linux 6.18 x86_64", &gpu)
    };
    let held = |maker: &Maker| {
        let mut own = record();
        own.makers = [("drawn".to_owned(), maker.clone())].into();
        assert_eq!(own.text().is_ok(), maker.repeats(&maker.clone()));
        assert_eq!(own.clone().join(own.clone()).is_ok(), own.text().is_ok());
        own.made_in(&["drawn"])
    };
    for (backend, driver, more, wanted) in [
        (Backend::Metal, "", "", "Linux 6.18 x86_64"),
        (Backend::Metal, "Metal", "4.1", "Metal 4.1"),
        (Backend::Vulkan, "NVIDIA", "620.85.02", "NVIDIA 620.85.02"),
        (Backend::Dx12, "32.0.16.2085", "", "32.0.16.2085"),
        (Backend::Gl, "", "4.6 Mesa 26.1", "4.6 Mesa 26.1"),
    ] {
        let maker = made(backend, ["RTX 4090", driver, more]);
        assert_eq!(maker.driver, wanted);
        assert_eq!(held(&maker), Ok(()), "{maker:?}");
    }
    let lacks = |part: &str| Err(RecordError::Lacks(format!("{part} for the step drawn")));
    for (backend, driver, more) in [
        (Backend::Vulkan, "", ""),
        (Backend::Vulkan, "?", "?"),
        (Backend::Vulkan, "NVIDIA", "?"),
        (Backend::Vulkan, "NVIDIA", ""),
        (Backend::Vulkan, "?", "620.85.02"),
        (Backend::Vulkan, " ", "620.85.02"),
        (Backend::Dx12, "0.0.0.0", ""),
        (Backend::Dx12, "", ""),
        (Backend::Gl, "", ""),
        (Backend::Gl, "", "?"),
        (Backend::Noop, "wgpu", ""),
        (Backend::BrowserWebGpu, "", ""),
    ] {
        let maker = made(backend, ["RTX 4090", driver, more]);
        assert_eq!(maker.driver, "", "{backend} {driver:?} {more:?}");
        assert_eq!(held(&maker), lacks("driver"));
    }
    for name in ["", "?"] {
        let maker = made(Backend::Vulkan, [name, "NVIDIA", "620.85.02"]);
        assert_eq!(held(&maker), lacks("gpu"));
    }
}

#[test]
fn a_film_is_made_with_one_version_of_ffmpeg() {
    let own = format!("ffmpeg version {FFMPEG} Copyright (c) 2000\nbuilt with clang\n");
    let first = format!("ffmpeg version {FFMPEG} Copyright (c) 2000");
    assert_eq!(video_tool(&own), Ok(first));
    for other in [
        "",
        "ffmpeg",
        "ffmpeg version 9.1.1 Copyright",
        "ffmpeg version 8.0",
    ] {
        let refused = video_tool(other);
        assert!(matches!(refused, Err(RecordError::Tool(_))), "{other}");
    }
}

#[test]
fn a_master_is_written_and_read_frame_by_frame_in_every_bit() {
    let film = made(&[("one", 1.0)]);
    let line = |args: Vec<std::ffi::OsString>| {
        let words = args.into_iter().map(|word| word.into_string().unwrap());
        words.collect::<Vec<_>>().join(" ")
    };
    let own = line(film.master(7, Path::new("a b")));
    assert!(own.contains("-f rawvideo -pixel_format gbrpf32le -video_size 64x96 "));
    assert!(own.contains("-c:v exr -compression zip16 -format float "));
    assert!(own.ends_with("-f image2 -start_number 7 a b/frame-%06d.exr"));
    let own = line(film.from_master(&(7..9), Path::new("50%")));
    assert!(own.contains(" -xerror "), "a damaged image is the end");
    assert!(own.contains("-start_number 7 -start_number_range 1 -i 50%%/frame-%06d.exr "));
    assert!(own.ends_with("-frames:v 2 -f rawvideo -pix_fmt gbrpf32le pipe:1"));
}

fn grey(change: impl Fn(usize) -> f32) -> Raw {
    let light = (0..64 * 96).map(|n| [0.2, 0.2 + change(n), 0.2]);
    Raw::new(SIZE, light.collect()).unwrap()
}

fn apart(repeat: Repeat) -> (bool, Difference) {
    match repeat {
        Repeat::Same => panic!("the frames are not the same"),
        Repeat::Near(apart) => (true, apart),
        Repeat::Other(apart) => (false, apart),
    }
}

#[test]
fn the_same_gpu_owes_every_byte_and_another_one_the_same_look() {
    let kept = grey(|_| 0.0);
    let mut own = record();
    own.keep(4, &kept);
    let same = own.makers.clone();
    let mut other = same.clone();
    other.insert("drawn".into(), maker("one", "NVIDIA 621"));
    let mut elsewhere = same.clone();
    elsewhere.insert("drawn".into(), maker("nine", "NVIDIA 620"));
    let held = |again: &Raw, makers| own.compare(4, (&kept, again), makers, HOLDS).unwrap();
    for makers in [&same, &other] {
        assert_eq!(held(&kept.clone(), makers), Repeat::Same);
    }
    let bit = grey(|n| if n == 70 { 1e-7 } else { 0.0 });
    let (near, by) = apart(held(&bit, &same));
    assert!(!near && by.pixels == 1 && by.worst < 0.01);
    assert!(
        !apart(held(&bit, &elsewhere)).0,
        "a machine's name is not it"
    );
    assert!(apart(held(&bit, &other)).0);
    let grain = grey(|n| if n % 2 == 0 { 0.03 } else { -0.03 });
    assert!(apart(held(&grain, &other)).0, "grain is in the mean");
    let moved = |n: usize| n / 64 / 8 == 2 && n % 64 / 8 == 3;
    let (near, by) = apart(held(&grey(|n| if moved(n) { 0.1 } else { 0.0 }), &other));
    assert!(!near && by.at == (24, 16) && by.pixels == 64 && by.mean < 1.0);
    let pixel = |x: usize, y: usize| &by.picture[(y * 64 + x) * 4..][..4];
    assert!(pixel(24, 16)[0] >= 96 && pixel(24, 16)[1] > 150);
    assert_eq!(pixel(23, 16), [0, 0, 0, 255]);
    let (near, by) = apart(held(&grey(|_| 0.01), &other));
    assert!(
        !near && by.worst < HOLDS.block,
        "a little everywhere is seen"
    );
}

#[test]
fn a_block_is_past_the_limit_only_above_it_and_the_first_of_the_worst_is_named() {
    let kept = grey(|_| 0.0);
    let off = |n: usize| [16, 40].contains(&(n % 64 / 8 * 8)) && n / 64 / 8 == 5;
    let again = grey(|n| if off(n) { 0.01 } else { 0.0 });
    let red = |block| {
        let limit = Limit { block, mean: 1.0 };
        let apart = kept.apart(&again, limit).unwrap();
        assert_eq!(apart.at, (16, 40));
        (apart.worst, apart.picture[(40 * 64 + 16) * 4])
    };
    let (worst, _) = red(0.0);
    assert!(worst > 1.0);
    assert_eq!(red(worst.next_down()).1, 96);
    assert_eq!(red(worst).1, 0);
    let same = kept.apart(&kept, HOLDS).unwrap();
    assert_eq!((same.worst, same.at), (0.0, (0, 0)));
}

#[test]
fn a_pixel_that_is_no_number_is_the_black_that_a_video_shows() {
    let frame = |light: f32| Raw::new((8, 8), vec![[light; 3]; 64]).unwrap();
    let far = |one: f32, other: f32| {
        let apart = frame(one).apart(&frame(other), Limit::default()).unwrap();
        (apart.worst, apart.mean, apart.picture[0])
    };
    assert_eq!(frame(f32::NAN).pixels(), frame(0.0).pixels());
    assert_eq!(far(1.0, f32::NAN), far(1.0, 0.0));
    assert_eq!(far(f32::NAN, 1.0), far(1.0, 0.0));
    assert!(far(1.0, f32::NAN).0 > 254.0);
    assert_eq!(far(0.0, f32::NAN), (0.0, 0.0, 0));
    assert_eq!(far(f32::INFINITY, 1.0).0, 0.0);
    assert_eq!(far(f32::NEG_INFINITY, 0.0).0, 0.0);
}

#[test]
fn a_frame_is_held_to_the_records_own() {
    let kept = grey(|_| 0.0);
    let mut own = record();
    own.keep(4, &kept);
    let makers = own.makers.clone();
    let held = |n, kept: &Raw, again: &Raw| own.compare(n, (kept, again), &makers, HOLDS);
    let bad = grey(|n| if n == 0 { 1.0 } else { 0.0 });
    assert_eq!(held(4, &bad, &kept), Err(RecordError::OtherFrame(4)));
    assert_eq!(held(5, &kept, &kept), Err(RecordError::NoFrame(5)));
    let small = Raw::new((2, 2), vec![[0.0; 3]; 4]).unwrap();
    assert!(matches!(
        held(4, &kept, &small),
        Err(RecordError::Mixed(..))
    ));
}

#[test]
fn a_short_film_is_made_again_from_its_record_in_every_byte() {
    let (Some(mut first), Some(mut again)) = (linear(), linear()) else {
        return;
    };
    let film = crate::picture::shapes();
    let own = |gpu: &loom_render::Gpu| {
        let maker = Maker::new("this", "this", &gpu.wgpu().adapter_info());
        [("drawn".to_owned(), maker)].into()
    };
    let mut record = Record::of("shapes", &film);
    record.makers = own(&first);
    let master = raw(&mut first, 0..u32::MAX);
    for (number, frame) in &master {
        record.keep(*number, frame);
    }
    let record = Record::read(&record.text().unwrap()).unwrap();
    let makers = own(&again);
    assert!(record.repeats_on(&makers));
    let last = film.frames() - 1;
    for number in [0, 4, last / 2, last] {
        let kept = &master[usize::try_from(number).unwrap()].1;
        let mut same = || {
            let new = raw(&mut again, number..number + 1).remove(0).1;
            let held = record.compare(number, (kept, &new), &makers, Limit::default());
            held.unwrap() == Repeat::Same
        };
        let busy_gpu_rounds_one_in_many = 3;
        assert!((0..busy_gpu_rounds_one_in_many).any(|_| same()), "{number}");
    }
}
