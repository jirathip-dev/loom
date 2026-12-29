use crate::declared::{Declared, Place, declarations};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// A target of a crate, with its root file from the root of the repo.
#[derive(Clone, Debug)]
pub struct Target {
    pub kind: String,
    pub root: String,
}

fn paths_of(told: &Value) -> Option<BTreeMap<String, Vec<Target>>> {
    let top = Path::new(told["workspace_root"].as_str()?);
    let from_top = |path: &Value| {
        let path = Path::new(path.as_str()?).strip_prefix(top).ok()?;
        normal(path.to_str()?)
    };
    let mut found = BTreeMap::new();
    for package in told["packages"].as_array()? {
        let manifest = from_top(&package["manifest_path"])?;
        let folder = manifest.strip_prefix("crates/");
        let Some(name) = folder.and_then(|it| it.strip_suffix("/Cargo.toml")) else {
            continue;
        };
        let all = package["targets"].as_array()?.iter().map(|target| {
            Some(Target {
                kind: target.pointer("/kind/0")?.as_str()?.to_owned(),
                root: from_top(&target["src_path"])?,
            })
        });
        found.insert(name.to_owned(), all.collect::<Option<_>>()?);
    }
    Some(found)
}

/// The targets cargo builds of each crate, by the name of the crate's folder.
pub fn targets(root: &Path) -> Result<BTreeMap<String, Vec<Target>>, String> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or("cargo".into()));
    cargo.args(["metadata", "--no-deps", "--format-version", "1"]);
    let told = json(cargo.arg("--manifest-path").arg(root.join("Cargo.toml")))?;
    paths_of(&told).ok_or_else(|| "cargo metadata names a target outside the workspace".to_owned())
}

/// What a command prints as JSON.
pub fn json(command: &mut Command) -> Result<Value, String> {
    let out = command
        .output()
        .map_err(|why| format!("{command:?}: {why}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    serde_json::from_slice(&out.stdout).map_err(|why| format!("{command:?}: {why}"))
}

/// The path with no `.` or `..` in it, unless it leaves the repo.
pub fn normal(path: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn folder(file: &str) -> &str {
    file.rsplit_once('/').map_or("", |(folder, _)| folder)
}

struct File {
    path: String,
    modules_in: String,
    is_followed: bool,
    ships: bool,
}

/// The files that the targets load as modules, each by the path `cargo-mutants` gives it, which keeps a `..`.
#[derive(Debug, Default)]
pub struct Loaded {
    pub shipped: BTreeSet<String>,
    unshipped: BTreeSet<String>,
    /// What a build that ships takes in and `cargo-mutants` does not find.
    pub unfollowed: BTreeSet<String>,
    seen: BTreeSet<(Option<String>, Option<String>, bool, bool)>,
}

impl Loaded {
    pub fn by<'a>(root: &Path, targets: impl IntoIterator<Item = &'a Target>) -> Self {
        let mut found = Self::default();
        for target in targets {
            let file = File {
                path: target.root.clone(),
                modules_in: folder(&target.root).to_owned(),
                is_followed: true,
                ships: true,
            };
            found.load(root, &file);
        }
        found
    }

    pub(crate) fn leaves_unshipped(&self, file: &str) -> bool {
        let is_it = |path: &String| normal(path).is_some_and(|path| path == file);
        self.unshipped.iter().any(is_it) && !self.shipped.iter().any(is_it)
    }

    fn load(&mut self, root: &Path, file: &File) {
        let known = if file.ships {
            &mut self.shipped
        } else {
            &mut self.unshipped
        };
        known.insert(file.path.clone());
        let at = (normal(&file.path), normal(&file.modules_in));
        if !self.seen.insert((at.0, at.1, file.is_followed, file.ships)) {
            return;
        }
        let source = std::fs::read_to_string(root.join(&file.path)).unwrap_or_default();
        for one in declarations(&source) {
            if !one.has_own_file {
                continue;
            }
            if let Some(next) = module(root, file, &one) {
                self.load(root, &next);
            } else if file.ships && one.ships {
                let what = format!("{}: {}", file.path, one.name);
                self.unfollowed.insert(what);
            }
        }
    }
}

fn module(root: &Path, file: &File, one: &Declared) -> Option<File> {
    let is_file = |path: &String| normal(path).is_some_and(|path| root.join(path).is_file());
    let inside = [&[file.modules_in.clone()][..], &one.within]
        .concat()
        .join("/");
    let (path, modules_in, is_followed) = match &one.place {
        Place::Unfollowed => return None,
        Place::ByPath(path) if path.starts_with('/') => return None,
        Place::ByPath(path) => {
            let from = if one.within.is_empty() {
                folder(&file.path)
            } else {
                &inside
            };
            let path = format!("{from}/{path}");
            let modules_in = folder(&path).to_owned();
            let is_followed = path.ends_with("/mod.rs");
            (path, modules_in, is_followed)
        }
        Place::ByName => {
            let modules_in = format!("{inside}/{}", one.name);
            let paths = ["", "/mod"].map(|end| format!("{modules_in}{end}.rs"));
            (paths.into_iter().find(is_file)?, modules_in, true)
        }
    };
    let by_file = one.place != Place::ByName && one.within.is_empty();
    ((file.is_followed || by_file) && is_file(&path)).then_some(File {
        path,
        modules_in,
        is_followed,
        ships: file.ships && one.ships,
    })
}
