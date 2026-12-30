use super::floor::halve;
use super::path::Path;
use glam::Vec3;
use std::iter::repeat_n;

const TRIES: usize = 256;
const LEAST: f32 = 1.0 / 4096.0;
const ONWARD: f32 = 1.0 / 128.0;

/// How something that moves is seen by a ball at one time.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    /// How far the outside of the ball is from it, and the way straight out of it.
    pub gap: f32,
    pub out: Vec3,
    /// How far the place that is nearest goes in the time of the whole path.
    pub speed: Vec3,
    /// How fast any of it may come along `out`, and by how much faster it may get.
    pub comes: [f32; 2],
}

/// After which share of its path a ball touches something that moves. `look` tells how it sees that after a share. It never passes the first touch, since nothing of a thing is nearer than the plane that touches it where it is nearest, and `comes` bounds how fast that gets to the ball. One further in it than `deep` touches it however it goes. Where what `comes` may do tells too little to get on by, as beside the place about which a wide thing turns, it goes on in small parts, and halves the one in which the two come together.
pub fn swept(path: &Path, [near, deep]: [f32; 2], look: impl Fn(f32) -> Look) -> Option<f32> {
    let (mut share, mut clear) = (0.0, 0.0);
    let mut leasts = repeat_n(0.0, TRIES);
    loop {
        let least = leasts.next().unwrap_or(LEAST);
        let seen = look(share);
        let touches = seen.gap <= near;
        let own = path.speed(share);
        let going = |first: Vec3, bend: Vec3| Path {
            first,
            bend,
            ..*path
        };
        let meets = going(own - seen.speed, path.bend).comes(0.0, seen.out);
        if touches && (meets || seen.gap < -deep) {
            let there = |share: f32| look(share).gap <= near;
            let small = least > 0.0;
            return Some(if small {
                halve(clear, share, there)[1]
            } else {
                share
            });
        }
        let [fast, faster] = seen.comes.map(|by| seen.out * by);
        let after = going(own - fast, path.bend - faster).reaches(0.0, seen.out, seen.gap)?;
        if !touches {
            clear = share;
        }
        share += after.max(if touches { ONWARD } else { least });
        if share > 1.0 {
            return None;
        }
    }
}
