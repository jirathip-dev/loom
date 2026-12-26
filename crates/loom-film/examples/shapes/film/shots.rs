mod s010_bounce;
mod s020_ring;
mod s030_tower;

use super::Props;
use loom_audio::Mixer;
use loom_film::Shot;

pub fn all(mixer: &mut Mixer) -> Vec<Shot<Props>> {
    vec![
        s010_bounce::shot(mixer),
        s020_ring::shot(mixer),
        s030_tower::shot(mixer),
    ]
}
