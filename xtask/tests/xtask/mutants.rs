use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn done(command: &mut Command) -> Output {
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{command:?}: {said}");
    out
}

pub fn checkout(case: &str, what: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(case);
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(root.join("ci")).unwrap();
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = own.join(format!("tests/fixtures/{what}/."));
    done(Command::new("cp").arg("-R").args([&fixture, &root]));
    let script = format!("ci/{what}");
    std::fs::copy(own.join("..").join(&script), root.join(&script)).unwrap();
    done(Command::new("git").args(["init", "--quiet"]).arg(&root));
    root
}

fn judged(root: &Path, what: &str) -> (Option<i32>, String) {
    let path = std::env::var("PATH").unwrap();
    let out = Command::new(root.join("ci/mutants"))
        .arg(what)
        .env("PATH", format!("{}:{path}", root.join("bin").display()))
        .output()
        .unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    (out.status.code(), said)
}

#[test]
fn every_target_that_shares_a_name_has_its_mutants_judged_and_its_tests_met() {
    let (code, said) = judged(&checkout("mutants", "mutants"), "same");
    let alive = |line: &&str| line.starts_with("alive") || line.starts_with("unreached");
    let alive: BTreeSet<&str> = said.lines().filter(alive).collect();
    let by_none = [
        "alive     crates/same/src/lib.rs:10:26: delete -",
        "unreached crates/same/src/main.rs:9:5: replace main with ()",
        "unreached crates/same/src/main.rs:18:5: delete - in unmet",
        "unreached crates/same/src/main.rs:18:5: replace unmet -> i32 with 0",
        "unreached crates/same/tool.rs:4:5: replace main with ()",
        "unreached crates/same/tool.rs:8:5: delete - in unmet",
        "unreached crates/same/tool.rs:8:5: replace unmet -> i32 with 0",
    ];
    assert_eq!(alive, by_none.into(), "{said}");
    assert!(
        said.contains("4 of them are in code this build leaves out"),
        "{said}"
    );
    assert!(
        said.contains("13 judged together and 6 alone: 7 alive"),
        "{said}"
    );
    assert_eq!(code, Some(1));
}

#[test]
fn a_part_of_a_crate_is_judged_alone_and_one_that_is_not_there_is_an_error() {
    let root = checkout("mutants-part", "mutants");
    let (code, said) = judged(&root, "same/main");
    let wanted = [
        "8 mutants in 4 functions",
        "2 of them are in code this build leaves out",
        "5 judged together and 1 alone: 3 alive",
    ];
    assert!(wanted.iter().all(|line| said.contains(line)), "{said}");
    assert_eq!(code, Some(1));
    let own = root.join("target/mutants/same/tree/crates/same");
    let git = |args: &[&str]| done(Command::new("git").arg("-C").arg(&own).args(args)).stdout;
    assert_eq!(git(&["rev-parse", "--show-prefix"]), b"crates/same/\n");
    git(&["rev-parse", "HEAD"]);
    std::fs::write(root.join("crates/same/src/empty.rs"), "").unwrap();
    let (code, said) = judged(&root, "same/empty");
    assert!(said.contains("0 mutants in 0 functions"), "{said}");
    assert_eq!(code, Some(0));
    std::fs::write(root.join("crates/same/src/notes.txt"), "").unwrap();
    for part in [
        "",
        "gone",
        "mai?",
        "[m]ain",
        "notes",
        "main.rs",
        "../src/main",
    ] {
        let none = format!("no source is at crates/same/src/{part}\n");
        assert_eq!(judged(&root, &format!("same/{part}")), (Some(1), none));
    }
    for name in ["", "gone", "sam?", ".."] {
        let none = format!("no crate is at crates/{name}\n");
        assert_eq!(judged(&root, &format!("{name}/main")), (Some(1), none));
    }
}

#[test]
fn a_target_that_does_not_build_is_an_error_and_not_code_left_out() {
    let root = checkout("mutants-broken", "mutants");
    let tool = root.join("crates/same/tool.rs");
    std::fs::write(&tool, "fn main() {\n    gone();\n}\n").unwrap();
    let list = root.join("bin/listed.json");
    let listed = std::fs::read_to_string(&list).unwrap();
    let kept = listed.lines().filter(|line| !line.contains("tool.rs"));
    std::fs::write(&list, kept.collect::<Vec<_>>().join("\n")).unwrap();
    let (code, said) = judged(&root, "same");
    assert!(
        said.contains("cannot tell which functions are built"),
        "{said}"
    );
    assert!(said.contains("cannot find function `gone`"), "{said}");
    assert_eq!(code, Some(1));
}
