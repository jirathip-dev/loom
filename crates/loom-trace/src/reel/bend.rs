use crate::Corner;
use loom_render::{Instance, Vec3, Vertex};

const BLINK_REACH: f32 = 0.25;

pub(super) fn is_stiff(one: &Instance) -> bool {
    let flat = one.place.determinant();
    one.sway == 0.0 && one.blink == 0.0 && flat != 0.0 && one.place.is_finite()
}

pub(super) fn posed(
    rest: &[Corner],
    bent: Option<&[Vertex]>,
    one: &Instance,
    into: &mut Vec<[f32; 6]>,
) {
    let (sin, cos) = one.wobble.sin_cos();
    for (nth, own) in rest.iter().enumerate() {
        let bent = bent
            .and_then(|bent| bent.get(nth))
            .map(|v| (v.at, v.normal));
        let (at, normal) = bent.unwrap_or((own.at, own.normal));
        let (at, normal) = (Vec3::from_array(at), Vec3::from_array(normal));
        let [.., still] = own.colour;
        let shut = at - normal * ((1.0 - f32::from(still) / 255.0) * BLINK_REACH * one.blink);
        let lift = shut.y.max(0.0);
        let there = shut + Vec3::new(sin, 0.0, cos) * (one.sway * lift * lift);
        let at = one.place.transform_point3(there).to_array();
        let normal = one.place.transform_vector3(normal).to_array();
        let mut six = at.into_iter().chain(normal);
        into.push(std::array::from_fn(|_| six.next().unwrap_or_default()));
    }
}
