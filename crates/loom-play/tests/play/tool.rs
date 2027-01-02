use crate::disk;
use crate::grid::Room;
use crate::toy::Toy;
use crate::walk::Yard;
use loom_play::{Disk, Game, answer};
use serde_json::Value;
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};

thread_local! {
    static STANDS: RefCell<PathBuf> = const { RefCell::new(PathBuf::new()) };
}

fn from_here(path: &Path) -> PathBuf {
    STANDS.with_borrow(|folder| folder.join(path))
}

const DISK: Disk = Disk {
    read: |path| fs::read(from_here(path)),
    real: |path| fs::canonicalize(from_here(path)),
    folder: |path| fs::create_dir_all(from_here(path)),
    write: |path, bytes| disk::write(&from_here(path), bytes),
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("loom-play-{name}-{}", std::process::id()));
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).unwrap();
        for (file, sim, setup) in [
            ("grid", 1, r#"{"worn":true}"#),
            ("good", 1, r#"{"worn":false}"#),
            ("walk", 1, r#"{"gap":true}"#),
            ("toy", 7, r#""Nothing""#),
            ("bad", 7, r#"{"Panics":"Take"}"#),
            ("sum", 7, r#"{"Sum":9}"#),
            ("ten", 7, r#""Ten""#),
        ] {
            let header = format!("{{\"format\":1,\"sim\":{sim},\"setup\":{setup}}}\n");
            fs::write(folder.join(file), header).unwrap();
        }
        fs::create_dir(folder.join("my saves")).unwrap();
        fs::write(folder.join("my saves/day 1"), "[40, 7]").unwrap();
        Self(folder)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn says<G: Game>(&self, stands: &str, line: &str) -> (String, u8) {
        STANDS.set(self.path(stands));
        let root = format!("{}/", self.0.display());
        let words = line
            .split(' ')
            .map(|it| it.replace('_', " ").replace('@', &root));
        answer::<G>(&words.collect::<Vec<_>>(), &DISK)
    }

    fn asks<G: Game>(&self, line: &str) -> (Value, u8) {
        let (report, code) = self.says::<G>("", line);
        let read: Value = serde_json::from_str(&report).unwrap();
        let (_, out) = line.split_once("--out @").unwrap();
        let out = out.replace('_', " ");
        let kept = fs::read_to_string(self.path(&out).join("report.json"));
        assert_eq!(kept.ok().as_ref(), (out != "toy/out").then_some(&report));
        (read, code)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn names(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).unwrap();
    let names = files.map(|it| it.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

fn error(report: &Value) -> &str {
    report["error"].as_str().unwrap_or_default()
}

fn found_and_shown_again<G: Game>(name: &str, line: &str) {
    let folder = Folder::new(name);
    let (report, code) = folder.asks::<G>(&format!("{line} --out @an_out"));
    assert_eq!((code, &report["command"]), (1, &"wander".into()));
    let (fault, mut files) = (&report["faults"][0], names(&folder.path("an out")));
    files.retain(|it| it != "start.save");
    assert_eq!(files, ["fault-1.jsonl", "report.json", "times.json"]);
    let again = fault["again"].as_str().unwrap();
    let (shown, code) = folder.says::<G>("an out", again);
    let shown: Value = serde_json::from_str(&shown).unwrap();
    assert_eq!((code, &shown["same"]), (1, &true.into()), "{shown}");
    assert_eq!(shown["faults"][0]["says"], fault["says"]);
    assert_eq!(shown["faults"][0]["tick"], fault["to"]);
}

#[test]
fn an_agent_finds_the_fault_of_each_game_and_shows_it_again_with_the_words_it_is_given() {
    found_and_shown_again::<Room>("grid", "wander @grid");
    found_and_shown_again::<Yard>("walk", "wander @walk --pause 30");
    found_and_shown_again::<Toy>("stops", "wander @bad --seeds 3");
    for save in ["my_saves/day_1", "@my_saves/day_1"] {
        found_and_shown_again::<Toy>("saves", &format!("wander @sum --save {save}"));
    }
}

#[test]
fn the_same_words_give_the_same_report_to_the_last_byte_and_times_stand_apart() {
    let folder = Folder::new("same");
    for line in ["wander @grid --seeds 20", "play @good --at 0,3 --ticks 9"] {
        let both = ["one", "two"].map(|out| {
            folder.asks::<Room>(&format!("{line} --out @{out}"));
            let read = |name: &str| fs::read(folder.path(out).join(name)).unwrap();
            let times: Value = serde_json::from_slice(&read("times.json")).unwrap();
            assert!(times["secs"].as_f64().unwrap() > 0.0);
            let files = names(&folder.path(out)).into_iter();
            let others = files.filter(|it| it != "times.json");
            others.flat_map(|it| read(&it)).collect::<Vec<_>>()
        });
        assert_eq!(both[0], both[1]);
        assert!(!String::from_utf8_lossy(&both[0]).contains("\"secs\""));
    }
}

#[test]
fn the_exit_code_says_whether_it_held() {
    let folder = Folder::new("codes");
    let (report, code) = folder.asks::<Toy>("play @toy --ticks 4 --out @a");
    assert_eq!((code, &report["to"]), (0, &4.into()));
    let hash = report["hash"].as_str().unwrap();
    assert_eq!(hash.len(), 32);
    let replay = |hash: &str| {
        let line = format!("replay @toy --ticks 4 --hash {hash} --out @b");
        folder.asks::<Toy>(&line)
    };
    assert_eq!(replay(hash).1, 0);
    let (other, code) = replay(&"0".repeat(32));
    assert_eq!((code, &other["same"]), (1, &false.into()));
    assert_eq!(
        (&other["hash"], &other["wanted"]),
        (&hash.into(), &"0".repeat(32).into())
    );
    assert_eq!(replay("stopped").1, 1);
    assert_eq!(folder.asks::<Toy>("wander @toy --seeds 2 --out @c").1, 0);
}

#[test]
fn what_could_not_be_run_is_a_report_with_the_reason_and_code_2() {
    let folder = Folder::new("refused");
    fs::write(folder.path("bytes"), [0xFF, 0xFE]).unwrap();
    for (line, why) in [
        ("play @none", "none: "),
        ("play @toy --at x", "--at takes ticks"),
        ("fly @toy", "`fly` is not play, replay, wander or look"),
        ("play @toy --save @none", "none: "),
        ("play @good", "good: sim 1, expected 7"),
        ("play @toy --ticks 1 --at 2", "tick 2 is not in the run"),
        ("play @bytes", "bytes: invalid utf-8"),
    ] {
        let (report, code) = folder.asks::<Toy>(&format!("{line} --out @out"));
        assert_eq!(code, 2, "{line}");
        let error = error(&report);
        assert!(error.contains(why), "{error}");
        assert_eq!(report["command"], line.split(' ').next().unwrap());
    }
    let (report, code) = folder.asks::<Toy>("play @toy --out @toy/out");
    assert!(code == 2 && error(&report).contains("toy/out: "));
}

#[test]
fn the_tool_tells_how_it_is_used() {
    for (word, code) in [(None, 2), (Some("help"), 0), (Some("--help"), 0)] {
        let words: Vec<_> = word.into_iter().map(str::to_owned).collect();
        let (text, told) = answer::<Toy>(&words, &DISK);
        assert!(text.contains("wander <log>"));
        assert_eq!(told, code);
    }
}

#[test]
fn a_binary_answers_the_words_it_was_started_with() {
    let nowhere = Disk {
        read: |_| Err(std::io::ErrorKind::NotFound.into()),
        real: |_| Err(std::io::ErrorKind::NotFound.into()),
        folder: |_| Ok(()),
        write: |_, _| Ok(()),
    };
    let code = loom_play::main::<Toy>(&nowhere);
    let not_run = std::process::ExitCode::from(2);
    assert_eq!(format!("{code:?}"), format!("{not_run:?}"));
}

#[test]
fn pictures_are_files_named_by_their_tick() {
    let folder = Folder::new("look");
    let (report, code) = folder.asks::<Room>("look @good --at 0,2 --size 40x30 --out @out");
    if code == 2 && std::env::var("LOOM_GPU").is_err() {
        assert!(error(&report).contains("no picture can be drawn"));
        return;
    }
    assert_eq!(code, 0, "{report}");
    assert_eq!(
        report["pictures"],
        serde_json::json!(["tick-0.png", "tick-2.png"])
    );
    let out = folder.path("out");
    assert_eq!(
        names(&out),
        ["report.json", "tick-0.png", "tick-2.png", "times.json"]
    );
    let png = fs::read(out.join("tick-2.png")).unwrap();
    assert_eq!(png[16..24], [0, 0, 0, 40, 0, 0, 0, 30]);
    let (report, code) = folder.asks::<Toy>("look @toy --at 0 --size 40x30 --out @none");
    assert!(code == 2 && error(&report).contains("shows nothing"));
}

#[test]
fn a_run_that_would_write_over_what_it_reads_is_refused_and_writes_nothing() {
    let folder = Folder::new("spares");
    let (out, sum) = (folder.path("out"), folder.path("sum"));
    fs::create_dir(&out).unwrap();
    for name in "fault-1.jsonl fault-8.jsonl report.json times.json tick-3.png".split(' ') {
        fs::copy(&sum, out.join(name)).unwrap();
    }
    fs::write(out.join("start.save"), "[40, 7]").unwrap();
    symlink(out.join("fault-1.jsonl"), folder.path("link")).unwrap();
    symlink(&sum, out.join("fault-2.jsonl")).unwrap();
    let kept = || {
        let files = names(&out).into_iter();
        files
            .map(|it| (fs::read(out.join(&it)).unwrap(), it))
            .collect::<Vec<_>>()
    };
    let before = kept();
    for line in [
        "wander out/fault-1.jsonl",
        "wander ./out/../out/fault-8.jsonl",
        "wander @out/fault-1.jsonl",
        "wander link",
        "wander sum",
        "wander toy --save out/start.save",
        "play out/times.json",
        "play toy --save out/report.json",
        "play out/report.json --no-such-word",
        "look out/tick-3.png --at 1,3",
    ] {
        let (report, code) = folder.says::<Toy>("", &format!("{line} --out out"));
        assert!(
            code == 2 && report.contains("would write over it"),
            "{report}"
        );
        assert_eq!(kept(), before, "{line}");
    }
    assert_eq!(folder.asks::<Toy>("play out/fault-1.jsonl --out @out").1, 0);
}

#[test]
fn a_log_or_save_with_a_second_name_in_the_folder_keeps_what_is_in_it() {
    let folder = Folder::new("links");
    let save = "my saves/day 1";
    fs::create_dir(folder.path("out")).unwrap();
    for (line, read, second) in [
        ("wander @sum", "sum", "fault-1.jsonl"),
        ("wander @ten", "ten", "fault-9.jsonl"),
        ("wander @sum --save @my_saves/day_1", save, "start.save"),
        ("wander @sum --save @my_saves/day_1", save, "fault-1.jsonl"),
        ("play @toy", "toy", "report.json"),
        ("play @toy --save @my_saves/day_1", save, "times.json"),
    ] {
        let (read, second) = (folder.path(read), folder.path("out").join(second));
        drop(fs::remove_file(&second));
        fs::hard_link(&read, &second).unwrap();
        let before = fs::read(&read).unwrap();
        let (report, code) = folder.asks::<Toy>(&format!("{line} --out @out"));
        assert!(code < 2, "{report}");
        assert_eq!(fs::read(&read).unwrap(), before, "{line}");
        let [one, other] = [&read, &second].map(|it| fs::metadata(it).unwrap().ino());
        assert_ne!(one, other, "{line} did not write {}", second.display());
    }
}

#[test]
fn a_file_that_already_lies_at_the_name_of_a_new_one_is_kept_also_if_it_is_the_log_or_save() {
    let folder = Folder::new("left");
    let left = |name: &str| format!("{name}.{}.new", std::process::id());
    let (log, save) = (left("fault-1.jsonl"), left("start.save"));
    let line = format!("wander @out/{log} --save @out/{save} --out @out");
    for (blocked, ends) in [(None, 1), (Some("fault-1.jsonl"), 2)] {
        let out = folder.path("out");
        drop(fs::remove_dir_all(&out));
        fs::create_dir(&out).unwrap();
        fs::copy(folder.path("sum"), out.join(&log)).unwrap();
        fs::copy(folder.path("my saves/day 1"), out.join(&save)).unwrap();
        if let Some(name) = blocked {
            fs::create_dir(out.join(name)).unwrap();
        }
        let (report, code) = folder.asks::<Toy>(&line);
        assert_eq!(code, ends, "{report}");
        for (left, from) in [(&log, "sum"), (&save, "my saves/day 1")] {
            let kept = fs::read(out.join(left)).ok();
            assert_eq!(kept, fs::read(folder.path(from)).ok(), "{left}");
        }
        let all = names(&out).join(" ");
        let none_more = format!("fault-1.jsonl {log} report.json start.save {save} times.json");
        assert_eq!(all, none_more);
    }
}

#[test]
fn a_ninth_fault_is_not_written_over_the_log_it_came_from_either() {
    let folder = Folder::new("ninth");
    let (log, ninth) = (folder.path("ten"), folder.path("fault-9.jsonl"));
    fs::copy(&log, &ninth).unwrap();
    let (report, code) =
        folder.asks::<Toy>("wander @fault-9.jsonl --save @my_saves/day_1 --out @.");
    assert!(code == 2 && error(&report).contains("would write over it"));
    assert_eq!(fs::read(ninth).unwrap(), fs::read(log).unwrap());
    for early in ["fault-1.jsonl", "start.save"] {
        assert!(!folder.path(early).exists(), "{early}");
    }
    folder.asks::<Toy>("wander @ten --out @out");
    assert!(folder.path("out/fault-10.jsonl").is_file());
}

#[test]
fn the_kept_report_says_so_if_the_times_or_the_report_cannot_be_kept() {
    let folder = Folder::new("unkept");
    fs::create_dir_all(folder.path("out/times.json")).unwrap();
    fs::create_dir_all(folder.path("none/report.json")).unwrap();
    for (line, why) in [("play @toy", "times.json: "), ("play @none", "none: ")] {
        let (report, code) = folder.asks::<Toy>(&format!("{line} --out @out"));
        assert_eq!((code, &report["held"]), (2, &false.into()));
        assert!(error(&report).contains(why), "{report}");
        assert_eq!(names(&folder.path("out")), ["report.json", "times.json"]);
    }
    let (report, code) = folder.says::<Toy>("", "play toy --out none");
    assert!(code == 2 && report.contains("report.json: "), "{report}");
}
