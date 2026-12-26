use crate::film::props::{BLUE, Props, RED, YELLOW, stood};
use loom_audio::{Mixer, Play, Recipe, rows};
use loom_film::{Camera, Cue, Move, Shot, soft};
use loom_render::Vec3;

const EVERY_SECS: f32 = 0.4;
const DROP_SECS: f32 = 0.3;
const BLOCKS: [[f32; 4]; 5] = [BLUE, RED, YELLOW, BLUE, RED];

pub fn shot(mixer: &mut Mixer) -> Shot<Props> {
    let camera = Move {
        from: Camera::new(Vec3::new(4.0, 1.2, 8.5), Vec3::Y * 1.0),
        to: Camera::new(Vec3::new(5.0, 4.5, 11.0), Vec3::Y * 2.6),
        starts: 0.2,
        secs: 2.4,
    };
    let mut shot = Shot::new("tower", 3.5, move |_, props: &mut Props, now| {
        let (mut blocks, mut ball, mut starts) = (Vec::new(), Vec::new(), 0.0);
        for (n, colour) in (0_u8..).zip(BLOCKS) {
            let gone = soft((now.at - starts) / DROP_SECS);
            let up = f32::from(n) + 0.5 + (1.0 - gone) * 6.0;
            blocks.push(stood(Vec3::Y * up, f32::from(n) * 0.35, 1.0, colour));
            starts += EVERY_SECS;
        }
        let gone = soft((now.at - starts) / DROP_SECS);
        ball.push(stood(
            Vec3::Y * (5.5 + (1.0 - gone) * 6.0),
            0.0,
            1.0,
            YELLOW,
        ));
        let shapes = [(props.cube, blocks), (props.ball, ball)];
        props.scene(camera.at(now.at), now, &shapes)
    });
    shot.still = 3.0;
    shot.picture = "Five blocks and a ball drop into a tower. The camera rises with it.".into();
    shot.sound = "Each piece lands a step higher. The tune ends.".into();
    let layers = rows::layers(&[
        rows::ring(220.0, 0.6, [0.0, 0.25]),
        rows::ring(553.0, 0.2, [0.0, 0.12]),
    ]);
    if let Some(knock) = mixer.add_recipe(&Recipe { layers }) {
        let pitches = [1.0, 1.125, 1.25, 1.5, 1.667, 2.0];
        shot.cues = (0_u8..)
            .zip(pitches)
            .map(|(n, pitch)| {
                let play = Play {
                    pitch,
                    ..Play::new(knock)
                };
                let lands = f32::from(n) * EVERY_SECS + DROP_SECS;
                Cue::sound(lands.into(), play)
            })
            .collect();
    }
    shot
}
