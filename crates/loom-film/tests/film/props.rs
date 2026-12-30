use crate::{RATE, SIZE, made, shot};
use loom_film::{
    Export, Film, Fingerprint, Limit, Maker, Raw, Record, RecordError, Repeat, video_tool,
};
use loom_render::wgpu::{AdapterInfo, Backend, DeviceType};
use proptest::collection::{btree_map, vec};
use proptest::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn word() -> impl Strategy<Value = String> {
    prop_oneof![
        6 => "[a-zA-Z0-9.,%&<>\"_-]{1,8}",
        1 => any::<String>(),
        1 => prop_oneof![Just("?".to_owned()), Just("0.0.0.0".to_owned()), Just(String::new())],
    ]
}

fn words() -> impl Strategy<Value = String> {
    vec(word(), 0..4).prop_map(|words| words.join(" "))
}

fn maker() -> impl Strategy<Value = Maker> {
    [words(), words(), words(), words()].prop_map(|[machine, os, gpu, driver]| Maker {
        machine,
        os,
        gpu,
        driver,
    })
}

fn told() -> impl Strategy<Value = Maker> {
    let plain = || "[a-zA-Z0-9.]{1,6}( [a-zA-Z0-9.]{1,6}){0,2}";
    (plain(), plain(), plain(), plain())
        .prop_map(|(machine, os, gpu, driver)| Maker {
            machine,
            os,
            gpu,
            driver,
        })
        .prop_filter("an untold version", |one| {
            one.repeats(one) && one.machine != "0.0.0.0"
        })
}

fn print() -> impl Strategy<Value = Fingerprint> {
    any::<u64>().prop_map(|own| Fingerprint::of(&own.to_le_bytes()))
}

fn record(maker: impl Strategy<Value = Maker>) -> impl Strategy<Value = Record> {
    let told = (
        words(),
        proptest::option::of(any::<u32>()),
        0.0..9.0_f32,
        any::<bool>(),
    );
    let named = (
        btree_map(word(), any::<u64>(), 0..3),
        btree_map(word(), words(), 0..3),
        btree_map(word(), maker, 0..3),
    );
    let kept = btree_map(0..10_u32, print(), 0..6);
    let more = (proptest::option::of(words()), proptest::option::of(print()));
    (told, named, kept, more).prop_map(|(told, named, prints, (tool, sound))| Record {
        film: told.0,
        samples: told.1,
        grain: told.3.then_some(told.2),
        seeds: named.0,
        commits: named.1,
        makers: named.2,
        tool,
        sound,
        prints,
        ..Record::of("", &made(&[("one", 1.0)]))
    })
}

fn light() -> impl Strategy<Value = Vec<[f32; 3]>> {
    let one = || prop_oneof![8 => 0.0..=1.0_f32, 1 => proptest::num::f32::ANY];
    vec([one(), one(), one()], 18 * 10)
}

fn filled(folder: &str, frame: u32) -> String {
    let mut out = String::new();
    let mut rest = folder;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        if let Some(after) = after.strip_prefix('%') {
            out.push('%');
            rest = after;
        } else {
            rest = after.strip_prefix("06d").unwrap();
            out.extend([format!("{frame:06}")]);
        }
    }
    out + rest
}

