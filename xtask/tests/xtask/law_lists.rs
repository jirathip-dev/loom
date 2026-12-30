use crate::declared::functions;
use crate::laws::{LISTS, OWED, faults};
use crate::mutant_gates::{LOG, RUN, checkout, write};
use std::path::{Path, PathBuf};

const CORE: &str = "loom-core";
const KANI: &str = ".gatekeeper/gates/kani.toml";
const LIB: &str = "crates/loom-core/src/lib.rs";
const PROOFS: &str = "crates/loom-core/src/log/proofs.rs";
const TESTS: &str = "crates/loom-core/t.rs";
const PROVEN: &str = "#[kani::proof]\nfn a_log_ends() { super::end(); }\n";
const PROPERTY: &str = "proptest! {\n#[test]\nfn prop_a_log_ends(n in 0..9) { end(n); }\n}\n";

fn nightly(name: &str, run: &str) -> String {
    let paths = format!("[\"crates/{name}/**\", \"Cargo.lock\"]");
    format!("when = \"nightly\"\npaths = {paths}\nrun = \"{run}\"\n")
}

fn proves(name: &str) -> String {
    nightly(name, &format!("{{tool:kani}} kani -p {name} -j 4"))
}

fn built(case: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = checkout(&format!("laws-{case}"), RUN, "", &[LIB, LOG]);
    write(&root, KANI, &proves(CORE));
    write(&root, LIB, "mod log;\n");
    write(&root, LOG, "pub fn end() {}\n");
    write(&root, TESTS, "");
    for (file, text) in files {
        write(&root, file, text);
    }
    root
}

fn told(case: &str, files: &[(&str, &str)]) -> Vec<String> {
    faults(&built(case, files), &[]).unwrap()
}

fn list(text: &str) -> (String, String) {
    (format!("{LISTS}/{CORE}.toml"), text.to_owned())
}

#[track_caller]
fn tells(case: &str, files: &[(&str, &str)], wanted: &[&str]) {
    let told = told(case, files);
    assert_eq!(told.len(), wanted.len(), "{case}: {told:?}");
    for (told, wanted) in told.iter().zip(wanted) {
        assert!(told.contains(wanted), "{case}: {told}, not {wanted}");
    }
}

#[test]
fn every_crate_and_every_source_of_this_repo_is_held_or_says_why_not() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    assert_eq!(faults(repo, OWED), Ok(Vec::new()));
}

#[test]
fn a_new_source_is_told_until_a_law_holds_it_or_a_list_says_why_not() {
    let missing = "crates/loom-core/src/log.rs: no law holds it";
    tells("new", &[], &[missing]);
    let with_proofs = "pub fn end() {}\n#[cfg(kani)]\nmod proofs;\n";
    let with_tests = "pub fn end() {}\n#[cfg(test)]\nmod tests;\n";
    let inline = format!("pub fn end() {{}}\n#[cfg(test)]\nmod tests {{\n{PROPERTY}}}\n");
    for (case, files) in [
        ("proofs", vec![(LOG, with_proofs), (PROOFS, PROVEN)]),
        ("inline", vec![(LOG, &*inline)]),
        (
            "tests",
            vec![
                (LOG, with_tests),
                ("crates/loom-core/src/log/tests.rs", PROPERTY),
            ],
        ),
        (
            "below-tests",
            vec![
                (LOG, with_tests),
                ("crates/loom-core/src/log/tests.rs", "mod props;\n"),
                ("crates/loom-core/src/log/tests/props.rs", PROPERTY),
            ],
        ),
        ("types", vec![(LOG, "pub struct Log(pub u8);\n")]),
    ] {
        tells(case, &files, &[]);
    }
}

#[test]
fn an_example_or_a_law_of_another_module_does_not_hold_a_source() {
    let missing = &["crates/loom-core/src/log.rs: no law holds it"];
    let example = "pub fn end() {}\n#[cfg(test)]\nmod tests {\n#[test]\nfn a() {}\n}\n";
    tells("example", &[(LOG, example)], missing);
    tells("elsewhere", &[(TESTS, PROPERTY)], missing);
    let deeper = "crates/loom-core/src/log/line/proofs.rs";
    tells("deeper", &[(deeper, PROVEN)], missing);
    let beside = "crates/loom-core/src/logs/proofs.rs";
    tells("beside", &[(beside, PROVEN)], missing);
}

const HELD: &str = "[held]\n\"log.rs\" = [\"prop_a_log_ends\"]\n";
const OPEN: &str = "[open]\n\"log.rs\" = \"only a device has it\"\n";

#[track_caller]
fn listed(case: &str, text: &str, files: &[(&str, &str)], wanted: &[&str]) {
    let (file, text) = list(text);
    let files = [files, &[(&*file, &*text)]].concat();
    tells(&format!("list-{case}"), &files, wanted);
}

