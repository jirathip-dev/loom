use crate::path_attribute;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const FORBID_UNSAFE: &str = "#![forbid(unsafe_code)]";
const R5_LIFTED: &[(&str, &str)] = &[
    ("loom-render", "#![deny(unsafe_code)]"),
    ("loom-trace", "#![deny(unsafe_code)]"),
    ("loom-rays", "#![deny(unsafe_code)]"),
    ("loom-app", "#![deny(unsafe_code)]"),
];
const TRACERS: [(&str, &str); 2] = [("loom-trace", "R11"), ("loom-rays", "R13")];
const APP: &str = "loom-app";
const PLAY: &str = "loom-play";
const ECS: &str = "bevy_ecs";
const CORE: &str = "loom-core";
const JSON: &str = "serde_json";
const EXACT: &str = "float_roundtrip";
const TRACER_UNSAFE: &str = "unsafe { wgpu::ExperimentalFeatures::enabled() }";
const APP_UNSAFE: &str = "unsafe { handle.ui_view.cast::<UIView>().as_ref() }";

fn r5_root_attribute(name: &str) -> &'static str {
    R5_LIFTED
        .iter()
        .find(|(lifted, _)| *lifted == name)
        .map_or(FORBID_UNSAFE, |(_, attribute)| attribute)
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

fn times(text: &str, word: &str) -> usize {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| *w == word)
        .count()
}

fn read_lossy(path: &Path) -> String {
    let text = std::fs::read(path).unwrap();
    String::from_utf8_lossy(&text).into_owned() + "\n"
}

fn outside_folder_violations(
    name: &str,
    files: &[PathBuf],
    roots: &[PathBuf],
    source: &str,
    path_checked: &str,
) -> Vec<String> {
    let mut found = Vec::new();
    for root in roots.iter().filter(|root| !files.contains(root)) {
        found.push(format!(
            "R5: {name} is built from {}, outside its folder",
            root.display()
        ));
    }
    if times(source, "include") > 0 {
        found.push(format!(
            "R5: {name} says `include`, which may bring in code from outside its folder"
        ));
    }
    if path_attribute::may_be_in(path_checked) {
        found.push(format!(
            "R5: {name} may have a `path` attribute, which may bring in code from outside its folder"
        ));
    }
    found
}

fn tracer_violations(name: &str, dir: &Path, roots: &[PathBuf]) -> Vec<String> {
    let files = files(dir);
    let source: String = files.iter().map(|path| read_lossy(path)).collect();
    let manifest = dir.join("Cargo.toml");
    let code: String = files
        .iter()
        .filter(|path| **path != manifest)
        .map(|path| read_lossy(path))
        .collect();
    let mut found = outside_folder_violations(name, &files, roots, &source, &code);
    let count = times(&source, "unsafe");
    if count != 1 || !source.contains(TRACER_UNSAFE) {
        found.push(format!(
            "R5: {name} says `unsafe` {count} times; it may once, as `{TRACER_UNSAFE}`"
        ));
    }
    found
}

fn app_scene_is_ios_only(lib_rs: &str) -> bool {
    let lines: Vec<&str> = lib_rs
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some(pos) = lines.iter().position(|line| *line == "mod scene;") else {
        return false;
    };
    pos > 0 && lines[pos - 1] == r#"#[cfg(target_os = "ios")]"#
}

