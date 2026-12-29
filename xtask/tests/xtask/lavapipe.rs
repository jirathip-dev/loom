use std::path::Path;
use std::process::Command;

fn lookup(drivers: &[&str]) -> (Option<i32>, String) {
    let case = format!("lavapipe-{}", drivers.join("-"));
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(case);
    std::fs::create_dir_all(&dir).unwrap();
    for driver in drivers {
        std::fs::write(dir.join(driver), "{}").unwrap();
    }
    let out = Command::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../ci/lavapipe"))
        .args(["printenv", "VK_DRIVER_FILES"])
        .env("LOOM_ICD_DIR", &dir)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    let said = said.replace(dir.to_str().unwrap(), "DIR");
    (out.status.code(), said.trim_end().to_owned())
}

#[test]
fn bug_259_the_driver_file_is_found_by_either_name_the_one_with_the_architecture_first() {
    let (arch, plain) = ("lvp_icd.x86_64.json", "lvp_icd.json");
    let found = |name: &str| (Some(0), format!("DIR/{name}"));
    assert_eq!(lookup(&[arch]), found(arch));
    assert_eq!(lookup(&[plain]), found(plain));
    assert_eq!(lookup(&[plain, arch]), found(arch));
    let refusal = "ci/lavapipe: no lavapipe; install the mesa-vulkan-drivers package";
    assert_eq!(lookup(&[]), (Some(1), refusal.to_owned()));
}
