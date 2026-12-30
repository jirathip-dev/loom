use crate::declared::{Function, functions};
use crate::gates::{GATES, crates, entries, ships, sources, text, toml};
use crate::modules::{Loaded, Target, normal, targets};
use crate::token::tokens;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

type Names = BTreeSet<String>;

/// The crates with no laws yet; the list only gets shorter, and no crate joins it unless the owner says so.
pub const OWED: &[&str] = &["loom-physics"];

/// Where each crate's file says what holds the sources that hold no proof of their own.
pub const LISTS: &str = "ci/laws";

struct Law {
    name: String,
    file: String,
}

fn holds_all_of(run: &str, name: &str) -> bool {
    run.split("&&").any(|command| {
        let words = command.split_whitespace().collect::<Vec<_>>();
        let is_kani = words.starts_with(&["{tool:kani}", "kani"]);
        let names_it = words.windows(2).any(|two| two == ["-p", name]);
        is_kani && names_it && !words.iter().any(|it| it.starts_with("--harness"))
    })
}

fn nightly(root: &Path) -> Result<Vec<(Value, String)>, String> {
    let mut found = Vec::new();
    for name in entries(&root.join(GATES))? {
        if Path::new(&name).extension().is_none_or(|it| it != "toml") {
            continue;
        }
        let gate = toml(&root.join(GATES).join(name))?;
        if gate.get("when").is_some_and(|it| it == "nightly") && gate.get("weekday").is_none() {
            let run = gate
                .get("run")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            found.push((gate, run));
        }
    }
    Ok(found)
}

fn is_proven_nightly(gates: &[(Value, String)], name: &str) -> bool {
    let all = Value::from(format!("crates/{name}/**"));
    gates.iter().any(|(gate, run)| {
        let paths = gate.get("paths").and_then(Value::as_array);
        holds_all_of(run, name) && paths.is_some_and(|it| it.contains(&all))
    })
}

fn shipped(root: &Path, name: &str, targets: &[Target]) -> Names {
    let own = format!("crates/{name}/");
    let loaded = Loaded::by(root, targets.iter().filter(|it| ships(it)));
    let files = loaded.shipped.iter().filter_map(|file| normal(file));
    files.filter(|file| file.starts_with(&own)).collect()
}

fn laws(root: &Path, name: &str) -> Result<Vec<Law>, String> {
    let mut files = Names::new();
    sources(root, &format!("crates/{name}"), &mut files)?;
    let mut found = Vec::new();
    for file in files {
        let source = text(root, &file);
        let all = functions(&source).into_iter();
        found.extend(
            all.filter(|it| it.is_proof || it.is_property)
                .map(|it| Law {
                    name: it.name.to_owned(),
                    file: file.clone(),
                }),
        );
    }
    Ok(found)
}

fn named_in(source: &str, functions: &[Function]) -> Names {
    let tokens = tokens(source);
    let types = tokens.windows(2).filter_map(|two| match two {
        ["struct" | "enum" | "trait", name] => Some(*name),
        _ => None,
    });
    let shipped = functions.iter().filter(|it| it.ships).map(|it| it.name);
    types.chain(shipped).map(str::to_owned).collect()
}

fn holds_itself(file: &str, laws: &[Law]) -> bool {
    let inside = file.trim_end_matches(".rs").trim_end_matches("/mod");
    let is_own = |law: &Law| {
        let below = law.file.strip_prefix(inside);
        let below = below.and_then(|it| it.strip_prefix('/'));
        below.is_some_and(|it| {
            let is_proofs = it.ends_with("proofs.rs") && !it.contains('/');
            is_proofs || it == "tests.rs" || it.starts_with("tests/")
        })
    };
    laws.iter().any(|law| law.file == file || is_own(law))
}

fn table(list: &Value, key: &str) -> Result<Map<String, Value>, String> {
    match list.get(key) {
        None => Ok(Map::new()),
        Some(Value::Object(table)) => Ok(table.clone()),
        Some(_) => Err(format!("{key} is no table")),
    }
}

