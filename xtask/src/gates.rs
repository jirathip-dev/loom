use crate::declared::{inline_is_unshipped, times_in_function};
use crate::modules::{Loaded, Target, json, normal, targets};
use crate::token::tokens;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, PoisonError};

type Names = BTreeSet<String>;

/// What no mutant gate judges yet; the list only gets shorter, and no file joins it unless the owner says so.
pub const JUDGED_BY_NONE_YET: &[&str] = &[
    "crates/loom-physics/src/car.rs",
    "crates/loom-physics/src/drops/around.rs",
    "crates/loom-physics/src/drops/fall.rs",
    "crates/loom-physics/src/drops/floor.rs",
    "crates/loom-physics/src/drops/gather.rs",
    "crates/loom-physics/src/drops/mod.rs",
    "crates/loom-physics/src/drops/now.rs",
    "crates/loom-physics/src/drops/rim.rs",
    "crates/loom-physics/src/drops/run.rs",
    "crates/loom-physics/src/drops/sides.rs",
    "crates/loom-physics/src/drops/solid.rs",
    "crates/loom-physics/src/find.rs",
    "crates/loom-physics/src/ground.rs",
    "crates/loom-physics/src/inertia.rs",
    "crates/loom-physics/src/meet/hulls.rs",
    "crates/loom-physics/src/meet/lines.rs",
    "crates/loom-physics/src/meet/mod.rs",
    "crates/loom-physics/src/meet/round.rs",
    "crates/loom-physics/src/path.rs",
    "crates/loom-physics/src/shape.rs",
    "crates/loom-physics/src/soft/ahead.rs",
    "crates/loom-physics/src/soft/bond.rs",
    "crates/loom-physics/src/soft/brace.rs",
    "crates/loom-physics/src/soft/cross.rs",
    "crates/loom-physics/src/soft/drape.rs",
    "crates/loom-physics/src/soft/find.rs",
    "crates/loom-physics/src/soft/form.rs",
    "crates/loom-physics/src/soft/layer.rs",
    "crates/loom-physics/src/soft/met.rs",
    "crates/loom-physics/src/soft/mod.rs",
    "crates/loom-physics/src/soft/panel.rs",
    "crates/loom-physics/src/soft/rail.rs",
    "crates/loom-physics/src/soft/row.rs",
    "crates/loom-physics/src/soft/sheet.rs",
    "crates/loom-physics/src/soft/stretch.rs",
    "crates/loom-physics/src/soft/sweep.rs",
    "crates/loom-physics/src/soft/tile.rs",
    "crates/loom-physics/src/soft/view.rs",
    "crates/loom-physics/src/soft/web.rs",
    "crates/loom-physics/src/soft/world.rs",
    "crates/loom-physics/src/solve/bent/going.rs",
    "crates/loom-physics/src/solve/bent/mod.rs",
    "crates/loom-physics/src/solve/body.rs",
    "crates/loom-physics/src/solve/dab.rs",
    "crates/loom-physics/src/solve/join.rs",
    "crates/loom-physics/src/solve/link.rs",
    "crates/loom-physics/src/solve/mod.rs",
    "crates/loom-physics/src/solve/stitch.rs",
    "crates/loom-physics/src/solve/touch.rs",
    "crates/loom-physics/src/solve/woven.rs",
    "crates/loom-physics/src/solve/yielding.rs",
    "crates/loom-physics/src/water/catch.rs",
    "crates/loom-physics/src/water/dense.rs",
    "crates/loom-physics/src/water/fill.rs",
    "crates/loom-physics/src/water/flow.rs",
    "crates/loom-physics/src/water/give.rs",
    "crates/loom-physics/src/water/goer.rs",
    "crates/loom-physics/src/water/goers.rs",
    "crates/loom-physics/src/water/knit.rs",
    "crates/loom-physics/src/water/leave.rs",
    "crates/loom-physics/src/water/mod.rs",
    "crates/loom-physics/src/water/near.rs",
    "crates/loom-physics/src/water/skin.rs",
    "crates/loom-physics/src/water/told.rs",
    "crates/loom-physics/src/water/walls.rs",
    "crates/loom-physics/src/world.rs",
    "crates/loom-trace/src/clean.rs",
    "crates/loom-trace/src/gpu.rs",
    "crates/loom-trace/src/lib.rs",
    "crates/loom-trace/src/paint.rs",
    "crates/loom-trace/src/reel.rs",
    "crates/loom-trace/src/reel/bend.rs",
    "crates/loom-trace/src/reel/lens.rs",
    "crates/loom-trace/src/reel/light.rs",
    "crates/loom-trace/src/reel/paint.rs",
    "crates/loom-trace/src/scene.rs",
    "crates/loom-trace/src/shapes.rs",
];

pub(crate) const GATES: &str = ".gatekeeper/gates";
const AS_JSON: &str =
    "import json, sys, tomllib; print(json.dumps(tomllib.load(open(sys.argv[1], 'rb'))))";