fn app_violations(dir: &Path, roots: &[PathBuf], non_lib_roots: &[PathBuf]) -> Vec<String> {
    let files = files(dir);
    let source: String = files.iter().map(|path| read_lossy(path)).collect();
    let src_dir = dir.join("src");
    let src_code: String = files
        .iter()
        .filter(|path| path.starts_with(&src_dir))
        .map(|path| read_lossy(path))
        .collect();
    let mut found = outside_folder_violations(APP, &files, roots, &source, &src_code);
    for root in non_lib_roots {
        let text = std::fs::read_to_string(root).unwrap();
        if !text.lines().any(|line| line.trim() == FORBID_UNSAFE) {
            found.push(format!("R5: {} lacks {FORBID_UNSAFE}", root.display()));
        }
    }
    let scene_rs = std::fs::read_to_string(src_dir.join("scene.rs")).unwrap_or_default();
    let lib_rs = std::fs::read_to_string(src_dir.join("lib.rs")).unwrap_or_default();
    let count = times(&source, "unsafe");
    if count != 1 || !scene_rs.contains(APP_UNSAFE) {
        found.push(format!(
            "R5: {APP} says `unsafe` {count} times; it may once, in src/scene.rs as `{APP_UNSAFE}`"
        ));
    }
    if !app_scene_is_ios_only(&lib_rs) {
        found.push(format!(
            "R5: {APP}'s scene module is not gated by #[cfg(target_os = \"ios\")]"
        ));
    }
    found
}

fn items(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().unwrap().iter()
}

fn strings(list: &Value) -> impl Iterator<Item = &str> {
    items(list).map(|s| s.as_str().unwrap())
}

struct Graph {
    members: BTreeSet<String>,
    packages: BTreeMap<String, Value>,
    nodes: BTreeMap<String, Value>,
}

impl Graph {
    fn of(dir: &Path, features: &[&str]) -> Self {
        let out = Command::new(env!("CARGO"))
            .args(["metadata", "--locked", "--format-version", "1"])
            .args(features)
            .current_dir(dir)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stderr}");
        let meta: Value = serde_json::from_slice(&out.stdout).unwrap();
        let by_id = |list: &Value| {
            items(list)
                .map(|item| (item["id"].as_str().unwrap().to_owned(), item.clone()))
                .collect()
        };
        Self {
            members: strings(&meta["workspace_members"])
                .map(str::to_owned)
                .collect(),
            packages: by_id(&meta["packages"]),
            nodes: by_id(&meta["resolve"]["nodes"]),
        }
    }

    fn name(&self, id: &str) -> &str {
        self.packages[id]["name"].as_str().unwrap()
    }

    fn violations(&self) -> Vec<String> {
        let mut found = Vec::new();
        for id in &self.members {
            found.extend(self.member_violations(id));
            found.extend(self.r5_violations(id));
        }
        for id in self.nodes.keys() {
            let features: Vec<&str> = strings(&self.nodes[id]["features"]).collect();
            match self.name(id) {
                ECS => found.push(format!("R6: {ECS} is in the build")),
                "glam" if !features.contains(&"libm") => {
                    found.push("R6: glam is built without libm".to_owned());
                }
                _ => {}
            }
        }
        found
    }

    fn member_violations(&self, id: &str) -> Vec<String> {
        let mut found = Vec::new();
        let name = self.name(id);
        let r4 = ["loom-core", "loom-streams"].contains(&name);
        for dep in strings(&self.nodes[id]["dependencies"]) {
            if r4 && self.members.contains(dep) && self.name(dep) != "loom-streams" {
                found.push(format!("R4: {name} depends on {}", self.name(dep)));
            }
        }
        for (tracer, rule) in TRACERS {
            if items(&self.packages[id]["dependencies"]).any(|dep| dep["name"] == tracer) {
                found.push(format!("{rule}: {name} depends on {tracer}"));
            }
        }
        if items(&self.packages[id]["dependencies"]).any(|dep| dep["name"] == PLAY) {
            found.push(format!("R12: {name} depends on {PLAY}"));
        }
        if items(&self.packages[id]["dependencies"]).any(|dep| dep["name"] == ECS) {
            found.push(format!("R6: {name} depends on {ECS}"));
        }
        if name == CORE && !self.reads_floats_exactly_in_every_build(id) {
            found.push(format!(
                "D10: {CORE} may be built with a {JSON} that lacks {EXACT}"
            ));
        }
        found
    }

    fn r5_violations(&self, id: &str) -> Vec<String> {
        let mut found = Vec::new();
        let name = self.name(id);
        let manifest = Path::new(self.packages[id]["manifest_path"].as_str().unwrap());
        let dir = manifest.parent().unwrap();
        if TRACERS.iter().any(|(tracer, _)| *tracer == name) {
            found.extend(tracer_violations(name, dir, &self.sources(id, |_| true)));
        }
        if name == APP {
            let is_lib = |kind: &str| kind == "lib";
            let lib_forbids = self.sources(id, is_lib).iter().all(|root| {
                std::fs::read_to_string(root)
                    .unwrap()
                    .lines()
                    .any(|line| line.trim() == FORBID_UNSAFE)
            });
            if !lib_forbids {
                let non_lib = self.sources(id, |kind| kind != "lib" && kind != "custom-build");
                found.extend(app_violations(dir, &self.sources(id, |_| true), &non_lib));
            }
        }
        if name.starts_with("loom-") {
            let attribute = r5_root_attribute(name);
            let is_root = |kind: &str| ["lib", "bin", "proc-macro"].contains(&kind);
            for root in self.sources(id, is_root) {
                let text = std::fs::read_to_string(&root).unwrap();
                let ok = text.lines().any(|line| {
                    let trimmed = line.trim();
                    trimmed == attribute || (name == APP && trimmed == FORBID_UNSAFE)
                });
                if !ok {
                    found.push(format!("R5: {} lacks {attribute}", root.display()));
                }
            }
        }
        found
    }

    fn reads_floats_exactly_in_every_build(&self, id: &str) -> bool {
        let json: Vec<&Value> = items(&self.packages[id]["dependencies"])
            .filter(|dep| dep["name"] == JSON)
            .collect();
        json.is_empty()
            || json.iter().any(|dep| {
                dep["kind"].is_null()
                    && dep["target"].is_null()
                    && dep["optional"] == false
                    && strings(&dep["features"]).any(|feature| feature == EXACT)
            })
    }

    fn sources(&self, id: &str, wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
        items(&self.packages[id]["targets"])
            .filter(|target| strings(&target["kind"]).any(&wanted))
            .map(|target| PathBuf::from(target["src_path"].as_str().unwrap()))
            .collect()
    }
}

