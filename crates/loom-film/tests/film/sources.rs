use crate::source::{commit_of, watched};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn done(command: &mut Command) -> Output {
    let out = command.output().unwrap();
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{command:?}: {why}");
    out
}

fn git(within: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    for own in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        git.env_remove(own);
    }
    let own = ["user.name=a", "user.email=a@a", "commit.gpgsign=false"];
    git.arg("-C")
        .arg(within)
        .args(own.iter().flat_map(|own| ["-c", own]))
        .args(args);
    String::from_utf8(done(&mut git).stdout)
        .unwrap()
        .trim()
        .into()
}

fn committed(root: &Path) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--no-verify", "-m", "one"]);
    git(root, &["rev-parse", "HEAD"])
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("loom-{name}-{}", std::process::id()));
    drop(fs::remove_dir_all(&folder));
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn clean(name: &str) -> PathBuf {
    let root = folder(name);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/lib.rs"), "one").unwrap();
    git(&root, &["init", "--quiet"]);
    committed(&root);
    root
}

const MANIFEST: &str = "\
[package]
name = \"loom-film\"
version = \"0.0.0\"
edition = \"2024\"
build = \"build/main.rs\"

[workspace]
";

const PROGRAM: &str = "fn main() { print!(\"{}\", env!(\"LOOM_SOURCE\")); }";

struct Built {
    base: PathBuf,
    root: PathBuf,
    own: PathBuf,
}

impl Built {
    fn new(name: &str, place: &str) -> Self {
        let base = folder(name);
        let root = base.join("checkout");
        let own = root.join(place);
        for file in ["build/main.rs", "build/source.rs", "src/print.rs"] {
            let to = own.join(file);
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join(file), to).unwrap();
        }
        fs::write(own.join("Cargo.toml"), MANIFEST).unwrap();
        fs::write(own.join("src/main.rs"), PROGRAM).unwrap();
        fs::write(root.join(".gitignore"), "Cargo.lock").unwrap();
        git(&root, &["init", "--quiet"]);
        Self { base, root, own }
    }

    fn build(&self, name: &str) -> PathBuf {
        let target = self.base.join("target");
        let mut cargo = Command::new(env!("CARGO"));
        cargo.env_remove("CARGO_BUILD_TARGET");
        cargo.args(["build", "--quiet", "--offline", "--target-dir"]);
        done(cargo.arg(&target).current_dir(&self.own));
        let end = std::env::consts::EXE_SUFFIX;
        let to = self.base.join(format!("{name}{end}"));
        fs::copy(target.join(format!("debug/loom-film{end}")), &to).unwrap();
        to
    }
}

fn says(program: impl AsRef<OsStr>) -> String {
    String::from_utf8(done(&mut Command::new(program)).stdout).unwrap()
}

#[test]
fn a_program_says_the_source_it_was_built_from_and_not_what_is_there_now() {
    let built = Built::new("built", "crates/loom-film");
    let root = &built.root;
    let first = committed(root);
    let one = built.build("one");
    assert_eq!(says(&one), first);

    let beside = root.join("crates/beside.rs");
    fs::write(&beside, "new").unwrap();
    assert_eq!(says(&one), first);
    let two = built.build("two");
    let new = says(&two);
    assert!(new.starts_with(&format!("{first} and changes in no commit, ")));
    fs::write(&beside, "newer").unwrap();
    let three = built.build("three");
    assert!(![&first, &new].contains(&&says(&three)));

    let second = committed(root);
    assert_ne!(first, second);
    assert_eq!([says(&one), says(&two)], [first.clone(), new]);
    assert_eq!(says(built.build("four")), second);
    git(root, &["checkout", "--quiet", &first]);
    assert_eq!(says(built.build("five")), first);
    fs::remove_dir_all(&built.base).unwrap();
}

#[test]
fn in_a_checkout_that_is_not_looms_a_program_says_no_source() {
    let built = Built::new("vendored", "vendor/loom-film");
    committed(&built.root);
    assert_eq!(says(built.build("one")), "");
    fs::remove_dir_all(&built.base).unwrap();
}

#[test]
fn this_checkout_is_watched_where_git_notes_its_moves() {
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let Ok(watched) = watched(own) else {
        assert_eq!(loom_film::SOURCE, "");
        return;
    };
    let root = own.parent().unwrap().parent().unwrap();
    for file in ["crates", "Cargo.toml", "Cargo.lock"] {
        let there = |at: &PathBuf| at.ends_with(file) && at.parent().unwrap().ends_with(root);
        assert!(watched.iter().any(there), "{file}");
    }
    assert!(watched.iter().any(|at| at.ends_with("logs/HEAD")));
    assert!(!watched.iter().any(|at| at.ends_with("target")));
}

#[test]
fn what_a_film_writes_into_its_checkout_is_no_change_of_its_source() {
    let root = clean("written");
    let before = commit_of(&root).unwrap();
    assert!(!before.contains(' '), "{before}");
    for file in [
        "world.bin",
        "record.txt",
        "frame-000001.bin",
        "frame-000001.light",
        "frame-000001.txt",
        "frame-000001.png",
        "frame-000001.pfm",
        "frame-000001-differs.png",
        "master/frame-000001.exr",
        "shapes-draft-master/frame-000010.exr",
        "shapes-draft.record.txt",
        "shapes-draft.differs-000010.png",
        "shapes-draft.wav",
        "shapes-draft.mp4",
        "shapes-draft.begun-7-0/sound.wav",
        "shapes-draft.begun-7-0/film.mp4",
        "shapes-storyboard/index.html",
    ] {
        let to = root.join("src/film").join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, "1").unwrap();
        assert_eq!(commit_of(&root).unwrap(), before, "{file}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn each_change_that_is_in_no_commit_has_a_name_of_its_own() {
    let root = clean("changes");
    let clean = commit_of(&root).unwrap();
    let mut seen = vec![clean.clone()];
    let mut told = |file: &str, text: &str| {
        fs::write(root.join(file), text).unwrap();
        let now = commit_of(&root).unwrap();
        assert_eq!(now, commit_of(&root.join("src")).unwrap());
        assert!(now.starts_with(&clean) && !seen.contains(&now), "{now}");
        seen.push(now);
    };
    told("src/lib.rs", "two");
    told("src/lib.rs", "three");
    told("build.rs", "one");
    told("build.rs", "two");
    fs::remove_file(root.join("src/lib.rs")).unwrap();
    told("build.rs", "three");
    fs::remove_file(root.join("build.rs")).unwrap();
    fs::write(root.join("src/lib.rs"), "one").unwrap();
    assert_eq!(commit_of(&root).unwrap(), clean);
    fs::remove_dir_all(root).unwrap();
}