pub(crate) fn toml(file: &Path) -> Result<Value, String> {
    static READ: Mutex<BTreeMap<Vec<u8>, Value>> = Mutex::new(BTreeMap::new());
    let read = || READ.lock().unwrap_or_else(PoisonError::into_inner);
    let text = std::fs::read(file).map_err(|why| format!("{}: {why}", file.display()))?;
    let known = read().get(&text).cloned();
    if let Some(known) = known {
        return Ok(known);
    }
    let value = json(Command::new("python3").args(["-c", AS_JSON]).arg(file))?;
    read().insert(text, value.clone());
    Ok(value)
}

pub(crate) fn strings<'a>(toml: &'a Value, at: &str) -> Result<BTreeSet<&'a str>, String> {
    let list = toml.pointer(at).and_then(Value::as_array);
    let all = list.and_then(|list| list.iter().map(Value::as_str).collect());
    all.ok_or_else(|| format!("no list of strings at {at}"))
}

pub(crate) fn entries(dir: &Path) -> Result<Names, String> {
    let told = |why| format!("{}: {why}", dir.display());
    let mut found = Names::new();
    for entry in std::fs::read_dir(dir).map_err(told)? {
        let name = entry.map_err(told)?.file_name();
        found.insert(name.to_string_lossy().into_owned());
    }
    found.retain(|name| !name.starts_with('.'));
    Ok(found)
}

pub(crate) fn sources(root: &Path, dir: &str, found: &mut Names) -> Result<(), String> {
    for name in entries(&root.join(dir))? {
        let path = format!("{dir}/{name}");
        if root.join(&path).is_dir() {
            sources(root, &path, found)?;
        } else if Path::new(&name).extension().is_some_and(|it| it == "rs") {
            found.insert(path);
        }
    }
    Ok(())
}

pub(crate) fn crates(root: &Path) -> Result<Names, String> {
    let mut dirs = entries(&root.join("crates"))?;
    dirs.retain(|name| root.join("crates").join(name).join("Cargo.toml").is_file());
    Ok(dirs)
}

fn start(root: &Path, word: &str) -> Result<String, String> {
    let (name, part) = word.split_once('/').unwrap_or((word, ""));
    if !crates(root)?.contains(name) {
        return Err(word.to_owned());
    }
    if name == word {
        return Ok(format!("crates/{name}/"));
    }
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/_".contains(c);
    let start = format!("crates/{name}/src/{part}");
    let mut files = Names::new();
    sources(root, &format!("crates/{name}/src"), &mut files)?;
    let is_there = files.iter().any(|file| file.starts_with(&start));
    let is_part = !part.is_empty() && part.chars().all(is_plain) && is_there;
    is_part.then_some(start).ok_or_else(|| word.to_owned())
}

/// The start of the path of all that the gates run `ci/mutants` on, or the first word that is no crate and no part of one.
pub fn judged(root: &Path) -> Result<Names, String> {
    let mut starts = Names::new();
    let mut gates = entries(&root.join(GATES))?;
    gates.retain(|name| {
        let is_gate = Path::new(name).extension().is_some_and(|it| it == "toml");
        is_gate && name.starts_with("mutants-")
    });
    for name in gates {
        let gate = toml(&root.join(GATES).join(name))?;
        let run = gate.get("run").and_then(Value::as_str).unwrap_or_default();
        let named = run.strip_prefix("ci/lavapipe ci/mutants ").ok_or(run)?;
        for word in named.split(' ') {
            starts.insert(start(root, word)?);
        }
    }
    Ok(starts)
}

pub(crate) fn ships(target: &Target) -> bool {
    !["test", "bench", "example"].contains(&&*target.kind)
}

fn has_mutants(target: &Target) -> bool {
    ships(target) && target.kind != "custom-build"
}

/// The crates and the sources that no mutant gate judges, and what ships from where `cargo-mutants` does not look.
pub fn unjudged(root: &Path) -> Result<Names, String> {
    let judged = judged(root)
        .map_err(|word| format!("a mutant gate runs what is no crate and no part: {word:?}"))?;
    let config = toml(&root.join(".gatekeeper/config.toml"))?;
    let by_file = strings(&config, "/rust/mutants/paths")?;
    let mutants = toml(&root.join(".cargo/mutants.toml"))?;
    let left_out = strings(&mutants, "/exclude_globs")?;
    let is_judged = |file: &str| {
        let in_part = judged.iter().any(|start| file.starts_with(start));
        in_part || by_file.contains(file) || left_out.contains(file)
    };
    let targets = targets(root)?;
    let all = targets.values().flatten();
    let mut open = Loaded::by(root, all.filter(|it| ships(it))).unfollowed;
    for name in crates(root)? {
        let own = format!("crates/{name}/");
        if judged.contains(&own) {
            continue;
        }
        let parts = judged.iter().map(String::as_str);
        if !parts.chain(by_file.clone()).any(|it| it.starts_with(&own)) {
            open.insert(own);
            continue;
        }
        let of_it = targets.get(&name).into_iter().flatten();
        let loaded = Loaded::by(root, of_it.filter(|it| has_mutants(it)));
        let mut files = loaded.shipped.clone();
        sources(root, &format!("{own}src"), &mut files)?;
        let is_judged_as = |file: String| loaded.shipped.contains(&file) && is_judged(&file);
        files.retain(|file| {
            let is_open = !is_judged(file) && !normal(file).is_some_and(is_judged_as);
            is_open && !loaded.leaves_unshipped(file)
        });
        open.append(&mut files);
    }
    Ok(open)
}

