use crate::mutants::checkout;
use std::path::{Path, PathBuf};
use std::process::Command;

const PLAIN: &str = "strategy:
      fail-fast: false
      matrix:
        leg: [near, far]";
const RUN: &str = "- run: ./.gatekeeper/run check --ci --nightly --leg ${{ matrix.leg }} \
    ${{ inputs.mutants && format('--gate local/{0}', matrix.leg) || '' }}";
const NONE: &str = "no job runs the nightly gates of leg far:";
const REAL: &str = include_str!("../../../.github/workflows/nightly.yml");

fn repo(case: &str) -> (PathBuf, String) {
    let root = checkout(case, "nightly");
    let jobs = std::fs::read_to_string(root.join(".github/workflows/nightly.yml")).unwrap();
    let (_, issue) = REAL.split_once("\n  issue:\n    needs: [").unwrap();
    let (_, issue) = issue.split_once(']').unwrap();
    let whole = format!("{jobs}  issue:\n    needs: [each, solo, daily]{issue}");
    (root, whole)
}

fn changed(whole: &str, from: &str, to: &str) -> String {
    assert!(whole.contains(from), "{from}");
    whole.replacen(from, to, 1)
}

fn run(root: &Path, files: &[String]) -> String {
    let mut nightly = Command::new("ci/nightly");
    let out = nightly.args(files).current_dir(root).output().unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert_eq!(out.status.success(), said == "\n", "{said}");
    said
}

fn said(root: &Path, text: &str) -> String {
    std::fs::write(root.join(".github/workflows/nightly.yml"), text).unwrap();
    run(root, &[])
}

fn each_said(root: &Path, texts: &[String]) -> Vec<String> {
    let files = Vec::from_iter((0..texts.len()).map(|n| format!("{n}.yml")));
    for (file, text) in files.iter().zip(texts) {
        std::fs::write(root.join(file), text).unwrap();
    }
    let said = run(root, &files);
    let mut each = vec![String::new(); texts.len()];
    for line in said.lines().filter(|line| !line.is_empty()) {
        let (n, what) = line.split_once(".yml: ").expect(line);
        each[n.parse::<usize>().expect(line)].extend([what, "\n"]);
    }
    each
}

fn assert_told(root: &Path, whole: &str, cases: &[(&str, &str, &str)]) {
    let texts = cases.iter().map(|(from, to, _)| changed(whole, from, to));
    let each = each_said(root, &Vec::from_iter(texts));
    for ((from, to, what), said) in cases.iter().zip(each) {
        assert!(said.contains(what), "{from} as {to}: {said}");
    }
}

#[test]
fn a_leg_that_its_job_may_leave_out_is_told() {
    let (root, whole) = repo("nightly");
    assert_eq!(said(&root, &whole), "\n");
    let hasty = PLAIN.replace("      fail-fast: false\n", "");
    let leg = changed(&whole, ", far]", "]");
    assert!(said(&root, &leg).contains(NONE));
    let fine = [changed(&whole, PLAIN, &hasty), whole.clone()];
    assert_eq!(each_said(&root, &fine), ["", ""]);
    let flow = "matrix: {leg: [near, far], exclude: [{leg: far}]}";
    let strategies = [
        format!("{PLAIN}\n        exclude: [{{leg: far}}]"),
        PLAIN.replace("leg:", "exclude: [{leg: far}]\n        leg:"),
        format!("{PLAIN}\n        exclude:\n          - leg: far"),
        format!("{PLAIN}\n\n        # a note\n        exclude: [{{leg: far}}]"),
        format!("{PLAIN}\n        include: [{{leg: far, os: x}}]"),
        format!("{PLAIN}\n        os: [a, b]"),
        format!("strategy:\n      {flow}"),
        format!("strategy: {{{flow}}}"),
    ];
    let mut cases = vec![("- run", "# - run", NONE)];
    for strategy in &strategies {
        cases.push((PLAIN, strategy, "more than one plain list of legs"));
        cases.push((PLAIN, strategy, NONE));
    }
    assert_told(&root, &whole, &cases);
}

