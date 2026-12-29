use crate::mutants::checkout;
use std::path::Path;
use std::process::Command;

const PLAIN: &str = "strategy:
      fail-fast: false
      matrix:
        leg: [near, far]";
const RUN: &str = "- run: ./.gatekeeper/run check --ci --nightly --leg ${{ matrix.leg }} \
    ${{ inputs.mutants && format('--gate local/{0}', matrix.leg) || '' }}";
const NONE: &str = "no job runs the nightly gates of leg far:";
const REAL: &str = include_str!("../../../.github/workflows/nightly.yml");

fn whole(root: &Path) -> String {
    let jobs = std::fs::read_to_string(root.join(".github/workflows/nightly.yml")).unwrap();
    let (_, issue) = REAL.split_once("\n  issue:\n    needs: [").unwrap();
    let (_, issue) = issue.split_once(']').unwrap();
    format!("{jobs}  issue:\n    needs: [each, solo, daily]{issue}")
}

fn told(root: &Path, whole: &str, from: &str, to: &str) -> String {
    assert!(whole.contains(from), "{from}");
    said(root, &whole.replacen(from, to, 1))
}

fn said(root: &Path, text: &str) -> String {
    std::fs::write(root.join(".github/workflows/nightly.yml"), text).unwrap();
    let out = Command::new("ci/nightly")
        .current_dir(root)
        .output()
        .unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert_eq!(out.status.success(), said == "\n", "{said}");
    said
}

#[test]
fn a_leg_that_its_job_may_leave_out_is_told() {
    let root = checkout("nightly", "nightly");
    let whole = whole(&root);
    assert_eq!(said(&root, &whole), "\n");
    let hasty = PLAIN.replace("      fail-fast: false\n", "");
    assert_eq!(told(&root, &whole, PLAIN, &hasty), "\n");
    let flow = "matrix: {leg: [near, far], exclude: [{leg: far}]}";
    for strategy in [
        format!("{PLAIN}\n        exclude: [{{leg: far}}]"),
        PLAIN.replace("leg:", "exclude: [{leg: far}]\n        leg:"),
        format!("{PLAIN}\n        exclude:\n          - leg: far"),
        format!("{PLAIN}\n\n        # a note\n        exclude: [{{leg: far}}]"),
        format!("{PLAIN}\n        include: [{{leg: far, os: x}}]"),
        format!("{PLAIN}\n        os: [a, b]"),
        format!("strategy:\n      {flow}"),
        format!("strategy: {{{flow}}}"),
    ] {
        let said = told(&root, &whole, PLAIN, &strategy);
        assert!(said.contains("more than one plain list of legs"), "{said}");
        assert!(said.contains(NONE), "{strategy}: {said}");
    }
    for (from, to) in [(", far]", "]"), ("- run", "# - run")] {
        assert!(told(&root, &whole, from, to).contains(NONE), "{to}");
    }
}

#[test]
fn a_key_that_skips_a_run_or_hides_its_failure_is_told_wherever_it_stands() {
    let root = checkout("nightly-keys", "nightly");
    let whole = whole(&root);
    let keys = "if: false;\"if\": false;if : false;continue-on-error: true;needs: [x]";
    for key in keys.split(';') {
        for (at, with) in [
            ("    timeout", format!("    {key}\n    timeout")),
            ("  solo:", format!("    {key}\n  solo:")),
        ] {
            let said = told(&root, &whole, at, &with);
            let what = "may skip it or hide its failure";
            assert!(said.contains(what), "{key} {at}: {said}");
        }
        for step in [
            RUN.replace("- ", &format!("- {key}\n        ")),
            format!("{RUN}\n        {key}"),
        ] {
            let said = told(&root, &whole, RUN, &step);
            assert!(said.contains(NONE), "{step}: {said}");
        }
    }
    let ends = [
        " || true",
        "\n          || true",
        " ${{ '|| true' }}",
        "; true",
    ];
    for end in ends {
        let said = told(&root, &whole, RUN, &format!("{RUN}{end}"));
        assert!(said.contains(NONE), "{end}");
    }
    let shell = "defaults: {run: {shell: x}}\njobs:";
    for (from, to, what) in [
        ("needs: [each, ", "needs: [", "opens no issue"),
        ("jobs:", shell, "the workflow: defaults"),
        (
            "    timeout-minutes: 2\n",
            "",
            "timeout-minutes is not over",
        ),
    ] {
        let said = told(&root, &whole, from, to);
        assert!(said.contains(what), "{to}: {said}");
    }
}

#[test]
fn a_weekly_gate_that_its_job_does_not_run_when_asked_is_told() {
    let root = checkout("nightly-asked", "nightly");
    let whole = whole(&root);
    let (each, solo) = (
        "format('--gate local/{0}', matrix.leg)",
        "'--gate rust/week'",
    );
    let (far, own) = (NONE, "gates of leg solo:");
    for (from, to, what) in [
        (
            format!(" ${{{{ inputs.mutants && {each} || '' }}}}"),
            "",
            far,
        ),
        (
            format!(" ${{{{ inputs.mutants && {solo} || '' }}}}"),
            "",
            own,
        ),
        (each.into(), solo, far),
        (each.into(), "'--gate local/near'", far),
        (solo.into(), each, own),
        (solo.into(), "'--gate rust/day'", own),
        (
            format!("mutants && {solo}"),
            "red && '--gate rust/week'",
            own,
        ),
        (
            "--leg daily".into(),
            "--leg daily --gate local/other",
            "leg daily:",
        ),
        (
            "      mutants:".into(),
            "      others:",
            "no input `mutants`",
        ),
        ("type: boolean".into(), "type: string", "no input `mutants`"),
    ] {
        let said = told(&root, &whole, &from, to);
        assert!(said.contains(what), "{from} as {to}: {said}");
    }
}

#[test]
fn a_report_that_opens_no_issue_is_told() {
    let root = checkout("nightly-report", "nightly");
    let whole = whole(&root);
    let (_, script) = whole.split_once("      - run: |\n").unwrap();
    let (shape, does) = ("it is not one script", "its script does not open");
    let may = "its permissions are not";
    for (from, to, what) in [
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
    ] {
        let said = told(&root, &whole, from, to);
        assert!(said.contains(what), "{from} as {to}: {said}");
    }
}
