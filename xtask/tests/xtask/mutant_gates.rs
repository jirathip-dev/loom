use crate::declared::UNSHIPPED;
use crate::gates::{self, JUDGED_BY_NONE_YET, faults, judged, names_one_thing};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub fn unjudged(root: &Path) -> BTreeSet<String> {
    gates::unjudged(root).unwrap()
}

fn too_wide(root: &Path) -> BTreeSet<String> {
    gates::too_wide(root).unwrap()
}

fn marked(root: &Path) -> BTreeSet<String> {
    gates::marked(root).unwrap()
}

#[test]
fn every_source_is_under_a_mutant_gate_or_owed_by_name() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    assert_eq!(faults(repo, JUDGED_BY_NONE_YET), Ok(Vec::new()));
}

#[test]
fn each_way_to_escape_the_gates_and_each_paid_debt_is_told() {
    let root = checkout("faults", RUN, "[rust.mutants]\npaths = []\n", &[APP, LOG]);
    let core = "crates/loom-core/";
    assert_eq!(faults(&root, &[core]), Ok(Vec::new()));
    leave_out(&root, &[LOG], &[]);
    write(&root, APP, "#[mutants::skip]\nfn a() {}\n");
    let told = faults(&root, &["crates/loom-app/"]).unwrap();
    let names: Vec<_> = told.iter().map(|it| it.split_once(": ").unwrap()).collect();
    let paid = "it is owed no more, so take it off the list";
    let wide = "it leaves out more than one thing, or a file that ships";
    let wanted = [
        (core, "no mutant gate judges it"),
        ("crates/loom-app/", paid),
        (LOG, wide),
        (APP, "it leaves out its own mutants"),
    ];
    assert_eq!(names, wanted);
}

pub fn checkout(case: &str, run: &str, config: &str, files: &[&str]) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mutant-gates-{case}"));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    let gate = format!("about = \"ci/mutants loom-ui\"\n{run}\n");
    write(&root, GATE, &gate);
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

pub fn write(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn leave_out(root: &Path, globs: &[&str], names: &[&str]) {
    let text = format!("exclude_globs = {globs:?}\nexclude_re = {names:?}\n");
    write(root, ".cargo/mutants.toml", &text);
}

pub const GATE: &str = ".gatekeeper/gates/mutants-app.toml";
pub const RUN: &str = r#"run = "ci/lavapipe ci/mutants loom-app""#;
const APP: &str = "crates/loom-app/src/run.rs";
pub const LOG: &str = "crates/loom-core/src/log.rs";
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
fn each_gate_of_its_own_adds_the_crates_and_the_parts_it_runs() {
    let [grain, painted, grown] =
        ["grain", "keep/painted", "grown"].map(|file| format!("crates/loom-trace/src/{file}.rs"));
    let files = [APP, LOG, &grain, &painted, &grown];
    let root = checkout("parts", RUN, "[rust.mutants]\npaths = []\n", &files);
    let backup = ".gatekeeper/gates/mutants-trace.toml.bak";
    write(&root, backup, &RUN.replace("loom-app", "loom-trace"));
    let open = |words: &str| {
        let gate = format!("run = \"ci/lavapipe ci/mutants {words}\"\n");
        write(&root, ".gatekeeper/gates/mutants-trace.toml", &gate);
        judged(&root)?;
        Ok::<_, String>(unjudged(&root))
    };
    let core = "crates/loom-core/".to_owned();
    let left = |files: &[&String]| Ok(files.iter().copied().cloned().collect());
    assert_eq!(open("loom-trace"), left(&[&core]));
    assert_eq!(open("loom-trace/grain"), left(&[&core, &grown, &painted]));
    assert_eq!(open("loom-trace/gr"), left(&[&core, &painted]));
    let two = "loom-trace/grain loom-trace/keep";
    assert_eq!(open(two), left(&[&core, &grown]));
    assert_eq!(open("loom-core loom-trace/keep/"), left(&[&grain, &grown]));
    for word in [
        "loom-trace/",
        "loom-trace/gone",
        "loom-trace/grain.rs",
        "loom-trace/../src/grain",
        "loom-trace/*",
        "loom-trace/{grain,keep}",
        "loom-gone/grain",
        "/grain",
    ] {
        assert_eq!(open(word), Err(word.to_owned()));
    }
    let trace = "crates/loom-trace/src/lib.rs";
    write(&root, trace, "#[cfg(test)]\nmod grown;\nmod grain;");
    let open = open("loom-trace/grain loom-trace/keep loom-trace/lib");
    assert_eq!(open, left(&[&core]), "a file for tests alone has no mutant");
}

#[test]
fn a_command_that_is_more_than_a_list_of_crates_is_refused() {
    let files = ["crates/loom-app/a", "crates/loom-ui/a"];
    let root = checkout("command", RUN, "", &files);
    let told = |command: &str| {
        let gate = format!("run = {command:?}\n");
        write(&root, GATE, &gate);
        judged(&root)
    };
    let start = "ci/lavapipe ci/mutants";
    let both = ["crates/loom-app/", "crates/loom-ui/"].map(str::to_owned);
    assert_eq!(told(&format!("{start} loom-app loom-ui")), Ok(both.into()));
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
        assert!(told(&format!("{start} {rest}")).is_err(), "{rest:?}");
    }
    for command in [
        "ci/mutants loom-app loom-ui",
        "true ci/lavapipe ci/mutants loom-app loom-ui",
        "# ci/lavapipe ci/mutants loom-app loom-ui",
        "ci/lavapipe ci/mutants",
    ] {
        assert!(told(command).is_err(), "{command:?}");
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
        let commented = target("bin").replace('[', "# [").replace('\n', "\n# ");
        assert!(!refused(&commented));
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
        let was = std::fs::read_to_string(root.join(file)).unwrap_or_default();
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
    let both = "#[cfg(test)]\nmod count;\n#[cfg(kani)]\nmod log;";
    write(&root, ROOT, both);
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
            r#"#[cfg_attr(a, path = "../extra.rs")] mod extra;"#,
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
        let name = format!(r"^crates/loom-app/src/run\.rs:.* {mutation}$");
        names_one_thing(&root, &name)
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
            "S",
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
    let whole = r"replace a -> \[u8; 2\] with \[0; 2\]";
    assert!(is_one(whole, "x || y || z"));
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
    let more = "exclude_globs = []\nexclude_re = []\nexamine_globs = []\n";
    write(&root, ".cargo/mutants.toml", more);
    let told = BTreeSet::from(["examine_globs".to_owned()]);
    assert_eq!(too_wide(&root), told);
}
