use crate::mutant_gates::{GATE, LOG, RUN, checkout, unjudged, write};
use crate::room::{LIMIT, ROOM, room};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const HELD: &str = "crates/loom-core/tests/core/mutants/stride.rs";
const LIB: &str = "crates/loom-core/src/lib.rs";

fn built(case: &str, files: &[(&str, &str)]) -> PathBuf {
    let config = format!("[rust.mutants]\npaths = []\n[tests]\nexclude = [{ROOM:?}]\n");
    let root = checkout(&format!("room-{case}"), RUN, &config, &[LOG, HELD]);
    for (file, text) in files {
        write(&root, file, text);
    }
    root
}

fn told(root: &Path) -> (usize, Vec<String>) {
    for args in [&["init", "--quiet"][..], &["add", "--all"]] {
        let git = Command::new("git").arg("-C").arg(root).args(args).status();
        assert!(git.unwrap().success());
    }
    room(root).unwrap()
}

#[test]
fn the_room_holds_its_limit_and_not_one_line_more() {
    let full = "a\n".repeat(LIMIT - 1);
    let root = built("limit", &[(HELD, &format!("{full}\n  \n\t\n    b\n\n"))]);
    assert_eq!(told(&root), (LIMIT, vec![]));
    write(&root, HELD, &format!("{full}b\nc\n"));
    let (lines, faults) = told(&root);
    assert_eq!((lines, faults.len()), (LIMIT + 1, 1));
    let what = "hold 7501 lines, over the limit of 7500, which only the owner raises";
    assert!(faults[0].contains(what), "{faults:?}");
}

#[test]
fn only_rust_in_a_mutants_folder_below_a_tests_folder_of_a_crate_is_counted() {
    let within = [
        "crates/loom-core/src/shape/tests/mutants/solid.rs",
        "crates/loom-core/src/tests/mutants/mod.rs",
        "crates/loom-core/tests/mutants/deep/er.rs",
        "crates/loom-app/tests/app/mutants/tests/more.rs",
    ];
    let outside = [
        "crates/loom-core/src/mutants/one.rs",
        "crates/loom-core/src/mutants/tests/one.rs",
        "crates/loom-core/mutants/one.rs",
        "crates/loom-core/src/shape/tests/mutants.rs",
        "crates/loom-core/src/shape/tests/mutants_of/one.rs",
        "crates/loom-core/src/my_tests/mutants/one.rs",
        "crates/loom-core/tests/mutants/notes.txt",
        "crates/tests/mutants/one.rs",
        "xtask/tests/mutants/one.rs",
        "tests/mutants/one.rs",
        "old/crates/loom-core/tests/mutants/one.rs",
    ];
    let slept = format!("std::thread::{}(a);\n", "sleep");
    let other = outside.map(|file| (file, &*slept));
    let root = built("where", &other);
    assert_eq!(told(&root), (0, vec![]));
    for (file, many) in within.into_iter().zip(1..) {
        write(&root, file, "a\nb\n");
        assert_eq!(told(&root), (2 * many, vec![]), "{file}");
    }
}

#[test]
fn a_test_in_the_room_that_sleeps_or_reads_the_clock_is_refused() {
    for (what, call) in [
        ("std::thread", "sleep"),
        ("tokio::time", "sleep"),
        ("std::time::Instant", "now"),
        ("SystemTime", "now"),
    ] {
        let slept = format!("{what}::{call}(a);");
        let source = format!("fn a() {{\n\n    {slept}\n}}\n");
        let (_, faults) = told(&built("sleep", &[(HELD, &source)]));
        assert_eq!(faults.len(), 1, "{slept}: {faults:?}");
        assert!(faults[0].starts_with(&format!("{HELD}:3: ")), "{faults:?}");
    }
    let awake = "fn asleep(a: Instant) { a.elapsed(); }\n";
    assert_eq!(told(&built("awake", &[(HELD, awake)])), (1, vec![]));
}

#[test]
fn the_repo_leaves_out_the_room_and_nothing_else() {
    let root = built("exclude", &[]);
    let config = |entries: &[&str]| {
        let text = format!("[tests]\nexclude = {entries:?}\n");
        write(&root, ".gatekeeper/config.toml", &text);
        told(&root).1
    };
    assert_eq!(config(&[ROOM]), [""; 0]);
    for wide in [
        "**",
        "crates/*/**/tests/**/mutants/**",
        "**/mutants/**",
        "crates/**/mutants/**",
        "crates/*/**/tests/**",
        "crates/*/**/tests/**/mutants*/**",
        "crates/loom-core/tests/core/steer.rs",
    ] {
        let faults = config(&[ROOM, wide]);
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains(&format!("names {wide:?}")), "{faults:?}");
        assert_eq!(config(&[wide]).len(), 2);
    }
    let missing = format!("[tests] exclude does not name {ROOM:?}");
    assert_eq!(config(&[]), [missing]);
    write(&root, ".gatekeeper/config.toml", "[tests]\n");
    assert!(room(&root).is_err());
}

