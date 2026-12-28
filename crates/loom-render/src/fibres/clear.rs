use super::Fibres;
use super::comb::{Combed, LOOSE, STRAY, Skin, Weathered};
use crate::coat::WIDEST;
use crate::material::finite_non_neg;
use crate::wind::Air;
use crate::{Coat, Posed, Root, Vertex, Wind};
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::PI;

const NAP: f32 = 0.25;
const LEAST_WIDTH: f32 = 1e-9;
const MOST_VARIED: f32 = 1.575;
const MOST_WIDE: f32 = 1.3;
const ARCHED: f32 = 0.29;
const LONGER: f32 = 1.2;
const WIDER: f32 = 1.6;
const ROUNDED_BY: f32 = 1.02;

fn room(hard: &[Posed], root: Vec3, clear: f32, most: f32) -> f32 {
    let clear = finite_non_neg(clear);
    let past = (clear + most).min(most / NAP);
    let far = hard.iter().fold(past, |far, part| part.off(root, far));
    if far >= past {
        return most;
    }
    (far - clear).max(far * NAP).min(most)
}

/// How much of its `reach` a fibre keeps beside the hard parts.
pub fn held(hard: &[Posed], root: Vec3, clear: f32, reach: f32) -> f32 {
    if reach > 0.0 {
        room(hard, root, clear, reach) / reach
    } else {
        1.0
    }
}

impl Combed {
    fn spine_reach(&self) -> f32 {
        let far = if self.still.coil > 0.0 {
            0.8 + self.still.coil
        } else {
            let steps = (0..=16_u8).map(|step| {
                let t = f32::from(step) / 16.0;
                let arch = (PI * t).sin() * self.still.curl;
                Vec2::new(t + arch * 0.55, (self.bend - 0.5) * arch * 1.3).length()
            });
            steps.fold(0.0, f32::max)
        };
        self.long * far
    }
}

impl Fibres {
    pub(crate) fn furthest(&self) -> f32 {
        let Coat {
            length,
            width,
            curl,
            wool,
            ..
        } = self.coat;
        if length <= 0.0 {
            return 0.0;
        }
        let kind = if self.strays > 0.0 { STRAY } else { 1.0 };
        let coiled = if wool > 0.0 {
            0.8 + (LOOSE * wool / length).min(1.0)
        } else {
            0.0
        };
        let line = coiled.max(1.0 + ARCHED * curl);
        let long = length * kind * MOST_VARIED * line * LONGER;
        (long + 0.5 * width * MOST_WIDE * WIDEST * WIDER) * ROUNDED_BY
    }

    /// Shortens the roots of a live coat so that no fibre comes nearer than `clear` metres to a hard part, posed in the mesh's own space at rest, in any wind or weight and seen from any distance: `Root::widest` ends how wide its ribbon gets. Beside one a fibre may still reach a quarter of the way to it, so a short nap goes up to its edge; one inside it gets no length. Called again with other parts, it keeps clear of the earlier ones too. A film's curves are kept clear by `Around`.
    pub fn keep_clear(&self, vertices: &[Vertex], roots: &mut [Root], hard: &[Posed], clear: f32) {
        let own = self.sanitized();
        let still = Weathered {
            worn: &[],
            air: Air::at(Wind::default(), 0.0),
            place: Mat4::IDENTITY,
        };
        if own.coat.length <= 0.0 {
            return;
        }
        for root in roots {
            let whole = root.sanitized();
            let skin = whole.and_then(|whole| Skin::new(vertices, &whole));
            if let Some(skin) = skin {
                let combed = own.combed(root.number, &skin, &still);
                let spine = combed.spine_reach();
                let reach = spine + combed.half;
                let most = reach + combed.half * WIDEST + own.coat.length;
                let room = room(hard, skin.at, clear, most);
                let share = (room / reach).min(1.0);
                root.length = skin.grown * share;
                if room < most {
                    let widest = (room - spine * share).max(LEAST_WIDTH);
                    let before = Some(root.widest).filter(|before| *before > 0.0);
                    root.widest = before.map_or(widest, |before| before.min(widest));
                }
            }
        }
    }
}