proptest! {
    #[test]
    fn prop_a_record_that_can_be_written_is_read_back_as_it_was(own in record(maker())) {
        if let Ok(text) = own.text() {
            prop_assert_eq!(Record::read(&text), Ok(own));
        }
    }

    #[test]
    fn prop_a_text_is_no_record_or_the_one_that_is_written_the_same(
        own in record(told()),
        (line, change) in (any::<prop::sample::Index>(), 0..4_u8),
        other in words(),
    ) {
        if let Ok(text) = own.text() {
            let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
            let at = line.index(lines.len());
            match change {
                0 => drop(lines.remove(at)),
                1 => lines.insert(at, other),
                2 => lines[at] = other,
                _ => lines[at].push_str(&other),
            }
            if let Ok(read) = Record::read(&lines.join("\n")) {
                let again = read.text().map(|text| Record::read(&text));
                prop_assert_eq!(again, Ok(Ok(read)));
            }
        }
    }

    #[test]
    fn prop_the_parts_of_a_film_join_to_the_same_frames_in_any_order(
        maker in told(),
        machines in ["[a-z]{1,5}", "[a-z]{1,5}"],
        prints in [btree_map(0..10_u32, print(), 0..5), btree_map(0..10_u32, print(), 0..5)],
    ) {
        let parts = [0, 1].map(|n| {
            let own = Maker { machine: machines[n].clone(), ..maker.clone() };
            let mut part = Record::of("film", &made(&[("one", 1.0)]));
            part.makers = [("drawn".to_owned(), own)].into();
            part.prints = prints[n].clone();
            part
        });
        let [one, other] = parts.clone();
        let joined = one.clone().join(other.clone());
        let turned = other.join(one);
        let clash = prints[0].iter().any(|(at, own)| prints[1].get(at).is_some_and(|it| it != own));
        prop_assert_eq!(joined.is_err(), clash);
        prop_assert_eq!(turned.is_err(), clash);
        if let (Ok(joined), Ok(turned)) = (joined, turned) {
            let all: BTreeMap<_, _> = prints.iter().flatten().map(|(at, own)| (*at, *own)).collect();
            prop_assert_eq!(&joined.prints, &all);
            prop_assert_eq!(&turned.prints, &all);
            prop_assert!(joined.repeats_on(&turned.makers));
        }
    }

    #[test]
    fn prop_a_maker_is_named_in_plain_words_or_left_blank(
        said in [words(), words(), words(), words(), words()],
        backend in prop::sample::select(vec![Backend::Metal, Backend::Vulkan, Backend::Dx12, Backend::Gl, Backend::Noop]),
    ) {
        let [machine, os, name, driver, driver_info] = said;
        let gpu = AdapterInfo { name, driver, driver_info, ..AdapterInfo::new(DeviceType::DiscreteGpu, backend) };
        let maker = Maker::new(&machine, &os, &gpu);
        for part in [&maker.machine, &maker.os, &maker.gpu, &maker.driver] {
            let one_space = part.split_whitespace().collect::<Vec<_>>().join(" ");
            prop_assert_eq!(&one_space, part);
        }
        let mut own = Record::of("film", &made(&[("one", 1.0)]));
        own.makers = [("drawn".to_owned(), maker.clone())].into();
        let named = own.made_in(&["drawn"]).is_ok();
        prop_assert_eq!(own.text().is_ok(), named);
        prop_assert!(!named || maker.repeats(&maker));
    }

    #[test]
    fn prop_a_fingerprint_is_read_from_its_digits_and_changes_with_any_bit(
        mut bytes in vec(any::<u8>(), 1..200),
        (at, bit) in (any::<prop::sample::Index>(), 0..8_u8),
    ) {
        let own = Fingerprint::of(&bytes);
        prop_assert_eq!(Fingerprint::read(&own.to_string()), Some(own));
        let at = at.index(bytes.len());
        bytes[at] ^= 1 << bit;
        prop_assert_ne!(Fingerprint::of(&bytes), own);
        bytes[at] ^= 1 << bit;
        prop_assert_eq!(Fingerprint::of(&bytes), own);
        bytes.push(0);
        prop_assert_ne!(Fingerprint::of(&bytes), own);
    }

    #[test]
    fn prop_two_frames_are_as_far_apart_from_either_side((one, other) in (light(), light()), limit in 0.0..200.0_f32) {
        let [one, other] = [one, other].map(|light| Raw::new((18, 10), light).unwrap());
        let limit = Limit { block: limit, mean: limit };
        let [there, back] = [one.apart(&other, limit), other.apart(&one, limit)].map(Option::unwrap);
        prop_assert_eq!(&there, &back);
        prop_assert!((0.0..=255.01).contains(&there.worst) && there.mean <= there.worst);
        prop_assert!(there.at.0 < 18 && there.at.1 < 10 && there.at.0 % 8 == 0 && there.at.1 % 8 == 0);
        prop_assert_eq!(there.picture.len(), 18 * 10 * 4);
        let same = one.apart(&one, limit).unwrap();
        prop_assert_eq!((same.pixels, same.worst, same.mean), (0, 0.0, 0.0));
        prop_assert!(same.picture.as_chunks::<4>().0.iter().all(|pixel| pixel == &[0, 0, 0, 255]));
        let bits = |raw: &Raw| raw.light().iter().map(|own| own.map(f32::to_bits)).collect::<Vec<_>>();
        let differ = bits(&one).iter().zip(bits(&other)).filter(|(a, b)| *a != b).count();
        prop_assert_eq!(there.pixels, u64::try_from(differ).unwrap());
    }

    #[test]
    fn prop_a_frame_drawn_again_is_the_same_only_with_every_bit(
        light in light(),
        (at, flip) in (any::<prop::sample::Index>(), any::<bool>()),
        (maker, driver) in (told(), "[a-z]{1,4}"),
    ) {
        let kept = Raw::new((18, 10), light.clone()).unwrap();
        let mut light = light;
        let one = &mut light[at.index(180)][1];
        let flip = flip && one.is_finite();
        *one = f32::from_bits(one.to_bits() ^ u32::from(flip));
        let again = Raw::new((18, 10), light).unwrap();
        let mut own = Record::of("film", &made(&[("one", 1.0)]));
        own.size = (18, 10);
        own.makers = [("drawn".to_owned(), maker.clone())].into();
        own.keep(3, &kept);
        let other = Maker { driver: format!("{} {driver}", maker.driver), ..maker };
        for by in [own.makers.clone(), [("drawn".to_owned(), other)].into()] {
            let found = own.compare(3, (&kept, &again), &by, Limit::default()).unwrap();
            let is_right = match found {
                Repeat::Same => !flip,
                Repeat::Near(_) => flip && !own.repeats_on(&by),
                Repeat::Other(_) => flip && own.repeats_on(&by),
            };
            prop_assert!(is_right);
        }
        let none = own.compare(4, (&kept, &again), &own.makers, Limit::default());
        prop_assert_eq!(none, Err(RecordError::NoFrame(4)));
    }

    #[test]
    fn prop_no_word_of_a_shot_becomes_a_tag_of_the_page([name, picture, sound] in [words(), words(), words()]) {
        let page = |[name, picture, sound]: [&str; 3]| {
            let mut one = shot("one", 1.0);
            (one.picture, one.sound) = (picture.into(), sound.into());
            Film::new(SIZE, RATE, vec![one]).unwrap().page(name)
        };
        let own = page([&name, &picture, &sound]);
        let shape = |text: &str| if text.is_empty() { "" } else { "a" };
        let plain = page([&name, &picture, &sound].map(|text| shape(text)));
        for mark in ['<', '>', '"'] {
            prop_assert_eq!(own.matches(mark).count(), plain.matches(mark).count());
        }
        let read = own.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&");
        for text in [name, picture, sound] {
            prop_assert!(read.contains(&text));
        }
    }

    #[test]
    fn prop_a_master_is_written_to_and_read_from_the_folder_it_is_told(
        folder in "[a-z%]{1,6}(/[a-z0-9% .]{1,6}){0,2}",
        (first, many) in (0..100_u32, 1..50_u32),
    ) {
        let film = made(&[("one", 1.0)]);
        let path = PathBuf::from(&folder);
        let wrote = film.master(first, &path);
        let read = film.from_master(&(first..first + many), &path);
        let pattern = wrote.last().unwrap().to_str().unwrap();
        prop_assert!(read.iter().any(|word| word == pattern));
        let file = |frame| if folder.contains('%') { filled(pattern, frame) } else { pattern.replace("%06d", &format!("{frame:06}")) };
        prop_assert_eq!(file(first), format!("{}/frame-{first:06}.exr", path.to_str().unwrap()));
        let after = |args: &[std::ffi::OsString], word: &str| {
            let at = args.iter().position(|own| own == word);
            at.and_then(|at| args.get(at + 1)).and_then(|own| own.to_str()).map(str::to_owned)
        };
        for args in [&wrote, &read] {
            prop_assert_eq!(after(args, "-start_number"), Some(first.to_string()));
        }
        prop_assert_eq!(after(&read, "-frames:v"), Some(many.to_string()));
    }

    #[test]
    fn prop_an_export_asks_ffmpeg_only_for_what_it_takes(
        (quality, loudness, peak) in (any::<u8>(), -200.0..100.0_f32, -40.0..40.0_f32),
    ) {
        let film = made(&[("one", 1.0)]);
        let args = film.export(&Export { quality, loudness, peak }, Path::new("a.wav"), Path::new("a.mp4"));
        let args: Vec<_> = args.iter().map(|own| own.to_str().unwrap()).collect();
        let after = |word| args.iter().position(|own| *own == word).map(|at| args[at + 1]);
        let crf: u8 = after("-crf").unwrap().parse().unwrap();
        prop_assert_eq!(crf, quality.min(51));
        let evened = after("-af").unwrap();
        let number = |name: &str| {
            let own = evened.split(name).nth(1).unwrap().split([':', ',']).next().unwrap();
            own.parse::<f32>().unwrap()
        };
        prop_assert!((-70.0..=-5.0).contains(&number("I=")));
        prop_assert!((-9.0..=0.0).contains(&number("TP=")));
        prop_assert_eq!(args.last(), Some(&"a.mp4"));
    }

    #[test]
    fn prop_one_version_of_ffmpeg_is_taken_and_no_other(version in "[0-9]{1,2}(\\.[0-9]{1,2}){0,2}", rest in words()) {
        let said = format!("ffmpeg version {version} {rest}\nmore");
        prop_assert_eq!(video_tool(&said).is_ok(), version == loom_film::FFMPEG);
    }
}