fn untrue(root: &Path, named: &Names, by: &Value, laws: &[Law]) -> Vec<String> {
    let by = by.as_array().map_or_default(Vec::as_slice);
    if by.is_empty() {
        return vec!["it is held by no list of proofs or properties".to_owned()];
    }
    let mut faults = Vec::new();
    for law in by {
        let mut of_it = laws.iter().filter(|it| law == it.name.as_str()).peekable();
        if of_it.peek().is_none() {
            faults.push(format!(
                "no proof and no property of its crate is called {law}"
            ));
        } else if !of_it.any(|it| {
            let source = text(root, &it.file);
            tokens(&source).iter().any(|word| named.contains(*word))
        }) {
            faults.push(format!("{law} stands in a file that names nothing of it"));
        }
    }
    faults
}

fn crate_faults(root: &Path, name: &str, targets: &[Target]) -> Result<Vec<String>, String> {
    let list = format!("{LISTS}/{name}.toml");
    let is_there = root.join(&list).is_file();
    let told = if is_there {
        toml(&root.join(&list))?
    } else {
        Value::Null
    };
    let of_list = |why| format!("{list}: {why}");
    let mut held = table(&told, "held").map_err(of_list)?;
    let mut open = table(&told, "open").map_err(of_list)?;
    let mut faults = Vec::new();
    for key in told.as_object().into_iter().flat_map(Map::keys) {
        if !["held", "open"].contains(&&**key) {
            faults.push(of_list(format!("{key} is neither held nor open")));
        }
    }
    let laws = laws(root, name)?;
    for file in shipped(root, name, targets) {
        let source = text(root, &file);
        let functions = functions(&source);
        let short = file
            .trim_start_matches(&format!("crates/{name}/"))
            .trim_start_matches("src/");
        let needs_none = !functions.iter().any(|it| it.ships);
        let (by, why) = (held.remove(short), open.remove(short));
        let what = match (by, why) {
            (None, None) if needs_none || holds_itself(&file, &laws) => continue,
            (None, None) => vec![format!("no law holds it, and {list} does not say why")],
            (Some(_), Some(_)) => vec![format!(
                "{list} says both that it is held and that it is open"
            )],
            _ if needs_none => vec![format!("it has no function to hold, so take it off {list}")],
            _ if holds_itself(&file, &laws) => {
                vec![format!("a proof beside it holds it, so take it off {list}")]
            }
            (Some(by), None) => untrue(root, &named_in(&source, &functions), &by, &laws),
            (None, Some(why)) if why.as_str().is_some_and(|it| !it.trim().is_empty()) => continue,
            (None, Some(_)) => vec![format!("{list} gives no reason for it")],
        };
        faults.extend(what.into_iter().map(|what| format!("{file}: {what}")));
    }
    let gone = held.into_iter().chain(open).map(|(file, _)| file);
    faults.extend(gone.map(|file| of_list(format!("{file} is no source of {name} that ships"))));
    Ok(faults)
}

/// Each crate that no nightly gate proves whole, each source that no law holds and no list gives a reason for, and each line of a list that is not true.
pub fn faults(root: &Path, owed: &[&str]) -> Result<Vec<String>, String> {
    let (gates, targets) = (nightly(root)?, targets(root)?);
    let mut faults = Vec::new();
    let all = crates(root)?;
    for name in &all {
        let is_proven = is_proven_nightly(&gates, name);
        if owed.contains(&&**name) {
            if is_proven || root.join(format!("{LISTS}/{name}.toml")).exists() {
                faults.push(format!("{name}: it has laws, so take it off the owed ones"));
            }
            continue;
        }
        if !is_proven {
            faults.push(format!(
                "{name}: no nightly gate runs every Kani proof of it"
            ));
        }
        let of_it = targets.get(name).map_or_default(Vec::as_slice);
        faults.extend(crate_faults(root, name, of_it)?);
    }
    let lists = root.join(LISTS);
    let lists = if lists.is_dir() {
        entries(&lists)?
    } else {
        Names::new()
    };
    let is_known = |file: &String| {
        file.strip_suffix(".toml")
            .is_some_and(|it| all.contains(it))
    };
    let unknown = lists.into_iter().filter(|file| !is_known(file));
    faults.extend(unknown.map(|file| format!("{LISTS}/{file}: there is no such crate")));
    let gone = owed.iter().filter(|name| !all.contains(**name));
    faults.extend(gone.map(|name| format!("{name}: it is owed, and there is no such crate")));
    Ok(faults)
}
