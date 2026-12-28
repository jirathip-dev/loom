mod camera;
#[path = "../../examples/shapes/film/mod.rs"]
mod film;
mod list;
mod picture;
mod raw;
mod record;
mod shutter;
mod sound;
#[path = "../../build/source.rs"]
mod source;
mod sources;

use loom_film::{Camera, Film, Fingerprint, Shot};
use loom_render::{Gpu, Light, Scene, Vec3};

const SIZE: (u32, u32) = (64, 96);
const RATE: u32 = 10;

fn gpu() -> Option<Gpu> {
    let gpu = Gpu::offscreen(SIZE);
    if let Err(why) = &gpu {
        let required = std::env::var("LOOM_GPU").is_ok_and(|gpu| gpu == "required");
        assert!(!required, "LOOM_GPU=required, but: {why}");
        eprintln!("GPU test skipped: {why}; set LOOM_GPU=required to fail instead");
    }
    gpu.ok()
}

fn shot(id: &str, secs: f32) -> Shot<()> {
    Shot::new(id, secs, |_, (), now| {
        let eye = Camera::new(Vec3::Z, Vec3::ZERO).eye(now.aspect);
        let sun = Light {
            towards: Vec3::Y,
            colour: [0.0; 3],
        };
        Scene::new(eye, sun, [now.clock().fract(), 0.2, 0.4], [0.0; 3])
    })
}

fn made(shots: &[(&str, f32)]) -> Film<()> {
    let shots = shots.iter().map(|(id, secs)| shot(id, *secs)).collect();
    Film::new(SIZE, RATE, shots).unwrap()
}
