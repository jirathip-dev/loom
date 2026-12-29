use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn done(command: &mut Command) -> Output {
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{command:?}: {said}");
    out
}

fn checkout(case: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(case);
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(root.join("ci")).unwrap();
    let own = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = own.join("tests/fixtures/mutants/.");
    done(Command::new("cp").arg("-R").args([&fixture, &root]));
    std::fs::copy(own.join("../ci/mutants"), root.join("ci/mutants")).unwrap();
    done(Command::new("git").args(["init", "--quiet"]).arg(&root));
    root
}

fn judged(root: &Path) -> (Option<i32>, String) {
    let path = std::env::var("PATH").unwrap();
    let out = Command::new(root.join("ci/mutants"))
        .arg("same")
        .env("PATH", format!("{}:{path}", root.join("bin").display()))
        .output()
        .unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    (out.status.code(), said)
}

#[test]
fn every_target_that_shares_a_name_has_its_mutants_judged_and_its_tests_met() {
    let (code, said) = judged(&checkout("mutants"));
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
fn a_target_that_does_not_build_is_an_error_and_not_code_left_out() {
    let root = checkout("mutants-broken");
    let tool = root.join("crates/same/tool.rs");
    std::fs::write(&tool, "fn main() {\n    gone();\n}\n").unwrap();
    let list = root.join("bin/listed.json");
    let listed = std::fs::read_to_string(&list).unwrap();
    let kept = listed.lines().filter(|line| !line.contains("tool.rs"));
    std::fs::write(&list, kept.collect::<Vec<_>>().join("\n")).unwrap();
    let (code, said) = judged(&root);
    assert!(
        said.contains("cannot tell which functions are built"),
        "{said}"
    );
    assert!(said.contains("cannot find function `gone`"), "{said}");
    assert_eq!(code, Some(1));
}
