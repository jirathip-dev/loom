use crate::declared::{UNSHIPPED, inline_is_unshipped, times_in_function, tokens};
use crate::modules::{Loaded, Target, normal, targets};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const JUDGED_BY_NONE_YET: [&str; 4] = [
    "crates/loom-brush/",
    "crates/loom-core/src/body/stride.rs",
    "crates/loom-physics/",
    "crates/loom-trace/",
];
const AS_JSON: &str =
    "import json, sys, tomllib; print(json.dumps(tomllib.load(open(sys.argv[1], 'rb'))))";

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn toml(file: &Path) -> Value {
    let mut python = Command::new("python3");
    let out = python.args(["-c", AS_JSON]).arg(file).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}: {said}", file.display());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn strings(list: &Value) -> BTreeSet<&str> {
    let list = list.as_array().unwrap().iter();
    list.map(|one| one.as_str().unwrap()).collect()
}

fn entries(dir: &Path) -> BTreeSet<String> {
    let all = std::fs::read_dir(dir).unwrap();
    all.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

fn sources(root: &Path, dir: &str, found: &mut BTreeSet<String>) {
    for name in entries(&root.join(dir)) {
        let path = format!("{dir}/{name}");
        if root.join(&path).is_dir() {
            sources(root, &path, found);
        } else if Path::new(&name).extension().is_some_and(|it| it == "rs") {
            found.insert(path);
        }
    }
}

fn crates(root: &Path) -> BTreeSet<String> {
    let mut dirs = entries(&root.join("crates"));
    dirs.retain(|name| root.join("crates").join(name).join("Cargo.toml").is_file());
    dirs
}

fn judged_whole(root: &Path) -> Result<BTreeSet<String>, String> {
    let gate = toml(&root.join(".gatekeeper/gates/engine-mutants.toml"));
    let run = gate["run"].as_str().unwrap();
    let named = run.strip_prefix("ci/lavapipe ci/mutants ").ok_or(run)?;
    let known = crates(root);
    let crate_only = |word: &str| known.get(word).cloned().ok_or(word.to_owned());
    named.split(' ').map(crate_only).collect()
}

fn ships(target: &Target) -> bool {
    !["test", "bench", "example"].contains(&&*target.kind)
}

fn has_mutants(target: &Target) -> bool {
    ships(target) && target.kind != "custom-build"
}

fn unjudged(root: &Path) -> BTreeSet<String> {
    let whole = judged_whole(root).expect("the gate runs ci/mutants on crates and nothing else");
    let config = toml(&root.join(".gatekeeper/config.toml"));
    let by_file = strings(&config["rust"]["mutants"]["paths"]);
    let mutants = toml(&root.join(".cargo/mutants.toml"));
    let left_out = strings(&mutants["exclude_globs"]);
    let targets = targets(root);
    let all = targets.values().flatten();
    let mut open = Loaded::by(root, all.filter(|it| ships(it))).unfollowed;
    for name in crates(root).difference(&whole) {
        let own = format!("crates/{name}/");
        if !by_file.iter().any(|file| file.starts_with(&own)) {
            open.insert(own);
            continue;
        }
        let of_it = targets.get(name).into_iter().flatten();
        let shipped = Loaded::by(root, of_it.filter(|it| has_mutants(it))).shipped;
        let mut files = shipped.clone();
        sources(root, &format!("{own}src"), &mut files);
        let is_judged = |file: &str| by_file.contains(file) || left_out.contains(file);
        let is_judged_as = |file: String| shipped.contains(&file) && is_judged(&file);
        files.retain(|file| !is_judged(file) && !normal(file).is_some_and(is_judged_as));
        open.append(&mut files);
    }
    open
}

fn text(root: &Path, file: &str) -> String {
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

fn names_one_thing(root: &Path, pattern: &str) -> bool {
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

fn too_wide(root: &Path) -> BTreeSet<String> {
    let mutants = toml(&root.join(".cargo/mutants.toml"));
    let globs = strings(&mutants["exclude_globs"]).into_iter();
    let names = strings(&mutants["exclude_re"]).into_iter();
    let targets = targets(root);
    let loaded = Loaded::by(root, targets.values().flatten().filter(|it| ships(it)));
    let other = mutants.as_object().unwrap().keys().map(String::as_str);
    globs
        .filter(|glob| !loaded.leaves_unshipped(glob))
        .chain(names.filter(|name| !names_one_thing(root, name)))
        .chain(other.filter(|key| !["exclude_globs", "exclude_re"].contains(key)))
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_source_is_under_a_mutant_gate_or_owed_by_name() {
    let owed = JUDGED_BY_NONE_YET.map(str::to_owned).into();
    assert_eq!(
        unjudged(repo()),
        owed,
        "put new code under a mutant gate; the list of what is owed only gets shorter"
    );
}

fn marked(root: &Path) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for name in crates(root) {
        sources(root, &format!("crates/{name}"), &mut files);
    }
    files.retain(|file| {
        let source = text(root, file);
        let tokens = tokens(&source);
        tokens
            .windows(3)
            .any(|three| three == ["mutants", ":", ":"])
    });
    files
}

#[test]
fn no_source_leaves_itself_out() {
    assert_eq!(marked(repo()), BTreeSet::new());
}

#[test]
fn what_is_left_out_is_named_by_its_path_and_ships_in_no_build() {
    assert_eq!(too_wide(repo()), BTreeSet::new());
}

fn checkout(case: &str, run: &str, config: &str, files: &[&str]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mutant-gates-{case}"));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    let gate = format!("about = \"ci/mutants loom-ui\"\n{run}\n");
    write(&root, ".gatekeeper/gates/engine-mutants.toml", &gate);
    write(&root, ".gatekeeper/config.toml", config);
    leave_out(&root, &[], &[]);
    let mut members = BTreeSet::new();
    for file in files {
        let name = file.split('/').nth(1).unwrap();
        package(&root, name, "");
        write(&root, file, "");
        members.insert(format!("crates/{name}"));
    }
    let members = Vec::from_iter(members);
    let workspace = format!("[workspace]\nresolver = \"3\"\nmembers = {members:?}\n");
    write(&root, "Cargo.toml", &workspace);
    root
}

fn package(root: &Path, name: &str, targets: &str) {
    let unshipped = "[[test]]\nname = \"t\"\npath = \"t.rs\"\n";
    let text = format!("[package]\nname = {name:?}\n{unshipped}{targets}");
    write(root, &format!("crates/{name}/Cargo.toml"), &text);
}

fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn leave_out(root: &Path, globs: &[&str], names: &[&str]) {
    let text = format!("exclude_globs = {globs:?}\nexclude_re = {names:?}\n");
    write(root, ".cargo/mutants.toml", &text);
}

const RUN: &str = r#"run = "ci/lavapipe ci/mutants loom-app""#;
const APP: &str = "crates/loom-app/src/run.rs";
const LOG: &str = "crates/loom-core/src/log.rs";
const NAV: &str = "crates/loom-core/src/nav.rs";

#[test]
fn only_an_entry_the_gate_reads_puts_a_file_under_it() {
    let judged = |case: &str, config: &str| {
        let root = checkout(case, RUN, config, &[APP, LOG, NAV]);
        unjudged(&root).is_empty()
    };
    let listed = |entries: &str| format!("[rust.mutants]\npaths = [\n  \"{LOG}\",\n{entries}\n]\n");
    assert!(judged("listed", &listed(&format!("  \"{NAV}\","))));
    assert!(judged("one-line", &listed(&format!("'{NAV}' # \"]\""))));
    for (case, entries) in [
        ("missing", String::new()),
        ("commented", format!("  # \"{NAV}\",")),
        ("commented-at-the-end", format!("  # was \"{NAV}\"")),
        ("longer", format!("  \"{NAV}.bak\",")),
        ("within", format!("  \"old/{NAV}\",")),
        ("quoted", format!("  '\"{NAV}\"',")),
    ] {
        assert!(!judged(case, &listed(&entries)), "{case}");
    }
    let elsewhere = format!("\n[rust.proptest]\npaths = [\"{NAV}\"]\n");
    assert!(!judged("elsewhere", &(listed("") + &elsewhere)));
}

#[test]
fn only_a_crate_the_gate_runs_is_under_it_whole() {
    let config = format!("[rust.mutants]\npaths = [\"{LOG}\"]\n");
    let old = "crates/loom-app-old/src/run.rs";
    let files = [LOG, APP, old];
    let open = |case: &str, run: &str| unjudged(&checkout(case, run, &config, &files));
    let only = |name: &str| BTreeSet::from([format!("crates/{name}/")]);
    assert_eq!(open("run", RUN), only("loom-app-old"));
    let other = r#"run = "ci/lavapipe ci/mutants loom-app-old""#;
    assert_eq!(open("other", other), only("loom-app"));
    let commented = format!("{other} # loom-app");
    assert_eq!(open("run-commented", &commented), only("loom-app"));
    let was = format!("# {RUN}\n{other}");
    assert_eq!(open("run-was", &was), only("loom-app"));
    let both = r#"run = "ci/lavapipe ci/mutants loom-app-old loom-app""#;
    assert_eq!(open("both", both), BTreeSet::new());
}

#[test]
fn a_command_that_is_more_than_a_list_of_crates_is_refused() {
    let root = checkout(
        "command",
        RUN,
        "",
        &["crates/loom-app/a", "crates/loom-ui/a"],
    );
    let judged = |command: &str| {
        let gate = format!("run = {command:?}\n");
        write(&root, ".gatekeeper/gates/engine-mutants.toml", &gate);
        judged_whole(&root)
    };
    let start = "ci/lavapipe ci/mutants";
    let both = ["loom-app", "loom-ui"].map(str::to_owned);
    assert_eq!(
        judged(&format!("{start} loom-app loom-ui")),
        Ok(both.into())
    );
    for rest in [
        "loom-app # loom-ui",
        "loom-app #loom-ui",
        "loom-app; echo loom-ui",
        "loom-app ; loom-ui",
        "loom-app && true loom-ui",
        "loom-app || true loom-ui",
        "loom-app | cat loom-ui",
        "loom-app & loom-ui",
        "loom-app > loom-ui",
        "loom-app\nloom-ui",
        "loom-app \n loom-ui",
        "loom-app\tloom-ui",
        "loom-app  loom-ui",
        "loom-app \\\nloom-ui",
        "loom-app $(true loom-ui )",
        "loom-app ` loom-ui `",
        "loom-app ' loom-ui '",
        "loom-app \" loom-ui \"",
        "loom-app {loom-ui}",
        "loom-app loom-u?",
        "loom-app loom-gone",
        "loom-app --only loom-ui",
        "loom-app --only=x loom-ui",
        "--jobs 1 loom-app loom-ui",
        "-h loom-app loom-ui",
        "loom-app loom-ui ",
        "",
    ] {
        assert!(judged(&format!("{start} {rest}")).is_err(), "{rest:?}");
    }
    for command in [
        "ci/mutants loom-app loom-ui",
        "true ci/lavapipe ci/mutants loom-app loom-ui",
        "# ci/lavapipe ci/mutants loom-app loom-ui",
        "ci/lavapipe ci/mutants",
    ] {
        assert!(judged(command).is_err(), "{command:?}");
    }
}

#[test]
fn a_file_is_left_out_by_its_whole_path_and_not_by_how_its_name_ends() {
    let config = format!("[rust.mutants]\npaths = [\"{LOG}\"]\n");
    let left_out = [
        "crates/loom-core/src/log/proofs.rs",
        "crates/loom-core/src/small_map.rs",
        "crates/loom-core/src/steer/tests.rs",
    ];
    let ship = [
        "crates/loom-core/src/contests.rs",
        "crates/loom-core/src/lib.rs",
        "crates/loom-core/src/log/small_map.rs",
        "crates/loom-core/src/oversteer/tests.rs",
        "crates/loom-core/src/proofs.rs",
        "crates/loom-core/src/tests.rs",
        "crates/loom-core/src/waterproofs.rs",
    ];
    let files = [&[APP, LOG][..], &left_out, &ship].concat();
    let root = checkout("left-out", RUN, &config, &files);
    leave_out(&root, &left_out, &[]);
    assert_eq!(unjudged(&root), ship.map(str::to_owned).into());
}

#[test]
fn a_file_that_ships_is_left_out_by_no_glob() {
    let core = "crates/loom-core/src/small_map.rs";
    let film = "crates/loom-film/src/small_map.rs";
    let root = checkout("globs", RUN, "", &[core, film]);
    let kani = "mod log;\n#[cfg(kani)]\nmod small_map;\n";
    write(&root, "crates/loom-core/src/lib.rs", kani);
    let refused = |glob: &str| {
        leave_out(&root, &[glob], &[]);
        too_wide(&root) == BTreeSet::from([glob.to_owned()])
    };
    assert!(!refused(core));
    let film_root = "crates/loom-film/src/lib.rs";
    for ships in [
        "",
        "mod small_map;\n",
        "mod log;\nmod small_map;\n",
        "pub mod small_map;\n",
        "#[cfg(kani)]\nmod log;\nmod small_map;\n",
        "#[cfg(not(kani))]\nmod small_map;\n",
        "#[cfg(any(kani, unix))]\nmod small_map;\n",
        "#[cfg(kani)]\nmod small_map;\n#[cfg(not(kani))]\nmod small_map;\n",
        "#[cfg(kani)]\nmod old_small_map;\n",
        "#[cfg(kani)]\nmod small_map;\n#[cfg(not(kani))]\npub mod small_map; // also available to callers\n",
        "#[cfg(kani)]\nmod small_map;\n#[cfg(not(kani))]\npub mod small_map; /* also */\n",
    ] {
        write(&root, film_root, ships);
        assert!(refused(film), "{ships:?}");
        assert!(!refused(core), "{ships:?}");
    }
    for cfg in UNSHIPPED {
        write(&root, film_root, &format!("#[{cfg}]\nmod small_map;\n"));
        assert!(!refused(film), "{cfg}");
    }
    for glob in [
        "**/small_map.rs",
        "small_map.rs",
        "small_map",
        "crates/*/src/small_map.rs",
        "crates/loom-{core,film}/src/small_map.rs",
        "crates/loom-core/src/*.rs",
        "crates/loom-core/src/small_ma?.rs",
        "crates/loom-core/src/[s]mall_map.rs",
        "crates/loom-core/**",
        "loom-core/src/small_map.rs",
    ] {
        assert!(refused(glob), "{glob}");
    }
}

const ROOT: &str = "crates/loom-core/src/lib.rs";
const COUNT: &str = "crates/loom-core/src/count.rs";

const FILM: &str = "crates/loom-film/src/lib.rs";

fn with_count_left_out(case: &str) -> PathBuf {
    let root = checkout(case, RUN, "", &[ROOT, COUNT, LOG, FILM]);
    leave_out(&root, &[COUNT], &[]);
    write(&root, ROOT, "#[cfg(test)]\nmod count;");
    assert_eq!(too_wide(&root), BTreeSet::new());
    root
}

fn is_refused(root: &Path) -> bool {
    let found = too_wide(root);
    assert!(found.is_empty() || found == BTreeSet::from([COUNT.to_owned()]));
    !found.is_empty()
}

#[test]
fn a_file_that_a_target_ships_is_left_out_by_no_glob() {
    let root = with_count_left_out("target-ships");
    let refused = |targets: &str| {
        package(&root, "loom-core", targets);
        is_refused(&root)
    };
    for path in [
        "'src/count.rs'",
        "\"src/count.rs\"",
        "\"src/../src/count.rs\"",
        "\"src/c\\u006funt.rs\"",
    ] {
        let target = |kind: &str| format!("[[{kind}]]\nname = 'a'\npath = {path}\n");
        assert!(refused(&target("bin")), "{path}");
        let inline = format!("bin = [{{name='a',path={path}}}]\n[package]\nname='loom-core'\n");
        write(&root, "crates/loom-core/Cargo.toml", &inline);
        assert!(is_refused(&root), "{path}");
        assert!(!refused(&target("example")), "{path}");
        assert!(!refused(
            &target("bin").replace('[', "# [").replace('\n', "\n# ")
        ));
    }
    let unrelated = "[package.metadata.a]\npath = \"src/count.rs\"\n";
    assert!(!refused(unrelated));
    let make = "#[path = \"src/count.rs\"]\nmod count;";
    write(&root, "crates/loom-core/make.rs", make);
    assert!(!refused(""));
    let build = "[package]\nname = \"loom-core\"\nbuild = \"make.rs\"\n";
    write(&root, "crates/loom-core/Cargo.toml", build);
    assert!(is_refused(&root));
}

#[test]
fn a_file_that_another_module_ships_is_left_out_by_no_glob() {
    let root = with_count_left_out("module-ships");
    let refused = |file: &str, source: &str| {
        let was = text(&root, file);
        write(&root, file, &format!("{was}\n{source}"));
        let refused = is_refused(&root);
        write(&root, file, &was);
        refused
    };
    write(&root, ROOT, "#[cfg(test)]\nmod count;\nmod log;");
    write(&root, "crates/loom-core/src/log/count.rs", "");
    write(&root, "crates/loom-film/src/count.rs", "");
    for path in ["\"count.rs\"", "r\"count.rs\"", "r#\"../src/count.rs\"#"] {
        let loads = format!("#[path = {path}]\nmod a;");
        assert!(refused(LOG, &loads), "{path}");
        assert!(!refused(FILM, &loads), "{path}");
        assert!(!refused(LOG, &format!("#[cfg(test)]\n{loads}")), "{path}");
        assert!(!refused(LOG, &format!("/* {loads} */")), "{path}");
    }
    let from_film = "#[path = \"../../loom-core/src/count.rs\"]\nmod a;";
    assert!(refused(FILM, from_film));
    for unrelated in [
        "// See \"count.rs\" for the harness.",
        "const A: &str = \"src/count.rs\";",
        "mod count;",
        "mod inner { #[path = \"../count.rs\"] mod a; }",
    ] {
        assert!(!refused(LOG, unrelated), "{unrelated}");
    }
    write(
        &root,
        ROOT,
        "#[cfg(test)]\nmod count;\n#[cfg(kani)]\nmod log;",
    );
    assert!(!refused(LOG, "#[path = \"count.rs\"]\nmod a;"));
}

const EXTRA: &str = "crates/loom-core/extra.rs";
const EXTRA_AS_LISTED: &str = "crates/loom-core/src/../extra.rs";

fn owed(root: &Path, listed: &[&str]) -> Vec<String> {
    let config = format!("[rust.mutants]\npaths = {listed:?}\n");
    write(root, ".gatekeeper/config.toml", &config);
    unjudged(root).into_iter().collect()
}

#[test]
fn code_that_ships_from_outside_src_is_owed_too() {
    let root = checkout("outside", RUN, "", &[APP, ROOT, EXTRA]);
    let open = |source: &str, listed: &[&str]| {
        write(&root, ROOT, source);
        owed(&root, &[&[ROOT][..], listed].concat())
    };
    let outside = "#[path = \"../extra.rs\"]\npub mod extra;";
    assert_eq!(open(outside, &[]), [EXTRA_AS_LISTED]);
    assert_eq!(open(outside, &[EXTRA_AS_LISTED]), [""; 0]);
    assert_eq!(open(outside, &[EXTRA]), [EXTRA_AS_LISTED]);
    let twice = "mod log;\n#[path = \"../src/log.rs\"]\nmod b;";
    write(&root, LOG, "");
    assert_eq!(open(twice, &[LOG]), [""; 0]);
    std::fs::remove_file(root.join(LOG)).unwrap();
    let unshipped = format!("#[cfg(test)]\n{outside}");
    assert_eq!(open(&unshipped, &[]), [""; 0]);
    assert_eq!(open(&format!("/* {outside} */"), &[]), [""; 0]);
    let inline = "mod a { #[path = \"../../extra.rs\"] mod extra; }";
    let listed = "crates/loom-core/src/a/../../extra.rs";
    assert_eq!(open(inline, &[]), [listed]);
    write(&root, EXTRA, "#[path = \"more/deep.rs\"]\nmod deep;");
    write(&root, "crates/loom-core/more/deep.rs", "");
    let deep = "crates/loom-core/src/../more/deep.rs";
    assert_eq!(open(outside, &[EXTRA_AS_LISTED]), [deep]);
    let other = "#[path = \"../../loom-app/src/run.rs\"]\nmod run;";
    let listed = "crates/loom-core/src/../../loom-app/src/run.rs";
    assert_eq!(open(other, &[]), [listed]);
}

#[test]
fn every_target_that_ships_is_owed_wherever_its_file_is() {
    let root = checkout("targets", RUN, "", &[APP, ROOT, EXTRA]);
    write(&root, EXTRA, "mod deep;");
    write(&root, "crates/loom-core/deep.rs", "");
    let deep = "crates/loom-core/deep.rs";
    for (kind, open) in [
        ("[bin]", &[deep, EXTRA][..]),
        ("[example]", &[]),
        ("[bench]", &[]),
        ("[test]", &[]),
    ] {
        let target = format!("[{kind}]\nname = 'a'\npath = 'extra.rs'\n");
        package(&root, "loom-core", &target);
        assert_eq!(owed(&root, &[ROOT]), open, "{kind}");
    }
}

#[test]
fn code_that_ships_where_cargo_mutants_does_not_look_is_refused() {
    let deep = "crates/loom-core/deep.rs";
    let sources = [APP, ROOT, EXTRA, deep, "crates/loom-core/src/extra.rs"];
    let root = checkout("unfollowed", RUN, "", &sources);
    let listed = [&sources[1..], &[EXTRA_AS_LISTED]].concat();
    write(&root, EXTRA, "");
    let open = |source: &str| {
        write(&root, ROOT, source);
        owed(&root, &listed)
    };
    assert_eq!(open("mod extra;"), [""; 0]);
    for (source, name) in [
        ("include!(\"../extra.rs\");", "include"),
        (
            "#[cfg_attr(unix, path = \"../extra.rs\")] mod extra;",
            "extra",
        ),
        ("macro_rules! m { () => { mod extra; } }", "extra"),
        ("m! { mod extra; }", "extra"),
        ("#[path = concat!(\"a\")] mod extra;", "extra"),
        ("#[path = \"/extra.rs\"] mod extra;", "extra"),
        ("#[path = \"../../../../extra.rs\"] mod extra;", "extra"),
        ("mod gone;", "gone"),
    ] {
        assert_eq!(open(source), [format!("{ROOT}: {name}")], "{source}");
        assert_eq!(open(&format!("#[cfg(test)] mod a {{ {source} }}")), [""; 0]);
        write(&root, ROOT, "");
        write(&root, "crates/loom-app/src/lib.rs", source);
        let own = format!("crates/loom-app/src/lib.rs: {name}");
        assert_eq!(owed(&root, &listed), [own], "{source}");
        write(&root, "crates/loom-app/src/lib.rs", "");
    }
    write(&root, EXTRA, "mod deep;");
    let outside = open("#[path = \"../extra.rs\"] mod extra;");
    assert_eq!(outside, [format!("{EXTRA_AS_LISTED}: deep")]);
}

#[test]
fn a_file_that_is_no_source_of_a_crate_is_owed_nothing() {
    let config = format!("[rust.mutants]\npaths = [\"{LOG}\"]\n");
    let root = checkout("unrelated", RUN, &config, &[APP, LOG]);
    for file in [
        "crates/.DS_Store",
        "crates/README.md",
        "crates/.idea/Cargo.toml",
        "crates/notes/src/lib.rs",
        "crates/loom-core/src/.DS_Store",
        "crates/loom-core/src/._log.rs",
        "crates/loom-core/src/.old/log.rs",
        "crates/loom-core/src/README.md",
        "crates/loom-core/src/log.rs.orig",
        "crates/loom-core/src/rs",
        "crates/loom-core/src/shaders/sky.wgsl",
    ] {
        write(&root, file, "");
    }
    assert_eq!(unjudged(&root), BTreeSet::new());
    write(&root, NAV, "");
    write(&root, "crates/loom-new/Cargo.toml", "");
    let new = [NAV, "crates/loom-new/"].map(str::to_owned);
    assert_eq!(unjudged(&root), new.into());
}

#[test]
fn a_source_that_leaves_out_its_own_mutants_is_found() {
    let root = checkout("marked", RUN, "", &[APP, LOG]);
    write(&root, LOG, "// mutants::skip\nfn a() {}\n");
    assert_eq!(marked(&root), BTreeSet::new());
    for mark in [
        "#[mutants::skip]",
        "#[cfg_attr(any(), mutants :: skip)]",
        "#[mutants::exclude_re(\"a\")]",
    ] {
        write(&root, LOG, &format!("{mark}\nfn a() {{}}\n"));
        assert_eq!(marked(&root), BTreeSet::from([LOG.to_owned()]), "{mark}");
    }
}

const RUN_RS: &str = "fn scale() { a || b }
const fn open() {}
impl<G> App<G> { fn poll(&self) { match a { Key { event, .. } => {} } } }
#[cfg(kani)]
mod proofs {}
#[cfg(not(kani))]
mod shipped {} // fn gone() {}
";

#[test]
fn a_name_leaves_out_one_function_or_one_mutation_of_one_file() {
    let root = checkout("names", RUN, "", &[APP, "crates/loom-app/src/pads.rs"]);
    write(&root, APP, RUN_RS);
    let refused = |name: &str| !names_one_thing(&root, name);
    for selected in [
        "(replace|in) scale( |$)",
        "(replace|in) App<G>::poll( |$)",
        "(replace|in) <impl Pads for App<G, '_>>::poll( |$)",
        "(replace|in) proofs::",
        r"replace \|\| with && in scale$",
        r"delete match arm Key\{event, \.\.\} in App<G>::poll$",
        r"replace open -> \(u32, u32\) with \(0, 1\)$",
        r"replace scale with \(\)$",
    ] {
        let name = format!(r"^crates/loom-app/src/run\.rs:.* {selected}");
        assert!(!refused(&name), "{name}");
        for file in [
            r"crates/loom-app/src/run\.rs:.*",
            r"^loom-app/src/run\.rs:.*",
            r"^crates/.*/run\.rs:.*",
            r"^crates/loom-app/src/[r]un\.rs:.*",
            r"^crates/loom-app/src/(run|pads)\.rs:.*",
            r"^crates/loom-app/src/run.rs:.*",
            r"^crates/loom-app/src/pads\.rs:.*",
            r"^crates/loom-app/src/gone\.rs:.*",
        ] {
            let name = format!("{file} {selected}");
            assert!(refused(&name), "{name}");
        }
        for wider in [
            format!("{name}|replace .* in Raw::"),
            format!("{name}[(]|replace .* in Raw::"),
            format!("{name}|"),
            format!("(?i){name}"),
        ] {
            assert!(refused(&wider), "{wider}");
        }
    }
}

#[test]
fn a_mutation_is_left_out_only_while_it_has_one_place() {
    let root = checkout("sites", RUN, "", &[APP]);
    let is_one = |mutation: &str, body: &str| {
        let source = format!("fn b() {{ x || y; -x; x == y }}\nfn a() -> [u8; 2] {{ {body} }}\n");
        write(&root, APP, &source);
        names_one_thing(
            &root,
            &format!(r"^crates/loom-app/src/run\.rs:.* {mutation}$"),
        )
    };
    for (mutation, one, none) in [
        (r"replace \|\| with && in a", "x || y", "x | y"),
        ("replace == with != in a", "x == y", "x >= y"),
        ("replace < with > in a", "x < y", "x <= y; x << y"),
        ("replace & with \\| in a", "x & y", "x && y; x &= y"),
        ("delete - in a", "-x", "|x| -> u8 { x }; x -= y"),
        ("delete ! in a", "!x", "x != y"),
        (
            r"replace match guard x == s\.y with true in a",
            "z if x == s.y => 1",
            "z if x == s.z => 1",
        ),
        (
            r"delete match arm K::A\{b, \.\.\} in a",
            "K::A { b, .. } => 1,",
            "K::A { c, .. } => 1,",
        ),
        (
            r"delete field b from struct S expression in a",
            "S { b: 1 }",
            "S { b: 1 }",
        ),
    ] {
        let is_known = !mutation.contains("field");
        assert_eq!(is_one(mutation, one), is_known, "{mutation}: {one}");
        let hidden = format!("/* {one} */ \"{one}\"; {one}");
        assert_eq!(is_one(mutation, &hidden), is_known, "{mutation}: {hidden}");
        for body in [
            none,
            "",
            &format!("{one}; {one}"),
            &format!("{one}; if z {{ {one} }}"),
        ] {
            assert!(!is_one(mutation, body), "{mutation}: {body}");
        }
    }
    let or = r"replace \|\| with && in a";
    assert!(!is_one(or, "x || y || z"));
    assert!(!is_one(or, "x || y } fn a() { x || z"));
    assert!(is_one(
        r"replace a -> \[u8; 2\] with \[0; 2\]",
        "x || y || z"
    ));
}

const WIDER: &[&str] = &[
    "",
    ":",
    ":.*",
    ":.* ",
    ":.* $",
    ":.*[(]|replace .* in Raw::",
    ":.*[)]|replace .* in Raw::",
    r":.*[\](]|replace .* in Raw::",
    ":.*(replace|in) ",
    ":.*replace scale",
    ":.* replace scale",
    ":.* replace ",
    ":.* replace .* with",
    ":.* in ",
    ":.* in scale$",
    ":.*  in scale$",
    ":.* (replace|in) ( |$)",
    ":.* (replace|in) .*( |$)",
    ":.* (replace|in) .*::poll( |$)",
    ":.* (replace|in) App<.*>::poll( |$)",
    r":.* (replace|in) \w+( |$)",
    r":.* (replace|in) \S*scale( |$)",
    ":.* (replace|in) [a-z]+( |$)",
    ":.* (replace|in) [(]|scale( |$)",
    ":.* (replace|in) scale|in open( |$)",
    ":.* (replace|in) (scale|open)( |$)",
    ":.* (replace|in) sc.le( |$)",
    ":.* (replace|in) scale?( |$)",
    ":.* (replace|in) scale{0}( |$)",
    ":.* (replace|in) scale::( |$)",
    ":.* (replace|in) sca( |$)",
    ":.* (replace|in) App( |$)",
    ":.* (replace|in) gone( |$)",
    ":.* (replace|in) ::",
    ":.* (replace|in) App::",
    ":.* (replace|in) .*::",
    ":.* (replace|in) shipped::",
    ":.* (replace|in) proofs|shipped::",
    ":.* replace .* in scale$",
    ":.* replace || with && in scale$",
    r":.* \|\| with && in scale$",
    r":.* replace \|\| with && in .*$",
    r":.* replace \|\| with && in gone$",
    r":.* replace \|\| with &&$",
    ":.* replace scale with .*$",
    ":.* replace gone with 0$",
    r":.* replace scale with \(\)",
    r":.* replace scale with \",
];

#[test]
fn a_name_that_could_leave_out_more_is_refused() {
    let root = checkout("wider", RUN, "", &[APP]);
    write(&root, APP, RUN_RS);
    for rest in WIDER {
        let name = format!(r"^crates/loom-app/src/run\.rs{rest}");
        assert!(!names_one_thing(&root, &name), "{name}");
    }
    let whole = r"^crates/loom-app/src/run\.rs:.*";
    let one = format!("{whole} (replace|in) scale( |$)");
    leave_out(&root, &[], &[&one, whole]);
    assert_eq!(too_wide(&root), BTreeSet::from([whole.to_owned()]));
    write(
        &root,
        ".cargo/mutants.toml",
        "exclude_globs = []\nexclude_re = []\nexamine_globs = []\n",
    );
    assert_eq!(
        too_wide(&root),
        BTreeSet::from(["examine_globs".to_owned()])
    );
}