fn violations(dir: &Path) -> BTreeSet<String> {
    let builds: [&[&str]; 2] = [&[], &["--all-features"]];
    let graphs = builds.map(|features| Graph::of(dir, features));
    graphs.iter().flat_map(Graph::violations).collect()
}

fn fixture(name: &str) -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/crate-rules");
    violations(&dir.join(name))
}

fn assert_refused(name: &str, rule: &str) {
    let found = fixture(name);
    assert!(
        !found.is_empty() && found.iter().all(|v| v.starts_with(rule)),
        "{name} should break {rule} alone, found {found:?}"
    );
}

#[test]
fn the_workspace_keeps_the_crate_rules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    assert_eq!(violations(root), BTreeSet::new());
}

#[test]
fn the_r5_lifted_crates_are_gatekeepers_unsafe_crates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let config = std::fs::read_to_string(root.join(".gatekeeper/config.toml")).unwrap();
    let names: Vec<String> = R5_LIFTED
        .iter()
        .map(|(name, _)| format!("\"{name}\""))
        .collect();
    let line = format!("unsafe_crates = [{}]", names.join(", "));
    assert!(
        config.lines().any(|l| l.trim() == line),
        "config.toml lacks `{line}`"
    );
}

#[test]
fn the_clean_fixture_passes() {
    assert_eq!(fixture("clean"), BTreeSet::new());
}

#[test]
fn loom_core_or_loom_streams_depending_on_more_is_refused_by_r4() {
    assert_refused("core-uses-procgen", "R4");
    assert_refused("core-may-use-procgen", "R4");
    assert_refused("streams-uses-core", "R4");
}

#[test]
fn a_crate_root_without_forbid_unsafe_is_refused_by_r5() {
    assert_refused("forbid-missing", "R5");
}

#[test]
fn a_second_unsafe_block_in_a_crate_that_traces_is_refused_by_r5() {
    assert_refused("trace-unsafe-twice", "R5: loom-trace says `unsafe` 2");
    assert_refused("rays-unsafe-twice", "R5: loom-rays says `unsafe` 2");
}