#[test]
fn a_list_names_laws_that_are_there_and_name_the_source() {
    let law = (TESTS, PROPERTY);
    let none = "[held]\n\"log.rs\" = []\n";
    let other = PROPERTY.replace("end(n)", "start(n)");
    listed("held", HELD, &[law], &[]);
    listed("no-law", HELD, &[], &["is called \"prop_a_log_ends\""]);
    listed("other", HELD, &[(TESTS, &other)], &["names nothing of it"]);
    listed("none", none, &[law], &["held by no list"]);
}

#[test]
fn a_list_has_no_line_that_is_not_needed_or_says_nothing() {
    let law = (TESTS, PROPERTY);
    let own = "pub fn end() {}\n#[cfg(kani)]\nmod proofs;\n";
    let (both, table) = (format!("{HELD}{OPEN}"), format!("{HELD}[owed]\n"));
    let gone = format!("{HELD}\"lost.rs\" = [\"prop_a_log_ends\"]\n");
    let lost = "lost.rs is no source of loom-core";
    listed("open", OPEN, &[], &[]);
    listed("blank", "[open]\n\"log.rs\" = \" \"\n", &[], &["no reason"]);
    listed("both", &both, &[law], &["both that it is held"]);
    listed(
        "beside",
        OPEN,
        &[(LOG, own), (PROOFS, PROVEN)],
        &["take it off"],
    );
    listed(
        "type",
        OPEN,
        &[(LOG, "pub struct Log;\n")],
        &["no function"],
    );
    listed("gone", &gone, &[law], &[lost]);
    listed("table", &table, &[law], &["owed is neither held nor open"]);
    let unknown = format!("{LISTS}/loom-gone.toml");
    listed(
        "unknown",
        OPEN,
        &[(&unknown, "")],
        &["there is no such crate"],
    );
}

#[test]
fn a_crate_is_told_until_a_nightly_gate_proves_all_of_it() {
    let missing = "loom-core: no nightly gate runs every Kani proof of it";
    let run = "{tool:kani} kani -p loom-core";
    let good = proves(CORE);
    let two = nightly(
        CORE,
        "{tool:kani} kani -p loom-ui && {tool:kani} kani -p loom-core",
    );
    let both = nightly(CORE, "{tool:kani} kani -p loom-streams -p loom-core");
    for (case, gate, is_proven) in [
        ("alone", good.clone(), true),
        ("second", two, true),
        ("together", both, true),
        (
            "each-change",
            good.replace("when = \"nightly\"\n", ""),
            false,
        ),
        ("weekly", format!("weekday = 1\n{good}"), false),
        (
            "one-proof",
            nightly(CORE, &format!("{run} --harness a")),
            false,
        ),
        ("another", proves("loom-core-old"), false),
        (
            "other-paths",
            good.replace("crates/loom-core", "crates/loom-ui"),
            false,
        ),
        ("no-kani", nightly(CORE, "cargo test -p loom-core"), false),
    ] {
        let (file, text) = list("[open]\n\"log.rs\" = \"a reason\"\n");
        let files = [(KANI, &*gate), (&*file, &*text)];
        let wanted: &[&str] = if is_proven { &[] } else { &[missing] };
        tells(&format!("gate-{case}"), &files, wanted);
    }
}

#[test]
fn an_owed_crate_is_owed_until_it_has_a_law_or_is_gone() {
    let root = built("owed", &[]);
    let has = "loom-core: it has laws, so take it off the owed ones";
    assert_eq!(faults(&root, &[CORE]), Ok(vec![has.to_owned()]));
    std::fs::remove_file(root.join(KANI)).unwrap();
    assert_eq!(faults(&root, &[CORE]), Ok(Vec::new()));
    let gone = "loom-gone: it is owed, and there is no such crate";
    assert_eq!(
        faults(&root, &[CORE, "loom-gone"]),
        Ok(vec![gone.to_owned()])
    );
}

#[test]
fn a_function_is_known_for_what_it_is_however_it_is_written() {
    let source = "
        pub const fn ships() -> [u8; 2] { [0; 2] }
        pub(crate) async unsafe extern \"C\" fn ships_too<T>() where T: Fn(u8) -> u8 {}
        trait Has { fn no_body(&self); fn default(&self) {} }
        #[cfg(test)] fn of_a_test() {}
        #[cfg(kani)] mod inside { fn helps() {} #[kani::proof] #[kani::unwind(3)] fn proves() {} }
        #[test] fn example() {}
        proptest::proptest! {
            #![proptest_config(more())]
            /// What it holds.
            #[test] fn prop_holds(a in 0..3) { let f: fn(u8) = |_| {}; }
        }
        #[cfg(test)] mod tests { proptest! { #[test] fn prop_too(a in 0..3) {} } }
        // fn commented() {}
    ";
    let all = functions(source);
    let named = |is: fn(&crate::declared::Function<'_>) -> bool| {
        let all = all.iter().filter(|one| is(one));
        all.map(|one| one.name).collect::<Vec<_>>()
    };
    assert_eq!(named(|one| one.is_proof), ["proves"]);
    assert_eq!(named(|one| one.is_property), ["prop_holds", "prop_too"]);
    assert_eq!(named(|one| one.ships), ["ships", "ships_too", "default"]);
}