pub(crate) fn text(root: &Path, file: &str) -> String {
    std::fs::read_to_string(root.join(file)).unwrap_or_default()
}

fn literal(pattern: &str) -> Option<String> {
    let is_meta = |c: char| r"\.+*?()|[]{}^$".contains(c);
    let (mut plain, mut chars) = (String::new(), pattern.chars());
    while let Some(c) = chars.next() {
        plain.push(match c {
            '\\' => chars.next().filter(|c| is_meta(*c))?,
            _ if is_meta(c) => return None,
            _ => c,
        });
    }
    Some(plain)
}

fn selected(pattern: &str) -> Option<(String, Option<String>)> {
    let within = pattern.strip_prefix("(replace|in) ");
    if let Some(function) = within.and_then(|it| it.strip_suffix("( |$)")) {
        return Some((literal(function)?, None));
    }
    let mutation = literal(pattern.strip_suffix('$')?)?;
    let Some((what, function)) = mutation.rsplit_once(" in ") else {
        let (body, _) = mutation.strip_prefix("replace ")?.split_once(" with ")?;
        return Some((body.split(" -> ").next()?.to_owned(), None));
    };
    let gone = if let Some(what) = what.strip_prefix("replace ") {
        let (gone, _) = what.rsplit_once(" with ")?;
        gone.strip_prefix("match guard ").unwrap_or(gone)
    } else {
        let gone = what.strip_prefix("delete ")?;
        gone.strip_prefix("match arm ").unwrap_or(gone)
    };
    Some((function.to_owned(), Some(gone.to_owned())))
}

/// Whether an entry of `exclude_re` leaves out one function, one mutation of one or one module of proofs.
pub fn names_one_thing(root: &Path, pattern: &str) -> bool {
    let named = pattern.strip_prefix('^');
    let Some((file, chosen)) = named.and_then(|it| it.split_once(r"\.rs:.* ")) else {
        return false;
    };
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/_-".contains(c);
    if !file.starts_with("crates/") || !file.chars().all(is_plain) {
        return false;
    }
    let source = text(root, &format!("{file}.rs"));
    let within = chosen.strip_prefix("(replace|in) ");
    if let Some(module) = within.and_then(|it| it.strip_suffix("::")) {
        return inline_is_unshipped(&source, module);
    }
    selected(chosen).is_some_and(|(function, gone)| {
        let name = function.rsplit("::").next().unwrap_or(&function);
        let times = times_in_function(&source, name, gone.as_deref().unwrap_or_default());
        times.is_some_and(|times| gone.is_none() || times == 1)
    })
}

/// The entries of `.cargo/mutants.toml` that leave out more than one thing, or a file that ships.
pub fn too_wide(root: &Path) -> Result<Names, String> {
    let mutants = toml(&root.join(".cargo/mutants.toml"))?;
    let globs = strings(&mutants, "/exclude_globs")?.into_iter();
    let names = strings(&mutants, "/exclude_re")?.into_iter();
    let targets = targets(root)?;
    let loaded = Loaded::by(root, targets.values().flatten().filter(|it| ships(it)));
    let other = mutants.as_object().into_iter().flatten();
    let other = other.map(|(key, _)| key.as_str());
    let wide = globs
        .filter(|glob| !loaded.leaves_unshipped(glob))
        .chain(names.filter(|name| !names_one_thing(root, name)))
        .chain(other.filter(|key| !["exclude_globs", "exclude_re"].contains(key)));
    Ok(wide.map(str::to_owned).collect())
}

/// The sources with a `mutants::` attribute, which would leave out their own mutants.
pub fn marked(root: &Path) -> Result<Names, String> {
    let mut files = Names::new();
    for name in crates(root)? {
        sources(root, &format!("crates/{name}"), &mut files)?;
    }
    files.retain(|file| {
        let source = text(root, file);
        let tokens = tokens(&source);
        let mut threes = tokens.windows(3);
        threes.any(|three| three == ["mutants", ":", ":"])
    });
    Ok(files)
}

/// Each way in which code escapes the mutant gates without being named in `owed`, and each name there that is owed no more.
pub fn faults(root: &Path, owed: &[&str]) -> Result<Vec<String>, String> {
    let open = unjudged(root)?;
    let owed: Names = owed.iter().map(|&it| it.to_owned()).collect();
    let told = |names: Names, what: &str| -> Vec<String> {
        names.iter().map(|name| format!("{name}: {what}")).collect()
    };
    let unowed = open.difference(&owed).cloned().collect();
    let paid = owed.difference(&open).cloned().collect();
    Ok([
        told(unowed, "no mutant gate judges it"),
        told(paid, "it is owed no more, so take it off the list"),
        told(
            too_wide(root)?,
            "it leaves out more than one thing, or a file that ships",
        ),
        told(marked(root)?, "it leaves out its own mutants"),
    ]
    .concat())
}
