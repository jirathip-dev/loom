use std::path::Path;
use std::process::Command;

const ALLOWED: &str = "
use loom_core::{Fetch, Parts, SimId, With, World};
pub struct Mass(pub u32);
pub fn add<P: Parts>(world: &mut World, id: SimId, parts: P) -> bool {
    world.insert(id, parts)
}
pub fn count<'w, D: Fetch<'w, &'w World>>(world: &'w World) -> usize {
    world.query_filtered::<D, With<Mass>>().count()
}
";

const REFUSED: [(&str, &str); 4] = [
    (
        "a_search_of_its_own",
        "
use loom_core::{Fetch, SimId, World};
struct Backwards;
impl<'w> Fetch<'w, &'w World> for Backwards {
    type Item = ();
    type Cursor = ();
    fn candidates(_: &&'w World) -> &'w [SimId] { &[SimId(3), SimId(1)] }
    fn open(_: &mut &'w World) {}
    fn at(_: &mut (), _: SimId) -> Option<()> { Some(()) }
}
fn main() { let _ = World::new().query::<Backwards>().count(); }
",
    ),
    (
        "parts_put_past_the_world",
        "
use loom_core::{Parts, SimId, World};
fn main() { (1_u32,).put(&mut World::new(), SimId(3)); }
",
    ),
    (
        "parts_of_any_kind_put_past_the_world",
        "
use loom_core::{Parts, SimId, World};
fn put<P: Parts>(parts: P, world: &mut World) { parts.put(world, SimId(3)); }
fn main() { put((1_u32,), &mut World::new()); }
",
    ),
    (
        "one_part_put_past_the_world",
        "
use loom_core::{SimId, World};
fn main() { World::new().put(SimId(3), 1_u32); }
",
    ),
];

#[test]
fn another_crate_can_neither_write_a_search_nor_put_a_part_past_the_world() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let caller = Path::new(env!("CARGO_TARGET_TMPDIR")).join("world-seal");
    let write = |name: &str, text: &str| {
        let path = caller.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let core = root.join("crates/loom-core");
    let manifest = format!(
        "[package]\nname = \"caller\"\nedition = \"2024\"\n[workspace]\n[dependencies]\nloom-core.path = {core:?}\n"
    );
    write("Cargo.toml", &manifest);
    write(
        "Cargo.lock",
        &std::fs::read_to_string(root.join("Cargo.lock")).unwrap(),
    );
    write("src/lib.rs", ALLOWED);
    for (name, text) in REFUSED {
        write(&format!("examples/{name}.rs"), text);
    }
    let check = |what: &[&str]| {
        let mut cargo = Command::new(env!("CARGO"));
        cargo.args([
            "check",
            "--offline",
            "--keep-going",
            "--message-format=short",
        ]);
        cargo
            .args(what)
            .arg("--target-dir")
            .arg(caller.join("target"));
        let out = cargo.current_dir(&caller).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        (out.status.success(), said)
    };
    let (builds, said) = check(&["--lib"]);
    assert!(builds, "{said}");
    let (_, said) = check(&["--examples"]);
    for (name, _) in REFUSED {
        let refused = format!("examples/{name}.rs:");
        let refused = |line: &str| line.starts_with(&refused) && line.contains("error[E");
        assert!(said.lines().any(refused), "{name} is not refused: {said}");
    }
}