#[test]
fn a_key_that_skips_a_run_or_hides_its_failure_is_told_wherever_it_stands() {
    let (root, whole) = repo("nightly-keys");
    let keys = "if: false;\"if\": false;if : false;continue-on-error: true;needs: [x]";
    let skips = "may skip it or hide its failure";
    let mut changes = Vec::new();
    for key in keys.split(';') {
        changes.extend([
            ("    timeout", format!("    {key}\n    timeout"), skips),
            ("  solo:", format!("    {key}\n  solo:"), skips),
            (RUN, RUN.replace("- ", &format!("- {key}\n        ")), NONE),
            (RUN, format!("{RUN}\n        {key}"), NONE),
        ]);
    }
    let ends = [
        " || true",
        "\n          || true",
        " ${{ '|| true' }}",
        "; true",
    ];
    changes.extend(ends.map(|end| (RUN, format!("{RUN}{end}"), NONE)));
    let shell = "defaults: {run: {shell: x}}\njobs:";
    let (limit, unlimited) = ("    timeout-minutes: 2\n", "timeout-minutes is not over");
    let mut cases = vec![
        ("needs: [each, ", "needs: [", "opens no issue"),
        ("jobs:", shell, "the workflow: defaults"),
        (limit, "", unlimited),
    ];
    cases.extend(changes.iter().map(|(from, to, what)| (*from, &**to, *what)));
    assert_told(&root, &whole, &cases);
}

#[test]
fn a_weekly_gate_that_its_job_does_not_run_when_asked_is_told() {
    let (root, whole) = repo("nightly-asked");
    let each = "format('--gate local/{0}', matrix.leg)";
    let solo = "'--gate rust/week'";
    let asks = |gate: &str| format!(" ${{{{ inputs.mutants && {gate} || '' }}}}");
    let red = "red && '--gate rust/week'";
    let other = "--leg daily --gate local/other";
    let (far, own) = (NONE, "gates of leg solo:");
    let no_input = "no input `mutants`";
    let cases = [
        (&*asks(each), "", far),
        (&asks(solo), "", own),
        (each, solo, far),
        (each, "'--gate local/near'", far),
        (solo, each, own),
        (solo, "'--gate rust/day'", own),
        (&format!("mutants && {solo}"), red, own),
        ("--leg daily", other, "leg daily:"),
        ("      mutants:", "      others:", no_input),
        ("type: boolean", "type: string", no_input),
    ];
    assert_told(&root, &whole, &cases);
}

#[test]
fn a_report_that_opens_no_issue_is_told() {
    let (root, whole) = repo("nightly-report");
    let (_, script) = whole.split_once("      - run: |\n").unwrap();
    let (shape, does) = ("it is not one script", "its script does not open");
    let may = "its permissions are not";
    let cases = [
        ("failure() ||", "false &&", shape),
        ("- run: |", "- if: false\n        run: |", shape),
        (script, "          exit 0\n", does),
        ("gh issue create", "true || gh issue create", does),
        ("gh issue comment", "echo", does),
        ("gh issue comment \"$open\"", "gh issue comment 3", does),
        (
            "in $red: $RUN\"\n          else",
            "\"\n          else",
            does,
        ),
        (" or .value.result == \"cancelled\"", "", does),
        ("--state open", "--state all", does),
        ("--json number,title", "--json number", does),
        ("in:title\"", "in:body\"", does),
        ("select(.title == \\\"$TITLE\\\")", ".", does),
        ("$RUN\"\n          fi", "$RUN\" || true\n          fi", does),
        ("issues: write", "issues: read", may),
        ("    permissions:\n      issues: write\n", "", may),
        ("issues: write", "issues: write\n      contents: write", may),
        ("${{ github.token }}", "none", "the right GH_TOKEN"),
        ("toJSON(needs)", "toJSON(x)", "the right NEEDS"),
        ("      TITLE:", "      NAME:", "the right TITLE"),
    ];
    assert_told(&root, &whole, &cases);
}