#[test]
fn another_call_in_the_unsafe_block_of_a_crate_that_traces_is_refused_by_r5() {
    assert_refused("trace-unsafe-other", "R5: loom-trace says `unsafe` 1");
    assert_refused("rays-unsafe-other", "R5: loom-rays says `unsafe` 1");
}

#[test]
fn unsafe_code_in_any_file_of_a_tracers_folder_is_refused_by_r5() {
    assert_refused("trace-unsafe-in-target", "R5: loom-trace says `unsafe` 2");
    assert_refused("rays-unsafe-in-target", "R5: loom-rays says `unsafe` 2");
}

#[test]
fn code_from_outside_the_folder_of_a_crate_that_traces_is_refused_by_r5() {
    for short in ["trace", "rays"] {
        let refused = |fixture: &str, why: &str| {
            assert_refused(
                &format!("{short}-{fixture}"),
                &format!("R5: loom-{short} {why}"),
            );
        };
        refused("includes-outside", "says `include`");
        refused("path-outside", "may have a `path` attribute");
        refused("root-outside", "is built from");
    }
}

#[test]
fn loom_app_holds_only_its_one_ios_unsafe_block_under_r5() {
    assert_refused("app-unsafe-twice", "R5: loom-app says `unsafe` 2");
    assert_refused("app-unsafe-other", "R5: loom-app says `unsafe` 1");
    assert_refused("app-unsafe-in-target", "R5: loom-app says `unsafe` 2");
    assert_refused(
        "app-unsafe-not-ios",
        "R5: loom-app's scene module is not gated",
    );
    assert_refused("app-includes-outside", "R5: loom-app says `include`");
    assert_refused(
        "app-path-outside",
        "R5: loom-app may have a `path` attribute",
    );
    assert_refused("app-root-outside", "R5: loom-app is built from");
}

#[test]
fn a_crate_that_depends_on_loom_trace_always_or_by_a_feature_is_refused_by_r11() {
    assert_refused("film-uses-trace", "R11");
    assert_refused("film-may-use-trace", "R11");
}

#[test]
fn a_crate_that_depends_on_loom_play_always_by_a_feature_or_in_its_tests_is_refused_by_r12() {
    assert_refused("app-uses-play", "R12");
    assert_refused("app-may-use-play", "R12");
    assert_refused("app-tests-with-play", "R12");
}

#[test]
fn a_crate_that_depends_on_loom_rays_always_or_by_a_feature_is_refused_by_r13() {
    assert_refused("film-uses-rays", "R13");
    assert_refused("film-may-use-rays", "R13");
}

#[test]
fn a_crate_with_bevy_ecs_always_by_a_feature_or_through_another_is_refused_by_r6() {
    let named = "R6: loom-core depends on bevy_ecs".to_owned();
    let built = "R6: bevy_ecs is in the build".to_owned();
    let direct = BTreeSet::from([named, built.clone()]);
    assert_eq!(fixture("core-uses-ecs"), direct);
    assert_eq!(fixture("core-may-use-ecs"), direct);
    let through_another = BTreeSet::from([built]);
    assert_eq!(fixture("ecs-through-another"), through_another);
    assert_eq!(fixture("ecs-may-come-through-another"), through_another);
}

#[test]
fn glam_without_libm_is_refused_by_r6() {
    assert_refused("glam-without-libm", "R6");
    assert_refused("glam-may-come-without-libm", "R6");
    assert_refused("glam-with-libm-by-a-feature", "R6");
}

#[test]
fn a_loom_core_that_may_read_a_float_inexactly_in_a_games_build_is_refused_by_d10() {
    assert_refused("core-reads-floats-fast", "D10");
    assert_refused("core-reads-floats-exactly-in-tests", "D10");
    assert_refused("core-may-read-floats-exactly", "D10");
    assert_refused("core-reads-floats-exactly-on-one-system", "D10");
}
