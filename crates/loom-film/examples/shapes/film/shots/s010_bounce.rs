use crate::film::props::{BLUE, Props, RED, YELLOW, stood};
use loom_audio::{Mixer, Pass, Play, Recipe, Wave, rows};
use loom_film::{Camera, Cue, Move, Shot};
use loom_render::Vec3;

const HEIGHT: f32 = 2.4;
const SECS: f32 = 3.0;
const BOUNCE_SECS: f32 = 1.0;
const BALLS: [(f32, f32, [f32; 4]); 3] = [(-1.3, 0.0, RED), (0.0, 0.25, YELLOW), (1.3, 0.5, BLUE)];

fn height(since_landing: f32) -> f32 {
    let gone = (since_landing / BOUNCE_SECS).rem_euclid(1.0);
    HEIGHT * 4.0 * gone * (1.0 - gone)
}

fn landings(first: f32) -> impl Iterator<Item = f32> {
    let each = (0_u8..).map(move |n| first + f32::from(n) * BOUNCE_SECS);
    each.take_while(|at| *at < SECS)
}

pub fn shot(mixer: &mut Mixer) -> Shot<Props> {
    let camera = Move {
        from: Camera::new(Vec3::new(0.0, 2.2, 14.0), Vec3::Y * 1.6),
        to: Camera::new(Vec3::new(0.0, 1.6, 10.0), Vec3::Y * 1.3),
        starts: 0.3,
        secs: 2.4,
    };
    let mut shot = Shot::new("bounce", SECS, move |_, props: &mut Props, now| {
        let ball = |(x, first, colour)| {
            let up = 0.5 + height(now.at - first);
            stood(Vec3::new(x, up, 0.0), 0.0, 1.0, colour)
        };
        let balls = BALLS.map(ball).to_vec();
        props.scene(camera.at(now.at), now, &[(props.ball, balls)])
    });
    shot.still = 1.7;
    shot.picture = "Three balls bounce in turn as the camera comes closer.".into();
    shot.sound = "The tune begins, with a soft knock for each landing.".into();
    let layers = rows::layers(&[
        rows::slide(Wave::Sine, [170.0, 60.0], 0.7, [0.0, 0.002, 0.0, 0.14]),
        rows::hiss(Pass::Low, [900.0, 0.7], 0.3, [0.0, 0.001, 0.0, 0.03]),
    ]);
    if let Some(knock) = mixer.add_recipe(&Recipe { layers }) {
        let landings = BALLS.into_iter().flat_map(|(_, first, _)| landings(first));
        shot.cues = landings
            .map(|at| Cue::sound(at.into(), Play::new(knock)))
            .collect();
    }
    shot
}
