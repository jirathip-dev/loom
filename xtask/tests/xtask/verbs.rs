use crate::room::LIMIT;
use std::process::Command;

fn xtask(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn an_unknown_verb_is_refused_naming_the_verbs() {
    let out = xtask(&["nope"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("verbs: check"));
}

#[test]
fn mutant_gates_finds_no_fault_in_this_repo() {
    let out = xtask(&["mutant-gates"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn mutant_room_tells_how_many_lines_are_used_and_left_in_this_repo() {
    let out = xtask(&["mutant-room"]);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(out.status.code(), Some(0));
    let said = String::from_utf8(out.stdout).unwrap();
    let words = said.split(|c: char| !c.is_ascii_digit());
    let told: Vec<usize> = words.filter_map(|it| it.parse().ok()).collect();
    let [used, limit, left] = told[..] else {
        unreachable!("{said}")
    };
    assert_eq!((limit, left), (LIMIT, LIMIT - used));
    assert!(used > 0, "the moved tests are in there");
}

#[test]
#[cfg(unix)]
fn check_passes_the_wrappers_exit_code_on() {
    let out = xtask(&["check", "--gate", "no/such-gate"]);
    assert_eq!(out.status.code(), Some(2));
}
