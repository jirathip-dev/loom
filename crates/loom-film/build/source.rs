use crate::Fingerprint;
use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

type Failed = Box<dyn Error>;

const PLACE: &str = "crates/loom-film/";

const WRITTEN: [&str; 15] = [
    ":(exclude,top).cargo-ok",
    ":(exclude,glob)**/world.bin",
    ":(exclude,glob)**/record.txt",
    ":(exclude,glob)**/frame-[0-9]*.bin",
    ":(exclude,glob)**/frame-[0-9]*.light",
    ":(exclude,glob)**/frame-[0-9]*.txt",
    ":(exclude,glob)**/frame-[0-9]*.png",
    ":(exclude,glob)**/frame-[0-9]*.pfm",
    ":(exclude,glob)**/frame-[0-9]*.exr",
    ":(exclude,glob)**/shapes*.record.txt",
    ":(exclude,glob)**/shapes*.wav",
    ":(exclude,glob)**/shapes*.mp4",
    ":(exclude,glob)**/shapes*.differs-*.png",
    ":(exclude,glob)**/shapes*.begun-*/*",
    ":(exclude,glob)**/shapes-storyboard/*",
];

fn git(within: &Path, args: &[&str]) -> Result<Vec<u8>, Failed> {
    let mut git = Command::new("git");
    for of_a_hook in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        git.env_remove(of_a_hook);
    }
    git.env("GIT_OPTIONAL_LOCKS", "0").arg("-C").arg(within);
    let out = git.args(args).output()?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git {}: {why}", args.join(" ")).into());
    }
    Ok(out.stdout)
}

fn said(within: &Path, args: &[&str]) -> Result<String, Failed> {
    let said = git(within, args)?;
    Ok(String::from_utf8_lossy(&said).trim_end().to_owned())
}

fn root(within: &Path) -> Result<PathBuf, Failed> {
    Ok(said(within, &["rev-parse", "--show-toplevel"])?.into())
}

fn names(list: &[u8]) -> impl Iterator<Item = String> + '_ {
    let names = list.split(|byte| *byte == 0);
    let names = names.filter(|name| !name.is_empty());
    names.map(|name| String::from_utf8_lossy(name).into_owned())
}

fn content(file: &Path) -> Result<String, Failed> {
    if let Ok(to) = fs::read_link(file) {
        return Ok(format!("link to {}", to.display()));
    }
    if file.is_dir() {
        return Ok("folder".into());
    }
    match fs::read(file) {
        Ok(bytes) => Ok(Fingerprint::of(&bytes).to_string()),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok("gone".into()),
        Err(why) => Err(format!("{}: {why}", file.display()).into()),
    }
}

pub(crate) fn commit_of(within: &Path) -> Result<String, Failed> {
    let root = root(within)?;
    let head = said(&root, &["rev-parse", "HEAD"])?;
    let edited = ["diff", "--name-only", "--no-renames", "-z", "HEAD"];
    let new = [
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
        "--",
        ".",
    ];
    let mut list = git(&root, &edited)?;
    list.extend(git(&root, &[&new[..], &WRITTEN].concat())?);
    let mut changes = Vec::new();
    for name in names(&list) {
        let own = content(&root.join(&name))?;
        changes.push(format!("{name:?} {own}\n"));
    }
    if changes.is_empty() {
        return Ok(head);
    }
    let print = Fingerprint::of(changes.concat().as_bytes());
    Ok(format!("{head} and changes in no commit, {print}"))
}

pub(crate) fn watched(own: &Path) -> Result<BTreeSet<PathBuf>, Failed> {
    let place = said(own, &["rev-parse", "--show-prefix"])?;
    if place != PLACE {
        return Err(format!("{place:?} is not {PLACE}").into());
    }
    let root = root(own)?;
    let mut watched = BTreeSet::new();
    for file in ["HEAD", "logs/HEAD"] {
        let at = ["rev-parse", "--path-format=absolute", "--git-path", file];
        watched.insert(said(own, &at)?.into());
    }
    let all = [
        "ls-files",
        "--cached",
        "--others",
        "--exclude-standard",
        "-z",
    ];
    for name in names(&git(&root, &all)?) {
        watched.extend(name.split('/').next().map(|first| root.join(first)));
    }
    Ok(watched)
}
