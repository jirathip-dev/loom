use crate::{RATE, SIZE, made, shot};
use loom_audio::Mixer;
use loom_film::{Export, Film, FilmError};
use loom_streams::Seed;
use std::path::Path;

fn refused(size: (u32, u32), rate: u32, shots: &[(&str, f32)]) -> Option<FilmError> {
    let shots = shots.iter().map(|(id, secs)| shot(id, *secs)).collect();
    Film::new(size, rate, shots).err()
}

#[test]
fn every_frame_has_its_shot_and_its_time() {
    let film = made(&[("one", 0.3), ("two", 0.24), ("three", 0.05)]);
    let seen: Vec<_> = film.moments().collect();
    let shots: Vec<_> = seen.iter().map(|now| now.shot).collect();
    assert_eq!(shots, [0, 0, 0, 1, 1, 2], "a shot has whole frames");
    assert!((0..).zip(&seen).all(|(n, now)| now.frame == n));
    let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
    assert!(near(seen[4].at, 0.1) && near(seen[4].secs, 0.2));
    assert_eq!(seen[4].film, 0.4);
    assert!(near(seen[0].aspect, 64.0 / 96.0));
    assert_eq!(film.frames(), 6);
    assert_eq!(film.secs(), 0.6);
}

#[test]
fn no_two_frames_of_the_longest_film_have_one_time() {
    let hours = (0..37).map(|n| shot(&format!("s{n}"), 3_600.0)).collect();
    let film = Film::new(SIZE, 120, hours).unwrap();
    let last: Vec<_> = film.moments().skip(15_728_640).take(240).collect();
    assert_eq!(last[0].film, 131_072.0);
    for pair in last.windows(2) {
        assert!(pair[0].film < pair[1].film, "{pair:?}");
        assert!(pair[0].clock() < pair[1].clock(), "{pair:?}");
    }
    assert_eq!(last[120].clock(), 1.0, "it begins again after 4096 seconds");
}

#[test]
fn a_list_that_is_no_film_says_why() {
    let one = [("one", 1.0)];
    let size = |size| Some(FilmError::Size(size));
    for bad in [(63, 96), (64, 95), (0, 96), (64, 8_194)] {
        assert_eq!(refused(bad, RATE, &one), size(bad));
    }
    for bad in [0, 121] {
        assert_eq!(refused(SIZE, bad, &one), Some(FilmError::Rate(bad)));
    }
    for good in [(2, 2), (1080, 1920), (8_192, 8_192)] {
        assert_eq!(refused(good, 1, &one), None);
        assert_eq!(refused(good, 120, &one), None);
    }
    assert_eq!(refused(SIZE, RATE, &[]), Some(FilmError::NoShots));
    for id in ["", "a/b", "a b", "..", "é"] {
        let why = refused(SIZE, RATE, &[(id, 1.0)]);
        assert_eq!(why, Some(FilmError::Id(id.into())));
    }
    let twice = refused(SIZE, RATE, &[("a-1", 1.0), ("b_2", 1.0), ("A-1", 1.0)]);
    assert_eq!(twice, Some(FilmError::Twice("A-1".into())));
    for secs in [0.0, 0.04, -1.0, 3_601.0, f32::NAN, f32::INFINITY] {
        let why = refused(SIZE, RATE, &[("one", secs)]);
        assert_eq!(why, Some(FilmError::Length("one".into())), "{secs}");
    }
    let names: Vec<String> = (0..39).map(|n| format!("s{n}")).collect();
    let hours: Vec<_> = names.iter().map(|id| (id.as_str(), 3_600.0)).collect();
    assert_eq!(refused(SIZE, 120, &hours), Some(FilmError::TooLong));
    assert_eq!(refused(SIZE, 120, &hours[..38]), None);
}

#[test]
fn a_list_that_is_no_film_says_what_to_change() {
    let says = [
        (FilmError::NoShots, "a film needs a shot"),
        (
            FilmError::Size((63, 96)),
            "63x96: each side is an even number from 2 to 8192",
        ),
        (FilmError::Rate(0), "0 frames a second: it is 1 to 120"),
        (
            FilmError::Id("a b".into()),
            "shot \"a b\": an id is letters, digits, - and _",
        ),
        (FilmError::Twice("a".into()), "two shots have the id \"a\""),
        (
            FilmError::Length("a".into()),
            "shot \"a\" is not from a frame to an hour long",
        ),
        (FilmError::TooLong, "the film has more than 16777216 frames"),
    ];
    for (why, wanted) in says {
        assert_eq!(why.to_string(), wanted);
    }
}