#[test]
fn code_that_ships_from_the_room_is_refused_however_it_is_loaded() {
    let within = "crates/loom-core/src/tests/mutants/mod.rs";
    let is_told = |case: &str, files: &[(&str, &str)], file: &str| {
        let (_, faults) = told(&built(case, files));
        let wanted = format!("{file}: it ships, and a mutants folder is for tests");
        assert!(faults.is_empty() || faults == [wanted], "{faults:?}");
        !faults.is_empty()
    };
    for (case, declared, ships) in [
        ("by-name", "mod tests { mod mutants; }", true),
        (
            "feature",
            "#[cfg(feature = \"a\")] mod tests { mod mutants; }",
            true,
        ),
        ("by-path", "#[path = \"tests/mutants/mod.rs\"] mod a;", true),
        (
            "dots",
            "#[path = \"../src/tests/mutants/mod.rs\"] mod a;",
            true,
        ),
        ("test", "#[cfg(test)] mod tests { mod mutants; }", false),
        ("kani", "#[cfg(kani)] mod tests { mod mutants; }", false),
    ] {
        let files = [(LIB, declared), (within, "fn a() {}\n")];
        assert_eq!(is_told(case, &files, within), ships, "{declared}");
    }
    let manifest = "crates/loom-core/Cargo.toml";
    for (kind, ships) in [("bin", true), ("test", false)] {
        let target = format!("[[{kind}]]\nname = \"a\"\npath = \"tests/core/mutants/stride.rs\"\n");
        let package = format!("[package]\nname = \"loom-core\"\n{target}");
        let files = [(manifest, &*package), (HELD, "fn main() {}\n")];
        assert_eq!(is_told(kind, &files, HELD), ships, "{kind}");
    }
}

const ITEM: &str = "crates/loom-core/src/tests/mutants/item.rs";

#[test]
fn shipped_code_that_the_gate_cannot_follow_is_refused() {
    for (source, name) in [
        ("include!(\"tests/mutants/item.rs\");", "include"),
        ("m! { mod item; }", "item"),
        (
            "#[cfg_attr(a, path = \"tests/mutants/item.rs\")] mod item;",
            "item",
        ),
        ("mod gone;", "gone"),
    ] {
        let files = [(LIB, source), (ITEM, "fn a() {}\n")];
        let wanted = format!("{LIB}: {name}: it ships, and may load a file of a mutants folder");
        assert_eq!(told(&built("lost", &files)).1, [wanted], "{source}");
        let unshipped = format!("#[cfg(test)] mod a {{ {source} }}");
        let files = [(LIB, &*unshipped), (ITEM, "fn a() {}\n")];
        assert_eq!(told(&built("lost", &files)), (1, vec![]), "{source}");
    }
}

#[test]
fn ordinary_code_that_says_include_passes_both_guards() {
    for source in [
        "pub fn check(include: bool, ready: bool) -> bool { !(include && ready) }",
        "fn a(include: bool) { assert!(include); }",
        "fn a(include: bool) { assert!(!include, \"{include}\"); }",
        "fn a(include: bool) -> bool { matches!((include, 1), (true, _)) }",
        "fn a(include: bool) -> String { format!(\"{}\", include) }",
        "fn a(include: bool) -> u8 { include as u8 }",
        "fn a(include: bool) -> bool { if include != true { return !{ include }; } include }",
        "fn include(a: u8) -> Vec<u8> { vec![include(a)] }",
        "struct A { include: bool } fn a(b: A) { debug_assert!(b.include); }",
        "macro_rules! m { ($include:expr) => { !($include) } } fn a(include: bool) { m!(include); }",
        "const SKY: &str = include_str!(\"sky.wgsl\");",
    ] {
        let gate = RUN.replace("loom-app", "loom-core");
        let root = built("ordinary", &[(LIB, source), (GATE, &gate)]);
        assert_eq!(told(&root), (0, vec![]), "{source}");
        assert_eq!(unjudged(&root), BTreeSet::new(), "{source}");
    }
}

#[test]
#[cfg(unix)]
fn gatekeeper_leaves_out_the_rust_of_the_room_and_no_other_language() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let own = |file: &str| std::fs::read_to_string(repo.join(file)).unwrap();
    let root = built("languages", &[]);
    std::fs::remove_dir_all(root.join(".gatekeeper/gates")).unwrap();
    write(&root, ".gatekeeper/run", &own(".gatekeeper/run"));
    let config = own(".gatekeeper/config.toml");
    write(&root, ".gatekeeper/config.toml", &config);
    let folder = "crates/loom-core/src/tests/mutants";
    let slept = format!("std::thread::{}(a);\n", "sleep");
    let refused = |file: &str, source: &str| {
        write(&root, file, source);
        told(&root);
        let mut check = Command::new("sh");
        check.args([".gatekeeper/run", "check", "--gate", "core/test-sleeps"]);
        let out = check.current_dir(&root).output().unwrap();
        std::fs::remove_file(root.join(file)).unwrap();
        let said = [out.stdout, out.stderr].concat();
        let said = String::from_utf8(said).unwrap();
        assert!(said.contains("core/test-sleeps"), "{said}");
        assert_eq!(out.status.success(), !said.contains(file), "{said}");
        !out.status.success()
    };
    for file in ["item.rs", "deep/item.rs"] {
        assert!(!refused(&format!("{folder}/{file}"), &slept), "{file}");
    }
    assert!(refused("crates/loom-core/src/tests/item.rs", &slept));
    for (file, source) in [
        ("item.test.ts", "setTimeout(a);\n"),
        ("deep/item.test.tsx", "setTimeout(a);\n"),
        ("AppTests/item.swift", "usleep(a)\n"),
    ] {
        assert!(refused(&format!("{folder}/{file}"), source), "{file}");
    }
}
