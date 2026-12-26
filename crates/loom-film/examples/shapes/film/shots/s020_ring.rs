use crate::film::props::{BLUE, Props, RED, YELLOW, stood};
use loom_audio::{Mixer, Pass, Play, Recipe, rows};
use loom_film::{Camera, Cue, Shot, soft};
use loom_render::{Mat4, Vec3};
use std::f32::consts::{PI, TAU};

const CUBES: u8 = 9;

pub fn shot(mixer: &mut Mixer) -> Shot<Props> {
    let mut shot = Shot::new("ring", 2.5, |_, props: &mut Props, now| {
        let gone = soft(now.at / now.secs);
        let cube = |n: u8| {
            let turn = f32::from(n) / f32::from(CUBES) * TAU;
            let at = Mat4::from_rotation_y(turn).transform_vector3(Vec3::X * 2.2);
            let colour = [RED, YELLOW, BLUE].into_iter().cycle().nth(n.into());
            let up = Vec3::Y * 0.4;
            stood(at + up, turn + gone * PI, 0.8, colour.unwrap_or(RED))
        };
        let mut cubes: Vec<_> = (0..CUBES).map(cube).collect();
        cubes.push(stood(Vec3::Y * 0.75, -gone * PI, 1.5, YELLOW));
        let from = Mat4::from_rotation_y(gone * PI / 2.0);
        let from = from.transform_vector3(Vec3::new(0.0, 7.0, 15.5));
        let camera = Camera::new(from, Vec3::Y * 0.6);
        props.scene(camera, now, &[(props.cube, cubes)])
    });
    shot.picture = "Nine cubes stand around a tenth. All turn while the camera goes round.".into();
    shot.sound = "Air rushes past, rising before the cut.".into();
    let layers = rows::layers(&[rows::hiss(
        Pass::Band,
        [700.0, 1.2],
        0.4,
        [0.0, 1.1, 0.5, 1.0],
    )]);
    if let Some(rush) = mixer.add_recipe(&Recipe { layers }) {
        shot.cues = vec![Cue {
            secs: Some(2.2),
            fade: 0.5,
            ..Cue::sound(-0.3, Play::new(rush))
        }];
    }
    shot
}
