use super::Mote;
use super::dense::NEAREST;
use crate::drops::{Around, Flight, Path, Rider};
use glam::{DVec3, Vec3};

/// Leaves each grain that something soft went through on the side of that where it was. `was` is where each was before the step, and `around` tells how all went in it once they gave way.
pub fn catch(
    motes: &mut [Mote],
    was: &[Vec3],
    around: &Around,
    (from, grain, h): (DVec3, f32, f32),
) {
    let far = |at: Vec3| from + at.as_dvec3();
    for (mote, was) in motes.iter_mut().zip(was) {
        let Some(met) = around.pierces(Path::straight(far(*was), mote.at - *was)) else {
            continue;
        };
        let left = met.speed * (h * (1.0 - met.share));
        let end = met.at + (left + met.out * (NEAREST * grain)).as_dvec3();
        let by = (end - far(mote.at)).as_vec3();
        let flight = Flight {
            path: Path::straight(far(mote.at), by),
            radius: 0.0,
            whens: [1.0, 1.0],
            until: 1.0,
        };
        let mut rider = Rider::FALLS;
        rider.on = met.on;
        let next = around.meets(&flight, rider);
        mote.at += by * next.map_or(1.0, |next| next.share);
        let into = (mote.velocity - met.speed).dot(met.out).min(0.0);
        mote.velocity -= met.out * into;
    }
}
