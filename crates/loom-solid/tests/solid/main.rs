mod fine;
mod made;
mod offset;
mod outlines;
mod print;
mod props;
mod refused;
mod turned;

use loom_solid::{Report, Solid};

fn sizes(solid: &Solid) -> (f64, [[f64; 3]; 2]) {
    (solid.volume(), solid.bounds().unwrap())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-4 * (1.0 + b.abs())
}

#[track_caller]
fn prints(solid: &Solid) {
    let mesh = solid.mesh().unwrap();
    assert_eq!(mesh.report(), Report::default());
    print::is_sound(&mesh.stl(), solid.volume());
    assert!(
        near(mesh.volume(), solid.volume()),
        "{} and {}",
        mesh.volume(),
        solid.volume()
    );
}
