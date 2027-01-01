use std::path::{Path, PathBuf};
use std::process::Command;

const REAL: &str = include_str!("../../../.github/workflows/pr-linux.yml");
const HISTORY: &str = r#"
git init --quiet --initial-branch staging .
mkdir .gatekeeper
echo 'echo "$@" >asked' >.gatekeeper/run
chmod +x .gatekeeper/run
git add .gatekeeper
commit() { git commit --quiet --allow-empty --message "$1"; git tag "$1"; }
commit released
git branch main
commit promoted
git switch --quiet main
git merge --quiet --no-ff --message promotion promoted
git tag promotion
git switch --quiet --create feature promoted
commit change
git switch --quiet staging
commit next
git switch --quiet --create fresh
commit ready
git switch --quiet --orphan stranger
commit unrelated
"#;

fn bash(root: &Path, script: &str) -> (bool, String) {
    let mut bash = Command::new("bash");
    bash.args(["-e", "-c", script]).current_dir(root);
    bash.env("GIT_CONFIG_GLOBAL", "/dev/null");
    bash.env("GITHUB_OUTPUT", root.join("output"));
    for who in ["AUTHOR", "COMMITTER"] {
        bash.env(format!("GIT_{who}_NAME"), "a");
        bash.env(format!("GIT_{who}_EMAIL"), "a@localhost");
    }
    let out = bash.output().unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    (out.status.success(), said)
}

fn repo(case: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(case);
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(&root).unwrap();
    let (built, said) = bash(&root, HISTORY);
    assert!(built, "{said}");
    root
}

fn sha(root: &Path, name: &str) -> String {
    let (found, said) = bash(root, &format!("git rev-parse --verify '{name}^{{commit}}'"));
    assert!(found, "{said}");
    said.trim().to_owned()
}

fn step(name: &str, known: &[(&str, &str)]) -> String {
    let (_, rest) = REAL.split_once(&format!("- name: {name}\n")).unwrap();
    let step = rest.split("\n      - ").next().unwrap();
    let (keys, run) = step.split_once("        run: ").unwrap();
    let (_, env) = keys.split_once("        env:\n").unwrap();
    let mut script = String::new();
    for line in env.lines() {
        let (key, value) = line.trim().split_once(": ").unwrap();
        let (_, value) = known.iter().find(|(from, _)| *from == value).expect(value);
        script.extend(["export ", key, "='", value, "'\n"]);
    }
    script + run.trim_start_matches("|\n")
}

fn compared(root: &Path, checked_out: &str, head: &str, target: &str) -> Option<String> {
    let (moved, said) = bash(
        root,
        &format!("rm -f asked output; git checkout --quiet {checked_out}"),
    );
    assert!(moved, "{said}");
    let (head, target) = (sha(root, head), sha(root, target));
    let event = [
        ("${{ github.event.pull_request.head.sha }}", &*head),
        ("${{ github.event.pull_request.base.sha }}", &*target),
    ];
    if !bash(root, &step("Check the revision and find its base", &event)).0 {
        return None;
    }
    let output = std::fs::read_to_string(root.join("output")).unwrap();
    let base = output.trim().strip_prefix("base=").unwrap();
    let found = [("${{ steps.revision.outputs.base }}", base)];
    let (ran, said) = bash(root, &step("Run Rust and project gates", &found));
    assert!(ran, "{said}");
    let asked = std::fs::read_to_string(root.join("asked")).unwrap();
    let (_, asked) = asked.split_once("--base ").unwrap();
    asked.split_whitespace().next().map(str::to_owned)
}

#[test]
fn a_pull_request_is_compared_with_what_it_shares_with_its_target() {
    let root = repo("pr-linux-base");
    for (head, target, base) in [
        ("next", "promotion", "promoted"),
        ("change", "next", "promoted"),
        ("ready", "next", "next"),
    ] {
        let asked = compared(&root, head, head, target);
        assert_eq!(asked, Some(sha(&root, base)), "{head} into {target}");
    }
}

#[test]
fn no_gate_runs_on_a_wrong_checkout_or_without_a_shared_base() {
    let root = repo("pr-linux-refused");
    for (checked_out, head, target) in [
        ("next", "change", "next"),
        ("promoted", "change", "next"),
        ("unrelated", "unrelated", "next"),
    ] {
        let asked = compared(&root, checked_out, head, target);
        assert_eq!(asked, None, "{checked_out} for {head} into {target}");
    }
}