#[test]
fn a_draft_is_the_same_film_at_half_its_size() {
    let half = |size| {
        let shots = vec![shot("one", 1.0)];
        Film::new(size, RATE, shots).unwrap().draft().size()
    };
    assert_eq!(half((1080, 1920)), (540, 960));
    assert_eq!(half((1918, 1078)), (958, 538), "even, or H.264 refuses it");
    assert_eq!(half((2, 2)), (2, 2));
    let shots = [("one", 0.3), ("two", 0.7)];
    let times = |film: Film<()>| film.moments().map(|now| now.film).collect::<Vec<_>>();
    assert_eq!(times(made(&shots)), times(made(&shots).draft()));
}

#[test]
fn the_storyboard_shows_each_shot_with_what_it_says() {
    let mut shots = vec![shot("one", 1.5), shot("two", 2.0)];
    shots[0].picture = "A <b>\"ball\"</b> & a cube".into();
    shots[1].sound = "Rain".into();
    let page = Film::new(SIZE, RATE, shots).unwrap().page("A & B");
    let once = |part: &str| page.matches(part).count() == 1;
    assert!(once("<title>A &amp; B</title>") && once("<h1>A &amp; B</h1>"));
    assert!(once("src=\"one.png\"") && once("src=\"two.png\""));
    assert!(once("0.0 to 1.5 s") && once("1.5 to 3.5 s"));
    assert!(once(
        "<b>Picture</b> A &lt;b&gt;&quot;ball&quot;&lt;/b&gt; &amp; a cube</p>"
    ));
    assert!(
        once("<b>Sound</b> Rain</p>"),
        "what is not said is left out"
    );
}

#[test]
fn a_shot_on_the_storyboard_begins_when_the_last_one_ends() {
    let shots = [("a", 61), ("b", 86), ("c", 60)].map(|(id, frames)| {
        let frames: u8 = frames;
        shot(id, f32::from(frames) / 60.0)
    });
    let page = Film::new(SIZE, 60, shots.into()).unwrap().page("cuts");
    let times = page.split("class=\"when\">").skip(1);
    let times: Vec<_> = times.filter_map(|rest| rest.split(" s<").next()).collect();
    assert_eq!(times, ["0.0 to 1.0", "1.0 to 2.5", "2.5 to 3.5"]);
}

fn line(args: Vec<std::ffi::OsString>) -> String {
    let words = args.into_iter().map(|word| word.into_string().unwrap());
    words.collect::<Vec<_>>().join(" ")
}

#[test]
fn ffmpeg_is_told_what_it_reads_and_what_it_makes() {
    let film = Film::new((1080, 1920), 24, vec![shot("one", 2.5)]).unwrap();
    let [wav, out] = ["a b.wav", "film.mp4"].map(Path::new);
    let args = film.export(&Export::default(), wav, out);
    assert!(args.contains(&wav.into()), "a path is one argument");
    let args = line(args);
    let has = |part: &str| args.contains(part);
    assert!(has(
        "-pixel_format rgb0 -video_size 1080x1920 -framerate 24 -i pipe:0"
    ));
    assert!(has("-c:v libx264") && has("-crf 18") && has("-c:a aac"));
    assert!(has("out_color_matrix=bt709:out_range=tv") && has("format=yuv420p"));
    assert!(has(
        "-colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv"
    ));
    assert!(has("loudnorm=I=-14:TP=-1.5"));
    assert!(has("apad=whole_len=120000,atrim=end_sample=120000"));
    assert!(args.ends_with(" film.mp4"));
    let odd = Export {
        quality: 99,
        loudness: 3.0,
        peak: -20.0,
    };
    let args = line(film.export(&odd, wav, out));
    assert!(args.contains("-crf 51") && args.contains("I=-5:TP=-9"));
    let image = line(film.image(Path::new("one.png")));
    assert!(
        image.contains("-video_size 1080x1920") && image.ends_with("-frames:v 1 -update 1 one.png")
    );
}

#[test]
fn a_video_keeps_every_sample_of_its_sound() {
    for (rate, frames, long) in [(7_u8, 4_u8, 27_429), (7, 1, 6_857), (24, 25, 50_000)] {
        let secs = f32::from(frames) / f32::from(rate);
        let film = Film::new(SIZE, rate.into(), vec![shot("one", secs)]).unwrap();
        let heard = film.sound(&Mixer::new(48_000, 1, Seed(1)));
        assert_eq!(heard.len(), long * 2, "{frames} at {rate}");
        let args = film.export(&Export::default(), Path::new("a.wav"), Path::new("a.mp4"));
        let held = format!("apad=whole_len={long},atrim=end_sample={long}");
        let holds = |arg: &std::ffi::OsString| arg.to_string_lossy().ends_with(&held);
        assert!(args.iter().any(holds), "{frames} at {rate}: {args:?}");
    }
}
